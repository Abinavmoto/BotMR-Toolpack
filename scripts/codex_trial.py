#!/usr/bin/env python3
"""Run five small, real Codex-agent tasks against Toolpack's synthetic fixture.

Requires a separately installed and authenticated Codex CLI. Uses that account's
model quota. This is an integration exercise, not an A/B billing or quality study.
No persistent Codex configuration is changed. Raw agent events stay in a temporary
directory; the report contains only fixture answers and tool-call metadata.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def parse_answer(text):
    text = text.strip()
    if text.startswith("```"):
        text = "\n".join(text.splitlines()[1:-1])
    return json.loads(text)


def run(binary, fixture, codex, state_dir=None):
    binary = binary.resolve()
    fixture = fixture.resolve()
    source = json.loads(fixture.read_text(encoding="utf-8"))
    if source["repository"] != "demo/toolpack" or len(source["issues"]) != 12:
        raise ValueError("This trial requires the shipped demo/toolpack fixture")
    expected_open = [
        {"number": issue["number"], "title": issue["title"], "url": issue["html_url"]}
        for issue in source["issues"]
        if issue["state"] == "open" and "pull_request" not in issue
    ]
    cases = [
        (
            "paged_open_issues",
            "List every open issue, excluding pull requests. Call list_issues with "
            "state=open and per_page=3 and follow next_page until there are no more "
            "pages. Return JSON {\"issues\":[{\"number\":integer,\"title\":string,\"url\":string}]} "
            "in source order. Do not fetch bodies for this list-only task.",
            {"issues": expected_open},
        ),
        (
            "body_dependent_unicode",
            "What exact Unicode filename and test resolution code appear in the "
            "body of issue 1? Retrieve the body. Return JSON "
            "{\"filename\":string,\"resolution_code\":string}.",
            {"filename": "café_தமிழ்.txt", "resolution_code": "FIX-001"},
        ),
        (
            "pull_request_detail",
            "Retrieve the full record for number 4. Return its kind, title, test "
            "resolution code from the body, and whether actual comments were "
            "included, as JSON {\"kind\":string,\"title\":string,"
            "\"resolution_code\":string,\"comments_included\":boolean}.",
            {"kind": "pull_request", "title": source["issues"][3]["title"],
             "resolution_code": "FIX-004", "comments_included": False},
        ),
        (
            "recent_comment",
            "Read only the newest comment on issue 2 with get_recent_comments and limit=1. "
            'Return JSON {"id":integer,"has_more":boolean,"body_truncated":boolean}.',
            {"id": 90003, "has_more": True, "body_truncated": False},
        ),
        (
            "missing_record",
            "Try to retrieve issue number 99999. Return JSON {\"found\":boolean,"
            "\"error_code\":string}. Use the tool's error code; do not invent a record.",
            {"found": False, "error_code": "not_found"},
        ),
    ]
    environment = os.environ.copy()
    environment.pop("GITHUB_TOKEN", None)
    environment.pop("GH_TOKEN", None)
    version = subprocess.run([codex, "--version"], capture_output=True, text=True,
                             check=True, env=environment).stdout.strip()
    results = []
    for name, question, expected in cases:
        with tempfile.TemporaryDirectory(prefix="toolpack-agent-trial-") as directory:
            output = Path(directory) / "answer.txt"
            command = [
                codex, "exec", "--ephemeral", "--ignore-user-config",
                "--sandbox", "read-only", "--skip-git-repo-check", "--json",
                "--color", "never", "--cd", directory,
                "--output-last-message", str(output),
                "-c", "mcp_servers.toolpack.command=" + json.dumps(str(binary)),
                "-c", "mcp_servers.toolpack.args=" + json.dumps([
                    "mcp", "github", "--repo", "demo/toolpack", "--fixture", str(fixture)]),
                "Use only the configured Toolpack MCP tools as your data source. "
                "This is a synthetic fixture. Do not use shell commands, files, "
                "web search, or any other data tools. Return only the requested "
                "JSON object. " + question,
            ]
            if state_dir is not None:
                state_dir.mkdir(parents=True, exist_ok=True)
                command[2:2] = ["-c", "sqlite_home=" + json.dumps(str(state_dir.resolve()))]
            start = time.monotonic()
            process = subprocess.run(command, capture_output=True, text=True,
                                     encoding="utf-8", env=environment, stdin=subprocess.DEVNULL, timeout=240)
            elapsed = round(time.monotonic() - start, 3)
            calls = []
            unexpected_tools = []
            usage = None
            for line in process.stdout.splitlines():
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if event.get("type") == "turn.completed":
                    usage = event.get("usage")
                if event.get("type") != "item.completed":
                    continue
                item = event.get("item", {})
                if item.get("type") == "mcp_tool_call":
                    calls.append({"server": item.get("server"), "tool": item.get("tool"),
                                  "arguments": item.get("arguments"), "status": item.get("status")})
                    if item.get("server") != "toolpack":
                        unexpected_tools.append(item.get("server"))
                elif item.get("type") in ("command_execution", "web_search", "file_change"):
                    unexpected_tools.append(item.get("type"))
            answer = None
            if output.exists():
                try:
                    answer = parse_answer(output.read_text(encoding="utf-8"))
                except (ValueError, OSError):
                    pass
            passed = (process.returncode == 0 and answer == expected
                      and bool(calls) and not unexpected_tools)
            if name == "paged_open_issues":
                passed = passed and all(call["tool"] == "list_issues" for call in calls)
                passed = passed and len(calls) >= 3
            elif name == "recent_comment":
                passed = passed and len(calls) == 1 and calls[0]["tool"] == "get_recent_comments"
                passed = passed and calls[0]["arguments"] == {"number": 2, "limit": 1}
            elif name in ("body_dependent_unicode", "pull_request_detail", "missing_record"):
                passed = passed and any(call["tool"] == "get_issue" for call in calls)
            results.append({"case": name, "passed": passed,
                            "client_exit_code": process.returncode, "seconds": elapsed,
                            "answer": answer, "tool_calls": calls,
                            "unexpected_tools": unexpected_tools, "reported_usage": usage})
            print(name + ": " + ("pass" if passed else "fail"), file=sys.stderr, flush=True)
            if process.returncode != 0:
                # Keep local paths, authentication details and client diagnostics
                # out of a report intended for a public repository.
                break
    return {"client": version, "model_selection": "client default; no override",
            "mode": "live_agent_with_synthetic_offline_data",
            "cases_attempted": len(results),
            "cases_completed": sum(r["client_exit_code"] == 0 and bool(r["tool_calls"]) for r in results),
            "cases_passed": sum(r["passed"] for r in results),
            "passed": len(results) == len(cases) and all(r["passed"] for r in results),
            "billing_comparison": False, "general_quality_benchmark": False,
            "results": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--fixture", type=Path,
                        default=Path(__file__).resolve().parent.parent / "examples" / "github-demo.json")
    parser.add_argument("--codex", default="codex")
    parser.add_argument("--state-dir", type=Path, help="Optional writable directory for Codex SQLite state; no auth or global config is moved")
    parser.add_argument("--output", type=Path, help="New report file; existing files are not overwritten")
    args = parser.parse_args()
    if args.output and args.output.exists():
        parser.error("Choose a new report path")
    try:
        report = run(args.binary, args.fixture, args.codex, args.state_dir)
        text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        if args.output:
            with args.output.open("x", encoding="utf-8") as stream:
                stream.write(text)
        else:
            print(text, end="")
        return 0 if report["passed"] else 1
    except (OSError, ValueError, subprocess.SubprocessError):
        print("Agent trial could not complete. Check the installed Codex CLI, login, "
              "network access, and binary/fixture paths locally.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
