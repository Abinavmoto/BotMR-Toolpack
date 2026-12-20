# How many issue bodies do you actually need?

We replayed 50 open issues from [rust-lang/rust](https://github.com/rust-lang/rust/issues) through Toolpack 0.2.0-beta.1 on 20 December 2026 at 20:14 UTC. The task was to list all 50 and read the first five in full. **Brief mode used 13,030 response-text tokens, compared with 99,360 for full API records and 12,560 for a four-field script.** The script was smallest. Toolpack's extra 470 tokens carried issue type, pagination and verification metadata.

[Aggregate results, issue numbers and hashes](evidence/triage.json) · [Replay script](../scripts/triage_benchmark.py)

## Five list pages, five full records

Each row covers the same issues in the same order. Counts use `o200k_base`, measured separately per response and summed.

| What the client receives | List tokens | Detail tokens | Total | Calls | Fewer tokens vs raw |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full minified GitHub records | 99,360 | 0 | 99,360 | 5 | — |
| Four-field script | 2,461 | 10,099 | 12,560 | 10 | 87.36% |
| Toolpack default | 7,463 | 10,099 | 17,562 | 10 | 82.32% |
| Toolpack with `brief: true` | 2,931 | 10,099 | 13,030 | 10 | 86.89% |

- **Full records** already contain the bodies. Reading them requires no second call.
- **Four-field script** selects `number`, `title`, `html_url` and `state` in Python. Its bare arrays omit page metadata, type and checks. Use this approach when those fields suffice and you control the client.
- **Brief** adds `kind` to those fields and returns checked pages. This sample excludes PRs in advance. On a live repository, `kind` distinguishes issues from PRs.
- **Default** also keeps compact label names, assignee logins, dates, comment counts and IDs. Choose it for triage by ownership or labels. Nested GitHub label, assignee and pull-request objects stay on `get_issue`.

On this same capture, the previous default list used 31,406 tokens. Compacting those nested objects cut the default list to 7,463.

The script and both Toolpack views charge the same five complete `get_issue` responses, including their wrappers. Calls count logical pages and details after sampling. Only the two Toolpack modes actually use MCP. The other rows are computed comparisons. None of these numbers measure billed usage, model quality or latency.

## How much does pagination add?

In a separate call with `brief: true` and `per_page: 50`, one list used **2,703 tokens**. The five ten-item pages used 2,931. Paging added 228 tokens and four calls for the same 50 rows. The script checks the combined rows against that single page.

A separate replay of the first 50 live open rows, including pull requests, used 7,931 tokens for one default page of 50 and 2,428 tokens for the matching brief page. Larger pages can still hit the connector's output limits on repositories with longer titles or denser labels.

## When fetching details costs more

The replay also requested every full record in order. The table adds the measured cost of the first *N* details to the list. The default view first reached the raw total at **47** details. Brief reached it at **49**. The four-field view reached it at **50**.

| Full records read | Raw | Four fields | Default | Brief |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 99,360 | 2,461 | 7,463 | 2,931 |
| 5 | 99,360 | 12,560 | 17,562 | 13,030 |
| 46 | 99,360 | 94,013 | 99,015 | 94,483 |
| 47 | 99,360 | 95,602 | 100,604 | 96,072 |
| 48 | 99,360 | 97,194 | 102,196 | 97,664 |
| 49 | 99,360 | 98,939 | 103,941 | 99,409 |
| 50 | 99,360 | 102,811 | 107,813 | 103,281 |

The five selected details were relatively short. Choosing different issues changes the break-even point. If every body matters, a full list avoids the extra round trips.

## MCP framing

The first table counts the text inside MCP responses. For comparison, the local stdio test also measured complete JSON-RPC lines, including escaping and LF endings. It used a Linux debug build of the beta. Requests include the tool names and arguments.

| Session phase | Client → server tokens | Server → client tokens |
| --- | ---: | ---: |
| Setup and discovery, per session | 83 | 606 |
| Default, five pages and five details | 375 | 18,978 |
| Brief, five pages and five details | 395 | 13,856 |

The three tool definitions alone took 435 tokens as a minified JSON array. Discovery already includes them. Do not add the payload table to the wire totals. Clients can reformat messages, cache schemas, omit wire details or send the same content on several turns. We made no model calls and measured no prompts, answers, retries, or provider charges. We did not request conversation comments.

## Repeat the experiment

From an extracted release directory, run the following with Python 3.9+ and curl. On Windows use `python` and `.\toolpack.exe`. From a source checkout, build with `cargo build --locked` and use `target/debug/toolpack`.

```sh
python3 scripts/triage_benchmark.py --binary ./toolpack --output my-triage.json
```

1. The script reads public GitHub REST issue pages without authentication, sorted by creation time descending. It keeps the first 50 distinct open issues after excluding PRs. Two 100-row source pages supplied this run. The sampler stops after five pages if it cannot find enough issues.
2. It replays the selected records locally in five pages of ten through the actual stdio server, follows `next_page`, checks field values and row order, and compares every detail with its captured source. These are frozen list records. A live detail endpoint may return changed data or additional fields.
3. Both baselines use compact UTF-8 arrays with sorted keys. The two Toolpack views use exact returned text. An identity fixture suite measures the original bytes of every unique payload and checks their hashes. Repeated messages count each time.
4. Raw records live in temporary files during the replay. The report contains counts, provenance, issue numbers and hashes. Its output path must be new.

The live sample changes as issues open, close or move between pages. One repository and one ordering cannot establish typical savings. To rerun against your own saved responses, pass `--pages-dir /path/to/pages` with `page1.json`, `page2.json`, etc. from the same endpoints. Offline timestamps use file modification times. The published hashes identify this capture, but cannot recreate it. The repository deliberately excludes issue text and account data.
