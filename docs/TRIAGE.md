# How many issue bodies do you actually need?

We replayed 50 open issues from [rust-lang/rust](https://github.com/rust-lang/rust/issues) through Toolpack 0.2.0-beta.1 on 21 December 2026 at 08:01 IST. The task was to list all 50 and read the first five in full. **Brief mode used 12,237 response-text tokens, compared with 105,659 for full API records and 11,767 for a four-field script.** The script was smallest. Toolpack's extra 470 tokens carried issue type, pagination and verification metadata.

[Aggregate results, issue numbers and hashes](evidence/triage.json) · [Replay script](../scripts/triage_benchmark.py)

## Five list pages, five full records

Each row covers the same issues in the same order. Counts use `o200k_base`, measured separately per response and summed.

| What the client receives | List tokens | Detail tokens | Total | Calls | Fewer tokens vs raw |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full minified GitHub records | 105,659 | 0 | 105,659 | 5 | — |
| Four-field script | 2,456 | 9,311 | 11,767 | 10 | 88.86% |
| Toolpack default | 7,453 | 9,311 | 16,764 | 10 | 84.13% |
| Toolpack with `brief: true` | 2,926 | 9,311 | 12,237 | 10 | 88.42% |

- **Full records** already contain the bodies. Reading them requires no second call.
- **Four-field script** selects `number`, `title`, `html_url` and `state` in Python. Its bare arrays omit page metadata, type and checks. Use this approach when those fields suffice and you control the client.
- **Brief** adds `kind` to those fields and returns checked pages. This sample excludes PRs in advance. On a live repository, `kind` distinguishes issues from PRs.
- **Default** also keeps compact label names, assignee logins, dates, comment counts and IDs. Choose it for triage by ownership or labels. Nested GitHub label, assignee and pull-request objects stay on `get_issue`. The recorded default omitted `brief`. Current source keeps those labeled rows when `brief` is false. An omitted `brief` on a page above 1,500 tokens can select the brief view.

The script and both Toolpack views charge the same five complete `get_issue` responses, including their wrappers. Calls count logical pages and details after sampling. Only the two Toolpack modes actually use MCP. The other rows are computed comparisons. None of these numbers measure billed usage, model quality or latency.

## How much does pagination add?

In a separate call with `brief: true` and `per_page: 50`, one list used **2,698 tokens**. The five ten-item pages used 2,926. Paging added 228 tokens and four calls for the same 50 rows. The script checks the combined rows against that single page.

A separate live read of the first 50 open rows, including pull requests, used 8,264 tokens for one default page and 2,480 tokens for the matching brief page. The matching raw GitHub array used 94,013 tokens. Larger pages can still hit the connector's output limits on repositories with longer titles or denser labels. The [GitHub tool benchmark](GITHUB_BENCHMARK.md) records the other read-only tools on the same day.

## When fetching details costs more

The replay also requested every full record in order. The table adds the measured cost of the first *N* details to the list. The default view first reached the raw total at **48** details. Brief reached it at **49**. The four-field view reached it at **49**.

| Full records read | Raw | Four fields | Default | Brief |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 105,659 | 2,456 | 7,453 | 2,926 |
| 5 | 105,659 | 11,767 | 16,764 | 12,237 |
| 46 | 105,659 | 96,077 | 101,074 | 96,547 |
| 47 | 105,659 | 97,724 | 102,721 | 98,194 |
| 48 | 105,659 | 103,559 | 108,556 | 104,029 |
| 49 | 105,659 | 106,541 | 111,538 | 107,011 |
| 50 | 105,659 | 109,105 | 114,102 | 109,575 |

The five selected details were relatively short. Choosing different issues changes the break-even point. If every body matters, a full list avoids the extra round trips.

## MCP framing

The first table counts the text inside MCP responses. For comparison, the local stdio test also measured complete JSON-RPC lines, including escaping and LF endings. It used a Linux debug build of the beta. Requests include the tool names and arguments.

| Session phase | Client → server tokens | Server → client tokens |
| --- | ---: | ---: |
| Setup and discovery, per session | 83 | 1,840 |
| Default, five pages and five details | 375 | 18,081 |
| Brief, five pages and five details | 395 | 12,966 |

The twelve tool definitions alone took 1,641 tokens as a minified JSON array. Discovery already includes them. Do not add the payload table to the wire totals. Clients can reformat messages, cache schemas, omit wire details or send the same content on several turns. We made no model calls and measured no prompts, answers, retries, or provider charges. We did not request conversation comments.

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
