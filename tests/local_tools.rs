//! Offline checks for the local workspace MCP server.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

struct Session {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
    next_id: u64,
}

impl Session {
    fn start(root: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_toolpack"))
            .args(["mcp", "local", "--root"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start local server");
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, output) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut session = Self {
            child,
            input: Some(input),
            output,
            next_id: 1,
        };
        let response = session.rpc(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "local-test", "version": "1"}
            }),
        );
        assert_eq!(response["result"]["serverInfo"]["name"], "botmr-toolpack");
        session.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        session
    }

    fn send(&mut self, value: Value) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{value}").unwrap();
        input.flush().unwrap();
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let line = self.output.recv().expect("mcp response");
        serde_json::from_str(&line).unwrap()
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let response = self.rpc("tools/call", json!({"name": name, "arguments": arguments}));
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        serde_json::from_str(text).unwrap()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.wait();
    }
}

fn workspace() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("toolpack-local-{stamp}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/lib.rs"),
        "pub fn ready() -> bool { true }\nLOCAL_SENTINEL\n",
    )
    .unwrap();
    fs::write(root.join(".env"), "SECRET=must-not-leak\n").unwrap();
    fs::write(root.join("README.md"), "local fixture\n").unwrap();
    for args in [
        vec!["init"],
        vec!["config", "user.email", "dev@example.invalid"],
        vec!["config", "user.name", "Fixture"],
        vec!["add", "README.md", "src/lib.rs"],
        vec!["commit", "-m", "Add local fixture"],
    ] {
        let status = Command::new("git")
            .args(&args)
            .current_dir(&root)
            .env("GIT_AUTHOR_DATE", "2026-12-21T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-12-21T00:00:00Z")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
    fs::write(
        root.join("src/lib.rs"),
        "pub fn ready() -> bool { false }\nLOCAL_SENTINEL\n",
    )
    .unwrap();
    root
}

#[test]
fn local_tools_read_the_workspace_and_refuse_escapes() {
    let root = workspace();
    let mut session = Session::start(&root);
    let tools = session.rpc("tools/list", json!({}));
    let names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "workspace_info",
            "list_files",
            "read_file",
            "search_files",
            "git_status",
            "git_log",
            "git_diff",
            "git_show",
            "git_branches",
            "git_blame",
            "file_info",
            "list_tree"
        ]
    );

    let info = session.call("workspace_info", json!({}));
    assert_eq!(info["git"], true);

    let listing = session.call("list_files", json!({}));
    let listed: Vec<_> = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert!(listed.contains(&"README.md"));
    assert!(!listed.contains(&".env"));
    assert!(!listed.contains(&".git"));

    let file = session.call("read_file", json!({"path": "src/lib.rs"}));
    assert!(file["text"].as_str().unwrap().contains("LOCAL_SENTINEL"));

    let secret = session.rpc(
        "tools/call",
        json!({"name": "read_file", "arguments": {"path": ".env"}}),
    );
    assert_eq!(secret["result"]["isError"], true);
    assert!(!secret.to_string().contains("must-not-leak"));
    for tool in ["file_info", "git_blame"] {
        let arguments = if tool == "git_blame" {
            json!({"path": ".env", "start_line": 1, "end_line": 1})
        } else {
            json!({"path": ".env"})
        };
        let refused = session.rpc("tools/call", json!({"name": tool, "arguments": arguments}));
        assert_eq!(refused["result"]["isError"], true);
        assert!(!refused.to_string().contains("must-not-leak"));
    }

    let escape = session.rpc(
        "tools/call",
        json!({"name": "read_file", "arguments": {"path": "../README.md"}}),
    );
    assert_eq!(escape["result"]["isError"], true);

    let search = session.call(
        "search_files",
        json!({"query": "LOCAL_SENTINEL", "mode": "content"}),
    );
    assert_eq!(search["items"][0]["path"], "src/lib.rs");

    let status = session.call("git_status", json!({}));
    assert!(
        status["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["path"] == "src/lib.rs")
    );

    let log = session.call("git_log", json!({"limit": 1, "path": "README.md"}));
    assert_eq!(log["items"][0]["subject"], "Add local fixture");
    let sha = log["items"][0]["sha"].as_str().unwrap().to_owned();

    let diff = session.call("git_diff", json!({"path": "src/lib.rs"}));
    assert!(diff["diff"].as_str().unwrap().contains("false"));
    assert_eq!(diff["incomplete"], false);

    let show = session.call("git_show", json!({"sha": sha}));
    assert_eq!(show["subject"], "Add local fixture");

    let branches = session.call("git_branches", json!({}));
    assert!(
        branches["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["current"] == true)
    );

    let blame = session.call(
        "git_blame",
        json!({"path": "README.md", "start_line": 1, "end_line": 1}),
    );
    assert_eq!(blame["items"][0]["text"], "local fixture");

    let info = session.call("file_info", json!({"path": "src/lib.rs"}));
    assert_eq!(info["kind"], "file");
    assert!(info["lines"].as_u64().unwrap() >= 2);

    let tree = session.call("list_tree", json!({"depth": 2}));
    let paths: Vec<_> = tree["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&"src/lib.rs"));
    assert!(!paths.iter().any(|path| path.contains(".env")));

    let _ = fs::remove_dir_all(root);
}

#[test]
fn large_diffs_deleted_paths_and_skipped_search_files_are_reported() {
    let root = workspace();
    fs::write(root.join("wide.txt"), "base line\n".repeat(8_000)).unwrap();
    let status = Command::new("git")
        .args(["add", "wide.txt"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    let status = Command::new("git")
        .args(["commit", "-m", "Add a wide file"])
        .current_dir(&root)
        .env("GIT_AUTHOR_DATE", "2026-12-21T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-12-21T00:00:00Z")
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(
        root.join("wide.txt"),
        "changed line with enough text to exceed a pipe buffer\n".repeat(8_000),
    )
    .unwrap();
    fs::write(root.join("dense.rs"), "fn base() {}\n").unwrap();
    let status = Command::new("git")
        .args(["add", "dense.rs"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    let status = Command::new("git")
        .args(["commit", "-m", "Add a dense file"])
        .current_dir(&root)
        .env("GIT_AUTHOR_DATE", "2026-12-21T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-12-21T00:00:00Z")
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(
        root.join("dense.rs"),
        (0..1_400)
            .map(|index| format!("fn f{index}() {{ let y = a + b * c; }}\n"))
            .collect::<String>(),
    )
    .unwrap();
    fs::write(
        root.join("huge.txt"),
        format!("needle-here\n{}", "a".repeat(256 * 1024)),
    )
    .unwrap();
    fs::remove_file(root.join("wide.txt")).unwrap();

    let mut session = Session::start(&root);
    let diff = session.call("git_diff", json!({}));
    assert!(diff.get("code").is_none(), "large diff failed: {diff}");
    assert_eq!(diff["truncated"], true);
    let encoded = diff.to_string();
    assert!(encoded.len() < 80_000);

    let history = session.call("git_log", json!({"limit": 5, "path": "wide.txt"}));
    assert!(
        history["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["subject"] == "Add a wide file")
    );
    let deleted = session.call("git_diff", json!({"path": "wide.txt"}));
    assert!(deleted["diff"].as_str().unwrap().contains("wide.txt"));

    let dense = session.call("git_diff", json!({"path": "dense.rs"}));
    assert_eq!(dense["truncated"], true);
    let measured = Command::new(env!("CARGO_BIN_EXE_toolpack"))
        .args(["measure", "-", "--encoding", "o200k_base", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut measured = measured;
    measured
        .stdin
        .take()
        .unwrap()
        .write_all(dense.to_string().as_bytes())
        .unwrap();
    let output = measured.wait_with_output().unwrap();
    let tokens = serde_json::from_slice::<Value>(&output.stdout).unwrap()["metrics"]["tokens"]
        .as_u64()
        .unwrap();
    assert!(tokens <= 12_000, "diff response used {tokens} tokens");

    let search = session.call(
        "search_files",
        json!({"query": "needle-here", "mode": "content"}),
    );
    assert_eq!(search["items"].as_array().unwrap().len(), 0);
    assert_eq!(search["skipped_files"], 1);
    assert_eq!(search["incomplete"], true);

    let escape = session.rpc(
        "tools/call",
        json!({"name": "git_log", "arguments": {"path": "../wide.txt"}}),
    );
    assert_eq!(escape["result"]["isError"], true);

    let _ = fs::remove_dir_all(root);
}
