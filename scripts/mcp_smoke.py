#!/usr/bin/env python3
"""Offline smoke test of a Toolpack binary over its real MCP stdio transport.

Requires only Python 3's standard library. This verifies protocol/data flow,
not the behavior or token billing of Claude, Codex, ChatGPT, or Gemini.
"""

import argparse
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading


DETAIL_MARKER = "DETAIL_ONLY_SENTINEL"
INPUT_SECRET = "MCP_SMOKE_SECRET_MUST_NOT_APPEAR"


def require(condition, message):
    if not condition:
        raise AssertionError(message)


class StdioClient:
    def __init__(self, binary, fixture, repository):
        environment = os.environ.copy()
        # Fixture tests never need, transmit, or print a real credential.
        environment.pop("GITHUB_TOKEN", None)
        environment.pop("GH_TOKEN", None)
        self.process = subprocess.Popen(
            [str(binary.resolve()), "mcp", "github", "--repo", repository,
             "--fixture", str(fixture.resolve())],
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

    def _read_stdout(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def _read_stderr(self):
        self.errors.append(self.process.stderr.read())

    def send(self, message):
        self.process.stdin.write(json.dumps(message, ensure_ascii=False, separators=(",", ":")) + "\n")
        self.process.stdin.flush()

    def receive(self):
        try:
            line = self.lines.get(timeout=10)
        except queue.Empty as error:
            raise AssertionError("MCP response timed out after 10 seconds") from error
        require(line is not None, "Server closed stdout before sending its response")
        require(INPUT_SECRET not in line, "Server echoed a supplied credential")
        response = json.loads(line)
        require(response.get("jsonrpc") == "2.0", "stdout contained a non-MCP message")
        return response

    def rpc(self, method, params=None):
        request_id = self.next_id
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": request_id, "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)
        response = self.receive()
        require(response.get("id") == request_id, "Response ID did not match its request")
        return response

    def call(self, name, arguments, error=False):
        response = self.rpc("tools/call", {"name": name, "arguments": arguments})
        require("error" not in response, "Unexpected JSON-RPC error: " + str(response))
        result = response["result"]
        require(result.get("isError") is error, "Unexpected tool error status")
        require("structuredContent" not in result, "Payload was duplicated in structuredContent")
        require(len(result["content"]) == 1, "Expected exactly one text content block")
        require(result["content"][0]["type"] == "text", "Expected JSON text output")
        return json.loads(result["content"][0]["text"])

    def finish(self):
        self.process.stdin.close()
        require(self.process.wait(timeout=10) == 0, "Server failed while closing stdin")
        self.stdout_reader.join(timeout=5)
        self.stderr_reader.join(timeout=5)
        stderr = "".join(self.errors)
        require("COMMENT_ONLY_SENTINEL" not in stderr, "Comment text logged on stderr")
        require(DETAIL_MARKER not in stderr, "Raw issue body was logged on stderr")
        require(INPUT_SECRET not in stderr, "A supplied credential was logged on stderr")
        while not self.lines.empty():
            require(self.lines.get_nowait() is None, "Unexpected extra stdout after the session")

    def close(self):
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait(timeout=5)
        if self.process.stdin and not self.process.stdin.closed:
            self.process.stdin.close()
        self.stdout_reader.join(timeout=5)
        self.stderr_reader.join(timeout=5)
        self.process.stdout.close()
        self.process.stderr.close()


def run(binary, fixture):
    with fixture.open(encoding="utf-8") as stream:
        source = json.load(stream)
    repository = source["repository"]
    issues = source["issues"]
    detail_source = next((issue for issue in issues if DETAIL_MARKER in (issue.get("body") or "")), None)
    require(detail_source is not None, "Use the shipped demo fixture containing DETAIL_ONLY_SENTINEL")
    client = StdioClient(binary, fixture, repository)
    checks = []
    try:
        initialization = client.rpc("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "toolpack-offline-smoke", "version": "1"},
        })
        server = initialization["result"]
        require(server["protocolVersion"] == "2025-11-25", "Protocol negotiation failed")
        require("tools" in server["capabilities"], "Server did not advertise tools")
        require("synthetic" in server["instructions"], "Fixture provenance was not advertised")
        require(repository in server["instructions"], "Bound repository was not advertised")
        client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        checks.append("initialize_and_initialized")

        discovery = client.rpc("tools/list")["result"]
        require([tool["name"] for tool in discovery["tools"]] == [
                    "list_issues", "get_issue", "get_recent_comments", "search_issues",
                    "list_pull_requests", "get_pull_request", "list_pull_files", "get_pull_diff",
                    "get_review_comments", "get_check_runs", "list_commits", "get_commit"],
                "Expected the read-only GitHub tool set")
        for tool in discovery["tools"]:
            require(tool["inputSchema"]["additionalProperties"] is False, "Tool schema allowed extra fields")
            require(tool["annotations"]["readOnlyHint"] is True, "Tool did not advertise read-only behavior")
        checks.append("tool_discovery")

        seen = []
        page = 1
        while page is not None:
            require(1 <= page <= 100, "Unexpected pagination boundary")
            listing = client.call("list_issues", {"state": "all", "page": page, "per_page": 5})
            require(DETAIL_MARKER not in json.dumps(listing), "Detailed body reached the list result")
            require(listing["repository"] == repository, "Repository binding changed")
            for issue in listing["items"]:
                require("body" not in issue, "A list item included a body")
                require(all(key in issue for key in ("id", "number", "title", "state", "html_url", "labels", "kind")),
                        "A projected list item lost a required field")
                seen.append(issue["number"])
            next_page = listing["next_page"]
            require(listing["has_more"] is (next_page is not None), "Pagination flags disagree")
            require(next_page is None or next_page == page + 1, "Pagination did not advance")
            page = next_page
        require(seen == [issue["number"] for issue in issues], "Rows were lost, reordered, or duplicated")
        checks.extend(["projection_before_response", "pagination_preserves_all_rows"])

        brief = client.call("list_issues", {"state": "all", "per_page": 50, "brief": True})
        expected = [{"number": row["number"], "title": row["title"], "state": row["state"],
                     "html_url": row["html_url"], "kind": "pull_request" if "pull_request" in row else "issue"}
                    for row in issues]
        require(brief["items"] == expected, "Brief view must retain exactly five fields in source order")
        require(not brief["has_more"] and brief["checked_values"] == 9 + 5 * len(issues),
                "Brief view checks or pagination differed")
        checks.append("brief_scan")

        detail = client.call("get_issue", {"number": detail_source["number"]})
        require(DETAIL_MARKER in detail["issue"]["body"], "Details could not be retrieved on demand")
        require(detail["comments_included"] is False, "Details incorrectly claimed to include comments")
        checks.append("on_demand_details")

        recent = client.call("get_recent_comments", {"number": 2, "limit": 1})
        require(recent["returned_count"] == 1 and recent["total_comments"] == 2,
                "Expected one of two fixture comments")
        require(recent["incomplete"] and recent["has_more"] and not recent["truncated"],
                "A bounded tail must indicate older comments are missing")
        require(recent["comments"][0]["id"] == 90003
                and "COMMENT_ONLY_SENTINEL" in recent["comments"][0]["body"],
                "Expected newest fixture comment")
        require("COMMENT_ONLY_SENTINEL" not in json.dumps(brief), "Comment text leaked to the scan")
        checks.append("bounded_recent_comments")

        client.call("list_issues", {"brief": "true"}, error=True)
        client.call("get_recent_comments", {"number": 2, "limit": 11}, error=True)
        client.call("get_recent_comments", {"number": 2, "token": INPUT_SECRET}, error=True)
        invalid = client.call("list_issues", {"repository": "other/repo", "token": INPUT_SECRET}, error=True)
        require(invalid["code"] == "invalid_arguments", "Extra arguments were not rejected")
        client.call("list_issues", {"per_page": 101}, error=True)
        client.call("get_issue", {"number": 0}, error=True)
        client.call("get_issue", {"number": max(issue["number"] for issue in issues) + 1}, error=True)
        unknown = client.rpc("tools/call", {"name": "write_issue", "arguments": {}})
        require(unknown["error"]["code"] == -32602, "Unknown tool was not rejected")
        checks.append("tool_and_argument_errors")

        issues_only = client.call("list_issues", {"state": "all", "per_page": 50, "kind": "issue", "brief": True})
        require(all(row["kind"] == "issue" for row in issues_only["items"]), "kind=issue kept a pull request")
        require(issues_only["kind_filtered"] is True, "Kind filter was not reported")
        searched = client.call("search_issues", {"query": "Unicode", "brief": True})
        require(any(row["number"] == 1 for row in searched["items"]), "Search missed the Unicode fixture issue")
        require("DETAIL_ONLY_SENTINEL" not in json.dumps(searched), "Search returned an issue body")
        pulls = client.call("list_pull_requests", {"state": "open", "brief": True})
        require([row["number"] for row in pulls["items"]] == [4], "Expected fixture pull request 4")
        files = client.call("list_pull_files", {"number": 4})
        require(files["items"][0]["filename"] == "src/details.rs", "Expected fixture changed file")
        require("patch" not in files["items"][0], "Default file list included a patch")
        diff = client.call("get_pull_diff", {"number": 4, "path": "src/details.rs"})
        require("PULL_PATCH_SENTINEL" in diff["diff"] and diff["incomplete"] is False, "Expected fixture patch")
        reviews = client.call("get_review_comments", {"number": 4, "limit": 1})
        require("REVIEW_ONLY_SENTINEL" in reviews["comments"][0]["body"], "Expected newest review comment")
        checks_result = client.call("get_check_runs", {"number": 4})
        require(checks_result["items"][1]["conclusion"] == "failure", "Expected fixture lint failure")
        commits = client.call("list_commits", {"brief": True})
        require(commits["items"][0]["subject"] == "Add an issue details command", "Expected fixture commit")
        brief_issue = client.call("get_issue", {"number": 1, "brief": True})
        require(brief_issue["view"] == "brief" and "café_தமிழ்.txt" in brief_issue["issue"]["body"],
                "Brief issue detail lost the body")
        require("avatar_url" not in json.dumps(brief_issue), "Brief issue detail kept nested user metadata")
        checks.append("github_review_tools")

        require("result" in client.rpc("ping"), "Ping failed")
        client.finish()
        checks.extend(["ping", "clean_eof_shutdown", "stdout_protocol_only"])
        return {
            "status": "pass",
            "mode": "offline_synthetic_fixture",
            "server_version": server["serverInfo"]["version"],
            "repository": repository,
            "rows_verified": len(seen),
            "checks": checks,
            "live_model_evaluation": False,
        }
    finally:
        client.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="Path to a built or extracted toolpack executable")
    parser.add_argument("--fixture", type=Path,
                        default=Path(__file__).resolve().parent.parent / "examples" / "github-demo.json",
                        help="Path to the shipped github-demo.json fixture")
    args = parser.parse_args()
    try:
        result = run(args.binary, args.fixture)
    except (AssertionError, KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        print("MCP smoke test failed: " + str(error), file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
