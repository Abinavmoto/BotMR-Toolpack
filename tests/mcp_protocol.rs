//! Exercise the shipped executable across the actual stdio boundary, offline.
//! These are protocol and data-flow tests, not live model task evaluations.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const SECRET_MARKER: &str = "MCP_TEST_TOKEN_MUST_NOT_APPEAR";
const DETAIL_MARKER: &str = "DETAIL_ONLY_SENTINEL";

struct Session {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
    stderr: Option<JoinHandle<String>>,
    next_id: u64,
}

impl Session {
    fn new(protocol: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_toolpack"))
            .args(["mcp", "github", "--repo", "demo/toolpack", "--fixture"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/github-demo.json"))
            .env("GITHUB_TOKEN", SECRET_MARKER)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start Toolpack fixture server");
        let input = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        let (sender, output) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr = thread::spawn(move || {
            let mut text = String::new();
            stderr.read_to_string(&mut text).expect("read stderr");
            text
        });
        let mut session = Self {
            child,
            input: Some(input),
            output,
            stderr: Some(stderr),
            next_id: 1,
        };
        let response = session.rpc(
            "initialize",
            Some(json!({
                "protocolVersion": protocol,
                "capabilities": {},
                "clientInfo": {"name": "toolpack-integration-test", "version": "1"}
            })),
        );
        assert_eq!(response["result"]["protocolVersion"], protocol);
        assert_eq!(response["result"]["serverInfo"]["name"], "botmr-toolpack");
        assert!(response["result"]["capabilities"]["tools"].is_object());
        let instructions = response["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("demo/toolpack"));
        assert!(instructions.contains("synthetic"));
        session.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        session
    }

    fn send(&mut self, value: Value) {
        self.raw(&format!("{value}\n"));
    }

    fn raw(&mut self, value: &str) {
        let input = self.input.as_mut().expect("session stdin is open");
        input.write_all(value.as_bytes()).expect("write MCP frame");
        input.flush().expect("flush MCP frame");
    }

    fn receive(&self) -> Value {
        let line = self
            .output
            .recv_timeout(Duration::from_secs(10))
            .expect("MCP response must arrive within 10 seconds");
        assert!(
            !line.contains(SECRET_MARKER),
            "credentials appeared on stdout"
        );
        let value: Value = serde_json::from_str(&line).expect("stdout must contain only JSON-RPC");
        assert_eq!(value["jsonrpc"], "2.0");
        value
    }

    fn rpc(&mut self, method: &str, params: Option<Value>) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let mut request = json!({"jsonrpc": "2.0", "id": id, "method": method});
        if let Some(params) = params {
            request["params"] = params;
        }
        self.send(request);
        let response = self.receive();
        assert_eq!(response["id"], id);
        response
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.rpc(
            "tools/call",
            Some(json!({"name": name, "arguments": arguments})),
        )
    }

    fn finish(mut self) {
        self.input.take();
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("poll server") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "server must exit after stdin EOF"
            );
            thread::sleep(Duration::from_millis(10));
        };
        let stderr = self.stderr.take().unwrap().join().expect("stderr reader");
        assert!(status.success(), "server failed: {stderr}");
        assert!(
            !stderr.contains(SECRET_MARKER),
            "credentials appeared on stderr"
        );
        assert!(
            !stderr.contains(DETAIL_MARKER),
            "raw issue bodies appeared on stderr"
        );
        assert!(!stderr.contains("COMMENT_ONLY_SENTINEL"));
        assert!(self.output.try_recv().is_err(), "unexpected extra stdout");
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.input.take();
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn tool_value(response: &Value, error: bool) -> Value {
    assert!(
        response.get("error").is_none(),
        "unexpected protocol error: {response}"
    );
    assert_eq!(response["result"]["isError"], error);
    let content = response["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 1, "tool payload must not be duplicated");
    assert_eq!(content[0]["type"], "text");
    assert!(response["result"].get("structuredContent").is_none());
    serde_json::from_str(content[0]["text"].as_str().unwrap()).expect("JSON text tool result")
}

#[test]
fn real_stdio_handshake_discovery_projection_and_details() {
    let mut session = Session::new("2025-11-25");
    let discovery = session.rpc("tools/list", None);
    let tools = discovery["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "list_issues",
            "get_issue",
            "get_recent_comments",
            "search_issues",
            "list_pull_requests",
            "get_pull_request",
            "list_pull_files",
            "get_pull_diff",
            "get_review_comments",
            "get_check_runs",
            "list_commits",
            "get_commit",
        ]
    );
    assert_eq!(tools[2]["inputSchema"]["properties"]["limit"]["default"], 3);
    assert_eq!(
        tools[2]["inputSchema"]["properties"]["limit"]["maximum"],
        10
    );
    for tool in tools {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        let properties = tool["inputSchema"]["properties"].as_object().unwrap();
        for forbidden in ["repo", "repository", "url", "token"] {
            assert!(!properties.contains_key(forbidden));
        }
    }

    let response = session.call("list_issues", json!({"state": "all"}));
    assert!(!response.to_string().contains(DETAIL_MARKER));
    let listing = tool_value(&response, false);
    assert_eq!(listing["repository"], "demo/toolpack");
    assert_eq!(listing["page"], 1);
    assert_eq!(listing["per_page"], 20);
    assert_eq!(listing["items"].as_array().unwrap().len(), 12);
    assert_eq!(listing["has_more"], false);
    assert!(listing["next_page"].is_null());
    for item in listing["items"].as_array().unwrap() {
        for retained in [
            "id", "number", "title", "state", "html_url", "labels", "kind",
        ] {
            assert!(
                item.get(retained).is_some(),
                "missing retained field {retained}"
            );
        }
        assert!(item.get("body").is_none());
    }
    assert_eq!(listing["items"][3]["number"], 4);
    assert_eq!(listing["items"][3]["kind"], "pull_request");

    let mut numbers = Vec::new();
    for page in 1..=3 {
        let response = session.call(
            "list_issues",
            json!({"state": "all", "per_page": 5, "page": page}),
        );
        assert!(!response.to_string().contains(DETAIL_MARKER));
        let listing = tool_value(&response, false);
        for item in listing["items"].as_array().unwrap() {
            numbers.push(item["number"].as_u64().unwrap());
        }
        assert_eq!(listing["has_more"], page < 3);
        if page < 3 {
            assert_eq!(listing["next_page"], page + 1);
        }
    }
    assert_eq!(numbers, (1..=12).collect::<Vec<_>>());

    let detail = tool_value(&session.call("get_issue", json!({"number": 1})), false);
    assert_eq!(detail["issue"]["number"], 1);
    assert!(
        detail["issue"]["body"]
            .as_str()
            .unwrap()
            .contains(DETAIL_MARKER)
    );
    assert_eq!(detail["comments_included"], false);

    let default_listing = tool_value(&session.call("list_issues", json!({})), false);
    assert_eq!(default_listing["state"], "open");
    assert!(
        default_listing["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["state"] == "open")
    );
    session.finish();
}

#[test]
fn invalid_arguments_do_not_select_other_repositories_or_echo_secrets() {
    let mut session = Session::new("2025-06-18");
    for arguments in [
        json!({"page": 0}),
        json!({"page": 101}),
        json!({"per_page": 101}),
        json!({"per_page": 2.5}),
        json!({"state": "draft"}),
        json!({"repository": "elsewhere/private", "token": SECRET_MARKER}),
        json!({"url": "http://127.0.0.1/private"}),
    ] {
        let error = tool_value(&session.call("list_issues", arguments), true);
        assert_eq!(error["code"], "invalid_arguments");
    }
    for arguments in [
        json!({}),
        json!({"number": 0}),
        json!({"number": -1}),
        json!({"number": "1"}),
        json!({"number": 1, "repository": "elsewhere/private"}),
    ] {
        let error = tool_value(&session.call("get_issue", arguments), true);
        assert_eq!(error["code"], "invalid_arguments");
    }
    let missing = tool_value(&session.call("get_issue", json!({"number": 99999})), true);
    assert!(missing["code"].is_string());
    assert!(missing["message"].is_string());
    let unknown = session.call("write_issue", json!({"number": 1}));
    assert_eq!(unknown["error"]["code"], -32602);
    let method = session.rpc("unsupported/method", None);
    assert_eq!(method["error"]["code"], -32601);
    assert!(session.rpc("ping", None)["result"].is_object());
    session.finish();
}

#[test]
fn malformed_and_oversized_frames_recover_without_unbounded_buffering() {
    let mut session = Session::new("2025-11-25");
    // The SDK discards unparsable input; well-formed but invalid protocol
    // objects receive an Invalid Request response. Both preserve the session.
    session.raw("not-json\n");
    assert!(session.rpc("ping", None)["result"].is_object());
    session.raw("{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"ping\"}\n");
    assert_eq!(session.receive()["error"]["code"], -32600);

    session.send(json!({
        "jsonrpc": "2.0", "id": 9000, "method": "ping",
        "params": {"padding": "x".repeat(toolpack::mcp::MAX_MESSAGE_BYTES)}
    }));
    let oversized = session.receive();
    assert_eq!(oversized["id"], 9000);
    assert_eq!(oversized["error"]["code"], -32600);
    assert!(session.rpc("ping", None)["result"].is_object());
    session.finish();
}

#[test]
fn comments_are_opt_in_and_report_missing_history() {
    let mut session = Session::new("2025-11-25");
    for (tool, args) in [
        ("list_issues", json!({"state":"all"})),
        ("get_issue", json!({"number":2})),
    ] {
        let response = tool_value(&session.call(tool, args), false);
        assert!(!response.to_string().contains("COMMENT_ONLY_SENTINEL"));
    }
    let latest = tool_value(
        &session.call("get_recent_comments", json!({"number":2,"limit":1})),
        false,
    );
    assert_eq!(latest["comments"][0]["id"], 90003);
    assert!(
        latest["comments"][0]["body"]
            .as_str()
            .unwrap()
            .contains("COMMENT_ONLY_SENTINEL")
    );
    assert_eq!(latest["has_more"], true);
    assert_eq!(latest["truncated"], false);
    assert_eq!(latest["incomplete"], true);
    for (number, count) in [(2, 2), (3, 0), (4, 1)] {
        let full = tool_value(
            &session.call("get_recent_comments", json!({"number":number})),
            false,
        );
        assert_eq!(full["returned_count"], count);
        assert_eq!(full["incomplete"], false);
        assert_eq!(full["limit"], 3);
    }
    for args in [
        json!({}),
        json!({"number":0}),
        json!({"number":1,"limit":0}),
        json!({"number":1,"limit":11}),
        json!({"number":1,"limit":1.5}),
        json!({"number":1,"url":"https://example.invalid","token":SECRET_MARKER}),
    ] {
        let error = tool_value(&session.call("get_recent_comments", args), true);
        assert_eq!(error["code"], "invalid_arguments");
    }
    let missing = tool_value(
        &session.call("get_recent_comments", json!({"number":999})),
        true,
    );
    assert_eq!(missing["code"], "not_found");
    session.finish();
}
