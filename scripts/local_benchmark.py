#!/usr/bin/env python3
"""Compare local Toolpack responses with raw Git and file output.

Counts o200k_base tokens. Stores aggregates only.
"""
import argparse
import json
import subprocess
from pathlib import Path

from local_smoke import LocalClient
from mcp_smoke import require
from measure_mcp_fixture import ENCODING, PROTOCOL_VERSION, call_raw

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


def raw(command):
    completed = subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True)
    return completed.stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    output = Path(args.output)
    require(not output.exists(), "output path must be new")
    binary = Path(args.binary)
    client = LocalClient(binary, ROOT)
    client.rpc("initialize", {
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": "local-benchmark", "version": "1"},
    })
    client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
    tools = client.rpc("tools/list", {})["result"]["tools"]
    calls = []
    try:
        for name, arguments in [
            ("workspace_info", {}),
            ("list_files", {}),
            ("read_file", {"path": "README.md"}),
            ("search_files", {"query": "list_issues", "mode": "content"}),
            ("git_status", {}),
            ("git_log", {"limit": 20}),
            ("git_diff", {}),
        ]:
            text = call_raw(client, name, arguments)
            measured = measure(binary, text)
            measured["tool"] = name
            measured["arguments"] = arguments
            calls.append(measured)
        log = call_raw(client, "git_log", {"limit": 1})
        try:
            sha = json.loads(log)["items"][0]["sha"]
        except json.JSONDecodeError:
            sha = log.split()[0]
        text = call_raw(client, "git_show", {"sha": sha})
        measured = measure(binary, text)
        measured["tool"] = "git_show"
        measured["arguments"] = {"sha": sha}
        calls.append(measured)
        client.finish()
    except Exception:
        client.process.kill()
        raise
    baselines = {
        "git_status": measure(binary, raw(["git", "status"])),
        "git_log_20": measure(binary, raw(["git", "log", "-n", "20"])),
        "git_diff": measure(binary, raw(["git", "diff"])),
        "readme": measure(binary, (ROOT / "README.md").read_text(encoding="utf-8")),
        "git_show": measure(binary, raw(["git", "show", "--no-ext-diff", sha])),
    }
    report = {
        "encoding": ENCODING,
        "repository": "BotMR-Toolpack working tree",
        "tool_count": len(tools),
        "tool_schema": measure(binary, json.dumps(tools, separators=(",", ":"), ensure_ascii=False)),
        "calls": calls,
        "raw_baselines": baselines,
        "sample_commit": sha,
    }
    output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
