#!/usr/bin/env python3
"""Offline smoke test of the local workspace MCP server."""
import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

from mcp_smoke import StdioClient, require
from measure_mcp_fixture import PROTOCOL_VERSION, call_text


class LocalClient(StdioClient):
    def __init__(self, binary, root):
        environment = os.environ.copy()
        environment.pop("GITHUB_TOKEN", None)
        self.process = subprocess.Popen(
            [str(Path(binary).resolve()), "mcp", "local", "--root", str(Path(root).resolve())],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
            env=environment,
        )
        import queue
        import threading
        self.lines = queue.Queue()
        self.errors = []
        self.stdout_reader = threading.Thread(target=self._read_stdout, daemon=True)
        self.stderr_reader = threading.Thread(target=self._read_stderr, daemon=True)
        self.stdout_reader.start()
        self.stderr_reader.start()
        self.next_id = 1


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="toolpack-local-smoke-") as temporary:
        root = Path(temporary)
        (root / "src").mkdir()
        (root / "src" / "lib.rs").write_text("pub fn ready() {}\nLOCAL_SENTINEL\n", encoding="utf-8")
        (root / ".env").write_text("SECRET=must-not-leak\n", encoding="utf-8")
        subprocess.run(["git", "init"], cwd=root, check=True, capture_output=True)
        subprocess.run(["git", "config", "user.email", "dev@example.invalid"], cwd=root, check=True)
        subprocess.run(["git", "config", "user.name", "Fixture"], cwd=root, check=True)
        subprocess.run(["git", "add", "src/lib.rs"], cwd=root, check=True)
        subprocess.run(["git", "commit", "-m", "Add local fixture"], cwd=root, check=True, capture_output=True)
        client = LocalClient(args.binary, root)
        client.rpc("initialize", {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "local-smoke", "version": "1"},
        })
        client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        tools = [tool["name"] for tool in client.rpc("tools/list", {})["result"]["tools"]]
        require(tools == [
            "workspace_info", "list_files", "read_file", "search_files",
            "git_status", "git_log", "git_diff", "git_show",
            "git_branches", "git_blame", "file_info", "list_tree",
        ], "unexpected local tools")
        branches = json.loads(call_text(client, "git_branches", {})[0])
        require(any(row["current"] for row in branches["items"]), "current branch missing")
        blame = json.loads(call_text(client, "git_blame", {
            "path": "src/lib.rs", "start_line": 1, "end_line": 1,
        })[0])
        require(blame["items"][0]["text"] == "pub fn ready() {}", "blame missed the fixture line")
        info = json.loads(call_text(client, "file_info", {"path": "src/lib.rs"})[0])
        require(info["kind"] == "file" and info["lines"] >= 2, "file_info missed the fixture file")
        tree = json.loads(call_text(client, "list_tree", {"depth": 2})[0])
        require(any(row["path"] == "src/lib.rs" for row in tree["items"]), "tree missed src/lib.rs")
        listing = json.loads(call_text(client, "list_files", {})[0])
        names = [row["name"] for row in listing["items"]]
        require(".env" not in names and ".git" not in names, "secret or git directory was listed")
        text = json.loads(call_text(client, "read_file", {"path": "src/lib.rs"})[0])
        require("LOCAL_SENTINEL" in text["text"], "file read missed the fixture text")
        for name, arguments in (
            ("read_file", {"path": ".env"}),
            ("file_info", {"path": ".env"}),
            ("git_blame", {"path": ".env", "start_line": 1, "end_line": 1}),
        ):
            refused = client.rpc("tools/call", {"name": name, "arguments": arguments})
            require(refused["result"].get("isError") is True, f"{name} returned a secret file")
            require("must-not-leak" not in json.dumps(refused), "secret value leaked")
        log = json.loads(call_text(client, "git_log", {"limit": 1})[0])
        require(log["items"][0]["subject"] == "Add local fixture", "git log missed the fixture commit")
        client.finish()
    print(json.dumps({"status": "pass", "tools": tools}))


if __name__ == "__main__":
    main()
