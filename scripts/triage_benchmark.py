#!/usr/bin/env python3
"""Replay public GitHub issue lists locally. Emit aggregate measurements only.

Python 3.9+, curl and the Toolpack binary. See docs/TRIAGE.md for the sampling
rule, comparison contracts, and limitations. No model requests or credentials.
"""
import argparse
import datetime as dt
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from mcp_smoke import StdioClient, require
from measure_mcp_fixture import ENCODING, PROTOCOL_VERSION, call_text, file_sha256

REPO = "rust-lang/rust"
VERSION = "2026-03-10"
URL = f"https://api.github.com/repos/{REPO}/issues?state=open&per_page=100&sort=created&direction=desc&page="
SIZE, PER_PAGE, READ = 50, 10, 5
KEYS = ("number", "title", "html_url", "state")
MODES = ("raw", "four_fields", "default", "brief")


def compact(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def capture(directory):
    issues, pages = {}, []
    for index in range(1, 6):
        url = URL + str(index)
        if directory:
            path = directory / f"page{index}.json"
            if path.stat().st_size > 4194304:
                raise ValueError("Page larger than 4 MiB")
            data = path.read_bytes()
            timestamp = dt.datetime.fromtimestamp(path.stat().st_mtime, dt.timezone.utc)
        else:
            data = subprocess.check_output([
                "curl", "--disable", "-fsS", "--max-time", "40", "--max-filesize", "4194304",
                "-H", "Accept: application/vnd.github+json", "-H", f"X-GitHub-Api-Version: {VERSION}", url,
            ])
            timestamp = dt.datetime.now(dt.timezone.utc)
        rows = json.loads(data)
        require(isinstance(rows, list) and 0 < len(rows) <= 100, "Invalid public issue page")
        pages.append({"url": url, "sha256": digest(data), "rows": len(rows),
                      "captured_utc": timestamp.isoformat(timespec="seconds")})
        for row in rows:
            if "pull_request" not in row:
                require(row["state"] == "open", "Expected open issues only")
                issues.setdefault(row["number"], row)
        if len(issues) >= SIZE:
            return list(issues.values())[:SIZE], pages
    raise ValueError("Fewer than 50 distinct open issues across five pages")


class MeteredClient(StdioClient):
    """Count serialized stdio messages in UTF-8 with LF line endings."""

    def __init__(self, *args):
        self.requests, self.responses = [], []
        super().__init__(*args)

    def send(self, message):
        line = json.dumps(message, ensure_ascii=False, separators=(",", ":")) + "\n"
        self.requests.append(line)
        super().send(message)

    def _read_stdout(self):
        for line in self.process.stdout:
            self.responses.append(line)
            self.lines.put(line)
        self.lines.put(None)

    def checkpoint(self):
        return len(self.requests), len(self.responses)

    def messages(self, start):
        return {"sent": self.requests[start[0]:], "received": self.responses[start[1]:]}


def replay(binary, fixture, issues, brief):
    client = MeteredClient(binary, fixture, REPO)
    lists, details = [], []
    try:
        server = client.rpc("initialize", {
            "protocolVersion": PROTOCOL_VERSION, "capabilities": {},
            "clientInfo": {"name": "triage-replay", "version": "1"},
        })["result"]
        require(server["protocolVersion"] == PROTOCOL_VERSION, "Protocol mismatch")
        client.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        tools = client.rpc("tools/list", {})["result"]["tools"]
        require({"list_issues", "get_issue", "get_recent_comments"} <= {t["name"] for t in tools},
                "This replay requires the beta GitHub connector")
        setup = client.messages((0, 0))
        start = client.checkpoint()
        page = 1
        while page is not None:
            args = {"state": "open", "page": page, "per_page": PER_PAGE}
            if brief:
                args["brief"] = True
            text, result = call_text(client, "list_issues", args)
            lists.append(text)
            offset = (page - 1) * PER_PAGE
            source = issues[offset:offset + PER_PAGE]
            require(len(result["items"]) == len(source) > 0, "Page size changed")
            for row, original in zip(result["items"], source):
                require(row["kind"] == "issue" and "body" not in row, "Unexpected issue view")
                require(all(row[k] == original[k] for k in KEYS), "Changed field or order")
                if brief:
                    require(set(row) == set(KEYS) | {"kind"}, "Unexpected brief fields")
            expected = page + 1 if offset + PER_PAGE < SIZE else None
            require(result["next_page"] == expected, "Pagination mismatch")
            page = result["next_page"]
        listing = client.messages(start)
        for original in issues:
            text, result = call_text(client, "get_issue", {"number": original["number"]})
            require(result["issue"] == original, "Detail did not match the list source")
            details.append(text)
            if len(details) == READ:
                workload = client.messages(start)
        single = None
        if brief:
            single, whole = call_text(client, "list_issues", {
                "state": "open", "page": 1, "per_page": SIZE, "brief": True,
            })
            combined = [item for page in lists for item in json.loads(page)["items"]]
            require(whole["items"] == combined and whole["next_page"] is None, "Different single page")
        client.finish()
    finally:
        client.close()
    return lists, details, {"setup": setup, "list": listing, "workload": workload}, tools, server, single


def measure_many(binary, root, texts):
    # Identity suite batches exact per-message counts in one tokenizer process.
    (root / "policy.json").write_text('{"name":"identity","version":1}', encoding="utf-8")
    cases = []
    for index, text in enumerate(texts):
        name = f"payload{index}.json"
        (root / name).write_bytes(text.encode())
        cases.append({"name": name, "original": name, "candidate": name, "policy": "policy.json"})
    suite = root / "suite.json"
    suite.write_text(compact({"version": 1, "encoding": ENCODING, "cases": cases}), encoding="utf-8")
    report = json.loads(subprocess.check_output(
        [str(binary.resolve()), "test", str(suite), "--json"], timeout=180, stderr=subprocess.PIPE))
    require(report["passed"] and report["encoding"] == ENCODING, "Tokenizer suite failed")
    require(len(report["cases"]) == len(texts), "Missing measurement")
    result = {}
    for text, case in zip(texts, report["cases"]):
        metrics = case["evaluation"]["original"]
        require(metrics["sha256"] == digest(text.encode()), "Measurement digest mismatch")
        result[text] = metrics["tokens"]
    return result


def run(binary, directory):
    if not binary.is_file():
        raise FileNotFoundError("Toolpack executable does not exist")
    binary_hash = file_sha256(binary)
    issues, pages = capture(directory)
    fixture_text = compact({"repository": REPO, "issues": issues})
    batches = [issues[i:i + PER_PAGE] for i in range(0, SIZE, PER_PAGE)]
    lists = {"raw": [compact(batch) for batch in batches],
             "four_fields": [compact([{k: row[k] for k in KEYS} for row in batch]) for batch in batches]}
    wire = {}
    with tempfile.TemporaryDirectory(prefix="toolpack-triage-") as tmp:
        root = Path(tmp)
        fixture = root / "issues.json"
        fixture.write_bytes(fixture_text.encode())
        lists["default"], details, wire["default"], tools, server, _ = replay(binary, fixture, issues, False)
        lists["brief"], other, wire["brief"], tools2, server2, single = replay(binary, fixture, issues, True)
        require(details == other and tools == tools2 and server == server2, "Inconsistent replay")
        texts = [text for group in lists.values() for text in group] + details + [compact(tools), single]
        texts += [line for mode in wire.values() for phase in mode.values()
                  for lines in phase.values() for line in lines]
        counts = measure_many(binary, root, list(dict.fromkeys(texts)))

    require(binary_hash == file_sha256(binary), "Toolpack binary changed during replay")

    def stats(lines):
        return {"messages": len(lines), "utf8_bytes": sum(len(line.encode()) for line in lines),
                "tokens": sum(counts[line] for line in lines)}

    extra = [0]
    for text in details:
        extra.append(extra[-1] + counts[text])
    baseline = stats(lists["raw"])["tokens"]
    results = {}
    for mode in MODES:
        summary = stats(lists[mode])
        fetched = 0 if mode == "raw" else READ
        total = summary["tokens"] + extra[fetched]
        results[mode] = {
            "page_tokens": [counts[t] for t in lists[mode]], "list_tokens": summary["tokens"],
            "detail_tokens": extra[fetched], "workload_tokens": total,
            "list_and_detail_calls": len(batches) + fetched,
            "workload_reduction_vs_raw_pct": round(100 * (baseline - total) / baseline, 2),
            "first_detail_count_at_or_above_raw": None if mode == "raw" else next(
                (n for n, delta in enumerate(extra) if summary["tokens"] + delta >= baseline), None),
        }
    wire_stats = {
        mode: {phase: {direction: stats(lines) for direction, lines in messages.items()}
               for phase, messages in phases.items()} for mode, phases in wire.items()
    }
    return {
        "schema": 1, "scope": "Local replay of public API list records. No model or billing measurements.",
        "provenance": {"repository": REPO, "api_version": VERSION, "source_pages": pages,
                       "fixture_sha256": digest(fixture_text.encode()), "binary_sha256": binary_hash,
                       "toolpack_version": server["serverInfo"]["version"], "protocol": PROTOCOL_VERSION},
        "encoding": ENCODING, "issue_numbers_in_replay_order": [row["number"] for row in issues],
        "per_page": PER_PAGE, "details_requested": READ, "minimal_fields": KEYS,
        "results": results, "cumulative_detail_tokens_from_zero": extra,
        "brief_pagination": {
            "single_page_tokens": counts[single], "multiple_page_tokens": results["brief"]["list_tokens"],
            "extra_tokens": results["brief"]["list_tokens"] - counts[single],
            "extra_calls": len(batches) - 1,
        },
        "tool_names": [tool["name"] for tool in tools],
        "minified_tool_definitions_tokens": counts[compact(tools)], "stdio": wire_stats,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--pages-dir", type=Path, help="Read saved public API page1.json, page2.json, ... offline")
    parser.add_argument("--output", type=Path, help="Also save the aggregate report in a new file")
    args = parser.parse_args()
    try:
        if args.output and args.output.exists():
            parser.error("Output file already exists. Choose a new path.")
        report = json.dumps(run(args.binary, args.pages_dir), indent=2) + "\n"
        if args.output:
            with args.output.open("x", encoding="utf-8") as stream:
                stream.write(report)
        print(report, end="")
    except (AssertionError, ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as exc:
        sys.exit(f"Benchmark stopped ({type(exc).__name__}). Check the binary, API pages and output path.")
