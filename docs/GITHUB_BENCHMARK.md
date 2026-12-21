# GitHub tool benchmark

On 21 December 2026 at 09:31 IST, we measured every read-only GitHub tool against the offline fixture and one live rust-lang/rust sample. Counts are `o200k_base` tokens in the JSON text each tool returned. The run made no model calls and recorded no billed usage. The live repository had changed since the earlier capture that morning, so several raw counts moved.

[Aggregate evidence](evidence/github-tools.json) · [Replay script](../scripts/github_benchmark.py) · [50-issue triage replay](TRIAGE.md)

The live sample used issue 167956, pull request 167954, commit `47a8f579a69d8698076118bb70e11452ce91d6b3`, conversation comments on issue 1, and review comments on pull request 167856. Raw baselines are minified GitHub responses for those same records. Comment baselines are the newest three comments, the same window Toolpack returns. Toolpack text includes its own wrapper, so a full record can be slightly larger than the raw GitHub record. The recorded default list omitted `brief`. Current source keeps that labeled view when `brief` is sent as false. An omitted `brief` on a page above 1,500 tokens can select the brief view instead.

## Live sample

| Call | Toolpack tokens | Raw GitHub tokens | Fewer tokens vs raw |
| --- | ---: | ---: | ---: |
| 20 open issues, `brief` and `kind=issue` | 414 | 44,549 | 99.07% |
| 50 open rows, default list | 8,213 | 93,706 | 91.24% |
| 50 open rows, `brief` | 2,487 | 93,706 | 97.35% |
| Issue 167956, full `get_issue` | 1,713 | 1,691 | — |
| Issue 167956, `brief` | 1,057 | 1,691 | 37.49% |
| Three conversation comments on issue 1 | 326 | 1,523 | 78.59% |
| 10 open pull requests, `brief` | 528 | 57,712 | 99.09% |
| Pull request 167954, brief | 65 | 5,213 | 98.75% |
| Pull request 167954, default full record | 5,235 | 5,213 | — |
| Changed files, patches omitted | 629 | 15,232 | 95.87% |
| One-file diff | 831 | 11,005 for the whole pull-request diff | 92.45% |
| Check runs | 737 | 11,408 | 93.54% |
| Three review comments on pull request 167856 | 359 | 2,627 | 86.33% |
| Search `unicode`, 10 brief rows | 542 | 17,893 | 96.97% |
| 10 recent commits, brief | 922 | 17,362 | 94.69% |
| One commit, patches omitted | 1,871 | 48,491 | 96.14% |

The 20-row issue list is not the same page as the raw 20-row array. Toolpack fetched that page and then kept issue rows only. The 50-row lists include pull requests, matching the raw page.

Issue 167956 had no conversation comments, and pull request 167954 had no review comments. Those empty threads returned 50 and 41 Toolpack tokens. The table uses issue 1 and pull request 167856 so the comment comparison includes real text.

A full `get_issue` or default `get_pull_request` keeps the GitHub record and adds a small wrapper. Use `brief` when the task does not need that record. File lists and commit reads omit patches unless `include_patch` is true. A diff can stop at 64 KiB or 12,000 tokens and then sets `truncated` or `incomplete`.

## Offline fixture

The synthetic repository returned 12 tools. Their minified schemas used 1,652 tokens. The separate triage replay counted the same schemas as 1,641 tokens because it serializes the discovered tool array differently.

| Call | Tokens |
| --- | ---: |
| Raw 12-row issue array | 4,385 |
| `list_issues` all, 100 rows | 1,203 |
| Same list, brief | 454 |
| Brief issues only | 440 |
| `search_issues` Unicode, brief | 111 |
| `get_issue` 1 | 397 |
| `get_issue` 1, brief | 304 |
| `get_recent_comments` issue 2, limit 1 | 135 |
| `list_pull_requests` brief | 74 |
| `get_pull_request` 4 | 174 |
| `get_pull_request` 4, brief | 54 |
| `list_pull_files` 4 | 95 |
| `get_pull_diff` `src/details.rs` | 90 |
| `get_review_comments` limit 1 | 121 |
| `get_check_runs` | 103 |
| `list_commits` brief | 80 |
| `get_commit` | 118 |

The demo's published raw array is 4,397 tokens because that measurement sorts object keys. This benchmark minifies the fixture array without sorting keys.

## Repeat the measurement

```sh
cargo build --locked
python3 scripts/github_benchmark.py --binary ./target/debug/toolpack --output my-github-benchmark.json
GITHUB_TOKEN=... python3 scripts/github_benchmark.py --binary ./target/debug/toolpack --live --output my-github-live.json
```

Use a new output path. Live mode reads public rust-lang/rust data. The token stays in the process environment. The report stores counts, sample numbers and hashes. It does not store issue text, diffs or credentials.

One repository and one moment cannot establish typical savings. A later capture can choose a different pull request, and a task that needs the full record should call the full view.
