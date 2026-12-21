use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "botmr-toolpack-setup-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join(".git")).unwrap();
        fs::write(path.join(".gitignore"), "target/\n").unwrap();
        fs::write(
            path.join("notes.txt"),
            "SETUP_SENTINEL_MUST_STAY_OUT_OF_STATS\n",
        )
        .unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_toolpack"))
}

fn run(args: &[&str]) -> (i32, String, String) {
    let output = cli().args(args).output().unwrap();
    (
        output.status.code().unwrap_or(1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn init_preview_does_not_write_and_yes_preserves_other_servers() {
    let temp = Temp::new();
    let root = temp.0.to_str().unwrap();
    fs::write(
        temp.0.join(".mcp.json"),
        "{\n  \"mcpServers\": {\n    \"other\": {\"command\": \"echo\", \"args\": []}\n  }\n}\n",
    )
    .unwrap();

    let (code, stdout, stderr) = run(&[
        "init", "--root", root, "--client", "claude", "--client", "cursor", "--client", "codex",
        "--client", "gemini",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("No files written"));
    assert!(!temp.0.join(".cursor/mcp.json").exists());
    assert!(!temp.0.join(".toolpack").exists());

    let (code, stdout, stderr) = run(&[
        "init", "--root", root, "--client", "claude", "--client", "cursor", "--client", "codex",
        "--client", "gemini", "--yes",
    ]);
    assert_eq!(code, 0, "{stderr}\n{stdout}");
    let claude: Value =
        serde_json::from_str(&fs::read_to_string(temp.0.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(claude["mcpServers"]["other"]["command"], "echo");
    assert_eq!(claude["mcpServers"]["toolpack"]["args"][1], "local");
    assert!(temp.0.join(".cursor/mcp.json").is_file());
    assert!(temp.0.join(".gemini/settings.json").is_file());
    let codex = fs::read_to_string(temp.0.join(".codex/config.toml")).unwrap();
    assert!(codex.contains("[mcp_servers.toolpack]"));
    assert!(codex.contains("TOOLPACK_USAGE"));
    assert!(!codex.contains("GITHUB_TOKEN"));
    let gitignore = fs::read_to_string(temp.0.join(".gitignore")).unwrap();
    assert!(gitignore.contains(".toolpack/"));

    let (code, again, stderr) = run(&["init", "--root", root, "--client", "claude", "--yes"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(again.contains("unchanged"));

    let (code, doctor, stderr) = run(&["doctor", "--root", root, "--json"]);
    assert_eq!(code, 0, "{stderr}\n{doctor}");
    let report: Value = serde_json::from_str(&doctor).unwrap();
    assert_eq!(report["passed"], true);
}

#[test]
fn init_refuses_to_replace_a_different_toolpack_entry_without_force() {
    let temp = Temp::new();
    let root = temp.0.to_str().unwrap();
    fs::write(
        temp.0.join(".mcp.json"),
        "{\"mcpServers\":{\"toolpack\":{\"command\":\"other-toolpack\",\"args\":[]}}}\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&["init", "--root", root, "--client", "claude", "--yes"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("--force"));
    let saved = fs::read_to_string(temp.0.join(".mcp.json")).unwrap();
    assert!(saved.contains("other-toolpack"));

    let (code, _, stderr) = run(&[
        "init", "--root", root, "--client", "claude", "--yes", "--force",
    ]);
    assert_eq!(code, 0, "{stderr}");
    let saved = fs::read_to_string(temp.0.join(".mcp.json")).unwrap();
    assert!(!saved.contains("other-toolpack"));
}

#[test]
fn doctor_fails_before_setup_and_uninstall_removes_only_toolpack() {
    let temp = Temp::new();
    let root = temp.0.to_str().unwrap();
    let (code, stdout, _) = run(&["doctor", "--root", root]);
    assert_eq!(code, 3, "{stdout}");
    assert!(stdout.contains("toolpack init --yes"));

    fs::write(
        temp.0.join(".mcp.json"),
        "{\n  \"mcpServers\": {\n    \"other\": {\"command\": \"echo\", \"args\": []}\n  }\n}\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&["init", "--root", root, "--client", "claude", "--yes"]);
    assert_eq!(code, 0, "{stderr}");

    let (code, preview, stderr) = run(&["uninstall", "--root", root, "--client", "claude"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(preview.contains("No files written"));
    let still = fs::read_to_string(temp.0.join(".mcp.json")).unwrap();
    assert!(still.contains("toolpack"));

    let (code, _, stderr) = run(&["uninstall", "--root", root, "--client", "claude", "--yes"]);
    assert_eq!(code, 0, "{stderr}");
    let saved: Value =
        serde_json::from_str(&fs::read_to_string(temp.0.join(".mcp.json")).unwrap()).unwrap();
    assert!(saved["mcpServers"].get("toolpack").is_none());
    assert_eq!(saved["mcpServers"]["other"]["command"], "echo");
}

#[test]
fn purge_stats_removes_only_the_previewed_log() {
    let temp = Temp::new();
    let root = temp.0.to_str().unwrap();
    let dir = temp.0.join(".toolpack");
    fs::create_dir(&dir).unwrap();
    let log = dir.join("usage.jsonl");
    let other = dir.join("keep.txt");
    fs::write(&log, "{}\n").unwrap();
    fs::write(&other, "keep me").unwrap();

    let (code, preview, stderr) = run(&["uninstall", "--root", root, "--purge-stats"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(preview.contains("usage.jsonl"));
    assert!(log.is_file());

    for _ in 0..2 {
        let (code, _, stderr) = run(&["uninstall", "--root", root, "--purge-stats", "--yes"]);
        assert_eq!(code, 0, "{stderr}");
        assert!(!log.exists());
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep me");
    }
}

#[cfg(unix)]
#[test]
fn purge_stats_refuses_a_linked_directory() {
    let temp = Temp::new();
    let other = Temp::new();
    let root = temp.0.to_str().unwrap();
    let log = other.0.join("usage.jsonl");
    fs::write(&log, "other project").unwrap();
    std::os::unix::fs::symlink(&other.0, temp.0.join(".toolpack")).unwrap();

    let (code, _, _) = run(&["uninstall", "--root", root, "--purge-stats", "--yes"]);
    assert_ne!(code, 0);
    assert_eq!(fs::read_to_string(log).unwrap(), "other project");
}

#[test]
fn stats_record_response_size_without_file_contents_and_enforce_a_budget() {
    let temp = Temp::new();
    let root = temp.0.to_str().unwrap();
    let (code, _, stderr) = run(&["init", "--root", root, "--client", "cursor", "--yes"]);
    assert_eq!(code, 0, "{stderr}");
    let usage = temp.0.join(".toolpack").join("usage.jsonl");
    let sentinel = "SETUP_SENTINEL_MUST_STAY_OUT_OF_STATS";

    let text = call_local(
        &temp.0,
        &usage,
        None,
        "read_file",
        serde_json::json!({"path": "notes.txt"}),
    );
    assert!(text.contains(sentinel), "{text}");
    let log = fs::read_to_string(&usage).unwrap();
    assert!(log.contains("read_file"));
    assert!(log.contains("response_tokens"));
    assert!(!log.contains(sentinel));
    assert!(!log.contains("notes.txt"));

    let (code, stdout, stderr) = run(&["stats", "--root", root, "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let summary: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(summary["calls"], 1);
    assert_eq!(summary["tools"]["read_file"]["calls"], 1);
    assert!(!stdout.contains(sentinel));

    let rejected = call_local(
        &temp.0,
        &usage,
        Some("1"),
        "workspace_info",
        serde_json::json!({}),
    );
    assert!(rejected.contains("response_budget"), "{rejected}");
    assert!(!rejected.contains("workspace_info"));
    let log = fs::read_to_string(&usage).unwrap();
    assert!(log.contains("response_budget") || log.contains("\"ok\":false"));
}

fn call_local(
    root: &Path,
    usage: &Path,
    max_tokens: Option<&str>,
    tool: &str,
    arguments: Value,
) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_toolpack"));
    command
        .args(["mcp", "local", "--root", root.to_str().unwrap()])
        .env("TOOLPACK_USAGE", usage)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(limit) = max_tokens {
        command.env("TOOLPACK_MAX_TOKENS", limit);
    } else {
        command.env_remove("TOOLPACK_MAX_TOKENS");
    }
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    writeln!(
        stdin,
        "{}",
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "toolpack-setup-test", "version": "1"}
            }
        })
    )
    .unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    writeln!(
        stdin,
        "{}",
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
    )
    .unwrap();
    writeln!(
        stdin,
        "{}",
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}
        })
    )
    .unwrap();
    stdin.flush().unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    drop(stdin);
    let _ = child.wait();
    let response: Value = serde_json::from_str(&line).unwrap();
    response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}
