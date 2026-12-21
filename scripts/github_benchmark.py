#!/usr/bin/env python3
"""Measure the GitHub Toolpack tools on the offline fixture and one live repository.

Counts o200k_base tokens in the JSON text returned by each tool. Live mode reads
public rust-lang/rust data and stores aggregates only. No model calls.
"""
import argparse
import hashlib
import json
import os
import queue
import subprocess
import threading
import urllib.parse
import urllib.request
from pathlib import Path

from mcp_smoke import StdioClient, require
from measure_mcp_fixture import ENCODING, PROTOCOL_VERSION, call_text

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples" / "github-demo.json"
LIVE_REPO = "rust-lang/rust"


def measure(binary, text):
    completed = subprocess.run(
        [str(binary), "measure", "-", "--encoding", ENCODING, "--json"],
        input=text.encode(),
        check=True,
        capture_output=True,
    )
    report = json.loads(completed.stdout)
    metrics = report["metrics"]
    return {"bytes": metrics["bytes"], "tokens": metrics["tokens"]}


def session(binary, repo, fixture=None):
    client = StdioClient(Path(binary), fixture, repo)
    server = client.rpc("initialize", {
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": "github-benchmark", "version": "1"},
    })["result"]
    require(server["protocolVersion"] == PROTOCOL_VERSION, "Protocol mismatch")
    client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
    tools = client.rpc("tools/list", {})["result"]["tools"]
    return client, tools


def record(binary, client, name, arguments):
    text, result = call_text(client, name, arguments)
    measured = measure(binary, text)
    measured["tool"] = name
    measured["arguments"] = arguments
    return measured, result


def offline(binary):
    client, tools = session(binary, "demo/toolpack", FIXTURE)
    calls = []
    try:
        cases = [
            ("list_issues", {"state": "all", "per_page": 100, "brief": False}),
            ("list_issues", {"state": "all", "per_page": 100, "brief": True}),
            ("list_issues", {"state": "all", "per_page": 100, "kind": "issue", "brief": True}),
            ("search_issues", {"query": "Unicode", "brief": True}),
            ("get_issue", {"number": 1}),
            ("get_issue", {"number": 1, "brief": True}),
            ("get_recent_comments", {"number": 2, "limit": 1}),
            ("list_pull_requests", {"state": "open", "brief": True}),
            ("get_pull_request", {"number": 4}),
            ("get_pull_request", {"number": 4, "brief": True}),
            ("list_pull_files", {"number": 4}),
            ("get_pull_diff", {"number": 4, "path": "src/details.rs"}),
            ("get_review_comments", {"number": 4, "limit": 1}),
            ("get_check_runs", {"number": 4}),
            ("list_commits", {"brief": True}),
            ("get_commit", {"sha": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}),
        ]
        for name, arguments in cases:
            measured, result = record(binary, client, name, arguments)
            if name == "list_issues" and arguments.get("kind") == "issue":
                require(all(row["kind"] == "issue" for row in result["items"]), "kind filter failed")
            if name == "list_pull_files":
                require(all("patch" not in row for row in result["items"]), "file list included patches")
            if name == "get_pull_diff":
                require(result["incomplete"] is False, "fixture diff was incomplete")
            calls.append(measured)
        schema = json.dumps(tools, separators=(",", ":"), ensure_ascii=False)
        client.finish()
    except Exception:
        client.process.kill()
        raise
    fixture = json.loads(FIXTURE.read_text())
    raw_issues = json.dumps(fixture["issues"], separators=(",", ":"), ensure_ascii=False)
    raw_pull = json.dumps(fixture["pulls"][0], separators=(",", ":"), ensure_ascii=False)
    return {
        "mode": "offline_fixture",
        "repository": "demo/toolpack",
        "tool_count": len(tools),
        "tool_schema": measure(binary, schema),
        "raw_issue_array": measure(binary, raw_issues),
        "raw_pull_record": measure(binary, raw_pull),
        "calls": calls,
    }


class LiveClient(StdioClient):
    def __init__(self, binary, repository):
        environment = os.environ.copy()
        self.process = subprocess.Popen(
            [str(Path(binary).resolve()), "mcp", "github", "--repo", repository],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
            env=environment,
        )
        self.lines = queue.Queue()
        self.errors = []
        self.stdout_reader = threading.Thread(target=self._read_stdout, daemon=True)
        self.stderr_reader = threading.Thread(target=self._read_stderr, daemon=True)
        self.stdout_reader.start()
        self.stderr_reader.start()
        self.next_id = 1

    def receive(self):
        try:
            line = self.lines.get(timeout=60)
        except queue.Empty as error:
            raise AssertionError("Live MCP response timed out after 60 seconds") from error
        require(line is not None, "Server closed stdout before sending its response")
        response = json.loads(line)
        require(response.get("jsonrpc") == "2.0", "stdout contained a non-MCP message")
        return response


def live(binary):
    client = LiveClient(binary, LIVE_REPO)
    server = client.rpc("initialize", {
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": "github-benchmark", "version": "1"},
    })["result"]
    require(server["protocolVersion"] == PROTOCOL_VERSION, "Protocol mismatch")
    client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
    tools = client.rpc("tools/list", {})["result"]["tools"]
    calls = []
    try:
        listing, issues = record(binary, client, "list_issues", {
            "state": "open", "per_page": 20, "brief": True, "kind": "issue",
        })
        calls.append(listing)
        require(issues["items"], "No open issue in the live sample")
        issue_number = issues["items"][0]["number"]
        issue_call, _issue = record(binary, client, "get_issue", {"number": issue_number})
        calls.append(issue_call)
        brief_issue, _brief = record(binary, client, "get_issue", {
            "number": issue_number, "brief": True,
        })
        calls.append(brief_issue)
        comments, _comments = record(binary, client, "get_recent_comments", {
            "number": issue_number, "limit": 3,
        })
        calls.append(comments)
        pulls_call, pulls = record(binary, client, "list_pull_requests", {
            "state": "open", "per_page": 10, "brief": True,
        })
        calls.append(pulls_call)
        require(pulls["items"], "No open pull request in the live sample")
        number = pulls["items"][0]["number"]
        files_result = None
        commits_result = None
        pull_result = None
        for name, arguments in [
            ("get_pull_request", {"number": number, "brief": True}),
            ("get_pull_request", {"number": number}),
            ("list_pull_files", {"number": number, "per_page": 20}),
            ("get_check_runs", {"number": number}),
            ("get_review_comments", {"number": number, "limit": 3}),
            ("search_issues", {"query": "unicode", "per_page": 10, "brief": True}),
            ("list_commits", {"per_page": 10, "brief": True}),
            ("list_issues", {"state": "open", "per_page": 50, "brief": False}),
            ("list_issues", {"state": "open", "per_page": 50, "brief": True}),
        ]:
            measured, result = record(binary, client, name, arguments)
            if name == "list_pull_files":
                require(all("patch" not in row for row in result["items"]), "live file list included patches")
                files_result = result
            if name == "list_commits":
                commits_result = result
            if name == "get_pull_request" and not arguments.get("brief"):
                pull_result = result
            calls.append(measured)
        require(files_result and files_result["items"], "No changed file in the live pull request")
        path = files_result["items"][0]["filename"]
        diff, diff_result = record(binary, client, "get_pull_diff", {"number": number, "path": path})
        require("diff" in diff_result, "Live diff omitted the bounded text")
        calls.append(diff)
        require(commits_result and commits_result["items"], "No commit in the live sample")
        sha = commits_result["items"][0]["sha"]
        commit, commit_result = record(binary, client, "get_commit", {"sha": sha})
        require(all("patch" not in row for row in commit_result.get("files", [])),
                "Default commit view included a patch")
        calls.append(commit)
        # The newest issue and pull request can have empty threads. These
        # long-standing public records keep the comment comparison non-empty.
        conversation, _conversation = record(binary, client, "get_recent_comments", {
            "number": 1, "limit": 3,
        })
        calls.append(conversation)
        reviews, review_result = record(binary, client, "get_review_comments", {
            "number": 167856, "limit": 3,
        })
        require(review_result["comments"], "Expected review comments on the fixed live pull request")
        calls.append(reviews)
        called = {item["tool"] for item in calls}
        require(called == {tool["name"] for tool in tools}, "Live benchmark missed a discovered tool")
        client.finish()
    except Exception:
        client.process.kill()
        raise
    return {
        "mode": "live_public",
        "repository": LIVE_REPO,
        "tool_count": len(tools),
        "sample_issue": issue_number,
        "sample_pull_request": number,
        "sample_path": path,
        "sample_commit": sha,
        "comment_samples": {"conversation_issue": 1, "review_pull_request": 167856},
        "calls": calls,
        "raw_baselines": live_raw_baselines(
            binary, issue_number, number, path, sha, pull_result["pull_request"]["head"]["sha"]
        ),
        "authenticated": bool(os.environ.get("GITHUB_TOKEN")),
    }


def github_json(path, accept="application/vnd.github+json"):
    request = urllib.request.Request(
        "https://api.github.com" + path,
        headers={
            "Accept": accept,
            "User-Agent": "botmr-toolpack-benchmark",
            "X-GitHub-Api-Version": "2026-03-10",
        },
    )
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        request.add_header("Authorization", "Bearer " + token)
    with urllib.request.urlopen(request, timeout=40) as response:
        body = response.read()
    return body


def newest_comments(record_path, comments_path, count_field, limit=3):
    record = json.loads(github_json(record_path))
    count = int(record[count_field])
    if count == 0:
        return b"[]"
    size = limit
    first = (count - size) // size + 1 if count > size else 1
    last = (count + size - 1) // size
    rows = []
    for page in range(first, last + 1):
        query = urllib.parse.urlencode({"page": page, "per_page": size})
        rows.extend(json.loads(github_json(f"{comments_path}?{query}")))
    rows.sort(key=lambda row: row["id"])
    newest = list(reversed(rows[-limit:]))
    return json.dumps(newest, separators=(",", ":"), ensure_ascii=False).encode()


def live_raw_baselines(binary, issue_number, pull_number, path, sha, head_sha):
    owner, repo = LIVE_REPO.split("/")
    query = urllib.parse.urlencode({"q": f"repo:{LIVE_REPO} unicode", "per_page": 10})
    samples = {
        "open_issues_per_page_20": github_json(
            f"/repos/{owner}/{repo}/issues?state=open&per_page=20&sort=created&direction=desc"
        ),
        "issue": github_json(f"/repos/{owner}/{repo}/issues/{issue_number}"),
        "issue_comments_newest_3": newest_comments(
            f"/repos/{owner}/{repo}/issues/{issue_number}",
            f"/repos/{owner}/{repo}/issues/{issue_number}/comments",
            "comments",
        ),
        "issue_1_comments_newest_3": newest_comments(
            f"/repos/{owner}/{repo}/issues/1",
            f"/repos/{owner}/{repo}/issues/1/comments",
            "comments",
        ),
        "open_pull_requests_per_page_10": github_json(
            f"/repos/{owner}/{repo}/pulls?state=open&per_page=10"
        ),
        "pull_request": github_json(f"/repos/{owner}/{repo}/pulls/{pull_number}"),
        "pull_files_per_page_20": github_json(
            f"/repos/{owner}/{repo}/pulls/{pull_number}/files?per_page=20"
        ),
        "pull_diff": github_json(
            f"/repos/{owner}/{repo}/pulls/{pull_number}",
            accept="application/vnd.github.diff",
        ),
        "review_comments_newest_3": newest_comments(
            f"/repos/{owner}/{repo}/pulls/{pull_number}",
            f"/repos/{owner}/{repo}/pulls/{pull_number}/comments",
            "review_comments",
        ),
        "review_comments_167856_newest_3": newest_comments(
            f"/repos/{owner}/{repo}/pulls/167856",
            f"/repos/{owner}/{repo}/pulls/167856/comments",
            "review_comments",
        ),
        "check_runs": github_json(
            f"/repos/{owner}/{repo}/commits/{urllib.parse.quote(head_sha)}/check-runs?per_page=50"
        ),
        "search_unicode_per_page_10": github_json(f"/search/issues?{query}"),
        "commits_per_page_10": github_json(f"/repos/{owner}/{repo}/commits?per_page=10"),
        "commit": github_json(f"/repos/{owner}/{repo}/commits/{sha}"),
    }
    measured = {
        "note": "Minified GitHub response text for the same live sample. Diffs stay as unified text. Toolpack responses include wrappers.",
    }
    for name, body in samples.items():
        if name == "pull_diff":
            text = body.decode()
        else:
            text = json.dumps(json.loads(body), separators=(",", ":"), ensure_ascii=False)
        measured[name] = measure(binary, text)
    measured["pull_files_rows"] = len(json.loads(samples["pull_files_per_page_20"]))
    return measured


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    output = Path(args.output)
    require(not output.exists(), "output path must be new")
    binary = Path(args.binary)
    report = {
        "encoding": ENCODING,
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "offline": offline(str(binary)),
    }
    if args.live:
        report["live"] = live(str(binary))
    output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
