#!/usr/bin/env python3
"""Measure the shipped synthetic fixture through Toolpack's actual MCP server.

This compares the minified raw GitHub issue array with the exact JSON text
returned by list_issues, and with that list plus one scripted get_issue call.
It measures payload text only. No model, network, or provider billing is used.
Requires only Python 3's standard library and a built Toolpack executable.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from mcp_smoke import DETAIL_MARKER, StdioClient, require


ENCODING = "o200k_base"
PROTOCOL_VERSION = "2025-11-25"


def file_sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def measure(binary, text):
    environment = os.environ.copy()
    environment.pop("GITHUB_TOKEN", None)
    environment.pop("GH_TOKEN", None)
    process = subprocess.run(
        [str(binary.resolve()), "measure", "-", "--encoding", ENCODING, "--json"],
        input=text,
        text=True,
        encoding="utf-8",
        capture_output=True,
        timeout=30,
        check=False,
        env=environment,
    )
    require(process.returncode == 0, "Toolpack failed to measure a payload")
    measured = json.loads(process.stdout)
    require(measured["encoding"] == ENCODING, "Toolpack used a different encoding")
    result = measured["metrics"]
    encoded = text.encode("utf-8")
    require(result["bytes"] == len(encoded), "Measured byte count does not match the exact text")
    require(result["sha256"] == hashlib.sha256(encoded).hexdigest(),
            "Measured hash does not match the exact text")
    return result


def call_raw(client, name, arguments):
    response = client.rpc("tools/call", {"name": name, "arguments": arguments})
    require("error" not in response, "MCP returned a JSON-RPC error")
    result = response["result"]
    require(result.get("isError") is False, "MCP returned a tool error")
    require("structuredContent" not in result, "Payload was duplicated in structuredContent")
    require(len(result["content"]) == 1, "Expected one MCP text block")
    block = result["content"][0]
    require(block["type"] == "text", "Expected a text response")
    return block["text"]


def call_text(client, name, arguments):
    text = call_raw(client, name, arguments)
    return text, json.loads(text)


def comparison(baseline, payloads):
    tokens = sum(payload["tokens"] for payload in payloads)
    return {
        "response_text_payloads": len(payloads),
        "response_text_bytes_sum": sum(payload["bytes"] for payload in payloads),
        "response_text_tokens_sum": tokens,
        "fewer_text_tokens_than_raw_array": baseline["tokens"] - tokens,
        "text_token_reduction_percent_vs_raw_array": round(
            (baseline["tokens"] - tokens) * 100 / baseline["tokens"], 2
        ),
    }


def run(binary, fixture):
    with fixture.open(encoding="utf-8") as stream:
        source = json.load(stream)
    issues = source["issues"]
    require(len(issues) == 12, "Use the shipped 12-record github-demo.json fixture")
    issue_one = next((issue for issue in issues if issue["number"] == 1), None)
    require(issue_one is not None, "Fixture issue 1 is missing")
    require(DETAIL_MARKER in (issue_one.get("body") or ""), "Fixture detail marker is missing")
    # Normalize only the raw baseline's formatting. Do not reserialize the
    # actual MCP response text before measuring it.
    raw_text = json.dumps(issues, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
    list_arguments = {"state": "all", "page": 1, "per_page": 100}
    detail_arguments = {"number": 1}
    client = StdioClient(binary, fixture, source["repository"])
    try:
        initialization = client.rpc("initialize", {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "toolpack-fixture-measurement", "version": "1"},
        })
        require("result" in initialization, "MCP initialization failed")
        server = initialization["result"]
        require(server["protocolVersion"] == PROTOCOL_VERSION, "Protocol negotiation failed")
        client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        list_text, listing = call_text(client, "list_issues", list_arguments)
        detail_text, detail = call_text(client, "get_issue", detail_arguments)
        client.finish()
    finally:
        client.close()

    rows = listing["items"]
    order_preserved = [row["number"] for row in rows] == [issue["number"] for issue in issues]
    require(order_preserved, "The list changed the source record order or count")
    require(listing["has_more"] is False and listing["next_page"] is None,
            "The requested page did not contain the complete synthetic fixture")
    require(all("body" not in row for row in rows), "An issue body appeared in the list view")
    require(DETAIL_MARKER not in list_text, "The detail marker appeared in the list text")
    require(DETAIL_MARKER in detail_text, "The requested detail marker was not returned")
    require(detail["issue"] == issue_one, "The detail record differed from the source fixture")
    require(detail["comments_included"] is False, "Detail incorrectly claimed to fetch comments")
    require(listing["checked_values"] > 0, "No preservation checks were reported")

    raw_metrics = measure(binary, raw_text)
    list_metrics = measure(binary, list_text)
    detail_metrics = measure(binary, detail_text)
    return {
        "schema_version": 1,
        "measurement_scope": {
            "mode": "offline_synthetic_fixture",
            "encoding": ENCODING,
            "model_calls": 0,
            "network_requests": 0,
            "counted": "UTF-8 payload text, using Toolpack measure and its named encoding",
            "aggregation": "Each text payload is measured separately; list-plus-detail sums those counts",
            "detail_selection": "Issue 1 was requested by this script, not selected by an agent",
            "excluded": [
                "system and user prompts",
                "tool definitions and schemas",
                "tool-call arguments and model-generated tool calls",
                "MCP JSON-RPC envelopes and transport string escaping",
                "provider message framing and tokenizer differences",
                "other agent steps, retries, and model output",
                "provider billing and monetary cost",
            ],
            "interpretation": (
                "These are fixture payload-size comparisons. They do not measure model task quality, "
                "total agent tokens, latency, billing, or generally achievable savings. "
                "The projected list deliberately omits issue bodies and other fields."
            ),
        },
        "provenance": {
            "repository": source["repository"],
            "fixture_sha256": file_sha256(fixture),
            "binary_sha256": file_sha256(binary),
            "server_version": server["serverInfo"]["version"],
            "mcp_protocol_version": server["protocolVersion"],
        },
        "requests": [
            {"tool": "list_issues", "arguments": list_arguments},
            {"tool": "get_issue", "arguments": detail_arguments},
        ],
        "payloads": {
            "raw_github_array_minified": {
                "representation": "Fixture issues array, sorted object keys and minified UTF-8 JSON; no page wrapper",
                **raw_metrics,
            },
            "list_issues_text": {
                "representation": "Exact MCP text block, including list pagination and preservation metadata",
                **list_metrics,
            },
            "get_issue_1_text": {
                "representation": "Exact MCP text block, including full issue 1 and its response metadata",
                **detail_metrics,
            },
        },
        "comparisons": {
            "list_only": comparison(raw_metrics, [list_metrics]),
            "list_plus_one_detail": comparison(raw_metrics, [list_metrics, detail_metrics]),
        },
        "checks": {
            "source_rows": len(issues),
            "returned_list_rows": len(rows),
            "record_order_preserved": order_preserved,
            "checked_values": listing["checked_values"],
            "returned_pull_request_rows": sum(row["kind"] == "pull_request" for row in rows),
            "list_contains_body_fields": any("body" in row for row in rows),
            "raw_array_contains_detail_sentinel": DETAIL_MARKER in raw_text,
            "list_contains_detail_sentinel": DETAIL_MARKER in list_text,
            "detail_contains_detail_sentinel": DETAIL_MARKER in detail_text,
            "detail_record_matches_source": detail["issue"] == issue_one,
            "comments_fetched": detail["comments_included"],
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--fixture", type=Path,
                        default=Path(__file__).resolve().parent.parent / "examples" / "github-demo.json")
    parser.add_argument("--output", type=Path, help="Also write the JSON report to this path")
    args = parser.parse_args()
    try:
        result = run(args.binary, args.fixture)
        report = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
        if args.output is not None:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(report, encoding="utf-8")
    except (AssertionError, KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        print("MCP fixture measurement failed: " + str(error), file=sys.stderr)
        return 1
    print(report, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
