# BotMR Toolpack v0.2.0-beta.2

Read a shorter, checked response first, then open the body, diff, comment or file when the shorter view is not enough. This prerelease includes 12 GitHub tools and 12 local workspace tools. Reconnect your client after upgrading so it discovers the full tool list.

[Interactive guide](https://abinavmoto.github.io/BotMR-Toolpack/) · [Installation](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.2/docs/INSTALL.md) · [Client configuration](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.2/docs/AGENT_INTEGRATION.md)

## What this release adds

- GitHub reads for issue search, pull requests, changed files, bounded diffs, review comments, check runs and commits.
- A second read-only server, `toolpack mcp local --root DIR`, for one project folder: files, search, Git status, history, blame and a shallow tree.
- Reliability fixes for large Git output, newest review comments, pull-request file coverage, diff token recounts, deleted-path history, and skipped search files.

Default `list_issues` and full `get_issue` calls keep their previous response shape. Check `incomplete`, `truncated` and `skipped_files` before treating a bounded read as complete.

## Try the fixture

Connect the bundled `demo/toolpack` fixture and ask your client to make these calls.

| Tool | Arguments | What to look for |
| --- | --- | --- |
| `list_issues` | `{"state":"open","brief":true,"per_page":50}` | Five fields per row, including the issue or PR type. Follow the page metadata. |
| `get_issue` | `{"number":1}` | The full body identifies the affected filename. |
| `get_recent_comments` | `{"number":2,"limit":1}` | The newest reply says to retry only after the reset time. The earlier reply is omitted, so `incomplete` is true. |
| `get_pull_diff` | `{"number":4,"path":"src/details.rs"}` | A bounded patch for one changed file. |

Start `toolpack mcp local --root DIR` on a folder whose `src/lib.rs` contains `LOCAL_SENTINEL`, then call `search_files` with `{"query":"LOCAL_SENTINEL","mode":"content"}`. `scripts/local_smoke.py` creates that folder. Skipped files set `incomplete`.

## Recorded response sizes

In a local replay of 50 public rust-lang/rust issues, listing five pages of ten and reading five full records used **12,237** `o200k_base` response tokens in brief mode. The raw arrays used **105,659**. A four-field selection used **11,767**. These counts are response text for one sample. They exclude prompts, tool definitions, model output and billing.

A five-question coding-agent fixture used 327 Toolpack tokens against 190 for the matching shell commands. Short answers can cost more. The [plain-language guide](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.2/docs/PLAIN.md) records both kinds of result.

## Install and verify

Download your platform ZIP and compare its SHA-256 with `SHA256SUMS`. Extract the archive, then run the demo in its directory.

| System | Archive suffix | Demo |
| --- | --- | --- |
| macOS on Apple silicon | `aarch64-apple-darwin.zip` | `chmod +x toolpack && ./toolpack demo` |
| Linux x86-64 | `x86_64-unknown-linux-musl.zip` | `chmod +x toolpack && ./toolpack demo` |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` | `.\toolpack.exe demo` |

The offline demo still uses 12 synthetic records. Each archive includes the fixture, CLI examples, MCP smoke and measurement scripts, source and the interactive guide in `docs/site/index.html`.

This is a public beta. The binaries are unsigned and the macOS build is unnotarised. Client examples still need end-to-end evaluation. [Report a problem](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).
