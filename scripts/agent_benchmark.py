#!/usr/bin/env python3
"""Measure the tool text a coding agent receives for five fixture tasks.

The script builds a temporary Git fixture, collects the raw command output and
the Toolpack output for the same tasks, and records o200k_base tokens. It does
not call a model. A separate agent run answers the tasks from those payloads.
"""
import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from local_smoke import LocalClient
from mcp_smoke import require
from measure_mcp_fixture import ENCODING, PROTOCOL_VERSION, call_text

ROOT = Path(__file__).resolve().parents[1]


def measure(binary, text):
    completed = subprocess.run(
        [str(binary), "measure", "-", "--encoding", ENCODING, "--json"],
        input=text.encode(),
        check=True,
        capture_output=True,
    )
    metrics = json.loads(completed.stdout)["metrics"]
    return {"bytes": metrics["bytes"], "tokens": metrics["tokens"]}


def git(root, *args, author="Fixture"):
    env = {
        "GIT_AUTHOR_NAME": author,
        "GIT_AUTHOR_EMAIL": "dev@example.invalid",
        "GIT_COMMITTER_NAME": author,
        "GIT_COMMITTER_EMAIL": "dev@example.invalid",
        "GIT_AUTHOR_DATE": "2026-12-21T00:00:00Z",
        "GIT_COMMITTER_DATE": "2026-12-21T00:00:00Z",
    }
    subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, env={**dict(**__import__("os").environ), **env})


def build_fixture(root: Path):
    (root / "src").mkdir()
    (root / "docs").mkdir()
    (root / "src" / "checkout.rs").write_text(
        "pub fn total() -> u32 {\n    42\n}\n", encoding="utf-8"
    )
    (root / "src" / "cart.rs").write_text(
        "pub fn items() -> u32 {\n    3\n}\n", encoding="utf-8"
    )
    notes = "Checkout notes.\n" + ("Repeated fixture note for token measurement.\n" * 40)
    (root / "docs" / "notes.md").write_text(notes, encoding="utf-8")
    (root / ".env").write_text("SECRET=agent-fixture-secret\n", encoding="utf-8")
    git(root, "init", "-b", "main")
    git(root, "config", "user.email", "dev@example.invalid")
    git(root, "config", "user.name", "Fixture")
    git(root, "add", "src/checkout.rs", "src/cart.rs", "docs/notes.md")
    git(root, "commit", "-m", "Add checkout fixture")
    (root / "src" / "checkout.rs").write_text(
        "pub fn total() -> u32 {\n    41\n}\n", encoding="utf-8"
    )
    git(root, "add", "src/checkout.rs", author="Bug Author")
    git(root, "commit", "-m", "Change checkout total", author="Bug Author")
    (root / "docs" / "notes.md").write_text(notes + "Uncommitted note.\n", encoding="utf-8")


def raw_text(root, command):
    completed = subprocess.run(command, cwd=root, check=True, capture_output=True, text=True)
    return completed.stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--payload-dir", required=True)
    args = parser.parse_args()
    output = Path(args.output)
    payload_dir = Path(args.payload_dir)
    require(not output.exists(), "output path must be new")
    payload_dir.mkdir(parents=True, exist_ok=False)
    binary = Path(args.binary).resolve()

    # The workspace directory name is part of every tool response, so keep it fixed.
    with tempfile.TemporaryDirectory(prefix="toolpack-agent-bench-") as temporary:
        root = Path(temporary) / "checkout"
        root.mkdir()
        build_fixture(root)
        raw_calls = [
            ("status", ["git", "status", "--porcelain=v1"]),
            ("checkout", ["sed", "-n", "1,20p", "src/checkout.rs"]),
            ("log", ["git", "log", "-n", "5", "--", "src/checkout.rs"]),
            ("search", ["grep", "-n", "fn total", "src/checkout.rs", "src/cart.rs"]),
            ("blame", ["git", "blame", "-L", "2,2", "--", "src/checkout.rs"]),
        ]
        optional_raw = [("notes", ["sed", "-n", "1,80p", "docs/notes.md"])]
        raw_records = []
        for name, command in raw_calls:
            text = raw_text(root, command)
            (payload_dir / f"raw-{name}.txt").write_text(text, encoding="utf-8")
            measured = measure(binary, text)
            measured["name"] = name
            raw_records.append(measured)
        optional_raw_records = []
        for name, command in optional_raw:
            text = raw_text(root, command)
            (payload_dir / f"raw-{name}.txt").write_text(text, encoding="utf-8")
            measured = measure(binary, text)
            measured["name"] = name
            optional_raw_records.append(measured)

        client = LocalClient(binary, root)
        client.rpc("initialize", {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "agent-benchmark", "version": "1"},
        })
        client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        tools = client.rpc("tools/list", {})["result"]["tools"]
        tool_calls = [
            ("status", "git_status", {}),
            ("checkout", "read_file", {"path": "src/checkout.rs"}),
            ("log", "git_log", {"limit": 5, "path": "src/checkout.rs"}),
            ("search", "search_files", {"query": "fn total", "mode": "content"}),
            ("blame", "git_blame", {"path": "src/checkout.rs", "start_line": 2, "end_line": 2}),
        ]
        optional_tools = [("notes", "read_file", {"path": "docs/notes.md"})]
        tool_records = []
        try:
            for name, tool, arguments in tool_calls:
                text, _result = call_text(client, tool, arguments)
                require("agent-fixture-secret" not in text, "secret leaked into a tool response")
                (payload_dir / f"tool-{name}.txt").write_text(text, encoding="utf-8")
                measured = measure(binary, text)
                measured["name"] = name
                measured["tool"] = tool
                measured["arguments"] = arguments
                tool_records.append(measured)
            optional_tool_records = []
            for name, tool, arguments in optional_tools:
                text, _result = call_text(client, tool, arguments)
                (payload_dir / f"tool-{name}.txt").write_text(text, encoding="utf-8")
                measured = measure(binary, text)
                measured["name"] = name
                measured["tool"] = tool
                optional_tool_records.append(measured)
            schema = json.dumps(tools, separators=(",", ":"), ensure_ascii=False)
            client.finish()
        except Exception:
            client.process.kill()
            raise

    report = {
        "encoding": ENCODING,
        "fixture": "temporary checkout fixture with one wrong return value and one uncommitted note",
        "tasks": [
            "Which paths have uncommitted changes?",
            "What integer does total currently return?",
            "Which commit subject changed the checkout total?",
            "Which file defines fn total?",
            "Who is blamed for the line that returns the current total?",
        ],
        "tool_schema": measure(binary, schema),
        "raw": {
            "calls": raw_records,
            "tokens": sum(item["tokens"] for item in raw_records),
            "bytes": sum(item["bytes"] for item in raw_records),
        },
        "toolpack": {
            "calls": tool_records,
            "tokens": sum(item["tokens"] for item in tool_records),
            "bytes": sum(item["bytes"] for item in tool_records),
        },
        "optional_long_read": {
            "raw": optional_raw_records,
            "toolpack": optional_tool_records,
        },
    }
    output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
