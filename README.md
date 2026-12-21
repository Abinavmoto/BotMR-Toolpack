<h1><img src="docs/site/mark.svg" width="34" height="34" alt="" align="absmiddle"> BotMR Toolpack</h1>

**BotMR Toolpack is a local helper that lets a coding agent read less text when the full answer is large.**

**Which issue mentions Unicode?** In the demo, the title of issue 1 gives it away. **Which filename was affected?** Open that issue to find `café_தமிழ்.txt`. **When should I retry?** The newest comment on issue 2 says to wait for the reset time.

A coding agent reads text before it answers. Toolpack runs on your machine. It can send a short list first and return individual records on request. It can scan GitHub issues without opening every issue body. It can also read one project folder: files, search, Git status, history, blame, and a shallow tree. The MCP tools cannot edit your source files or post to GitHub. The setup command can write project configuration with `--yes` and enable a local usage log. The same Rust library powers a CLI for testing your own JSON responses. Field selection needs no model call.

[**Try the browser demo**](https://abinavmoto.github.io/BotMR-Toolpack/#demo) · [Plain-language guide](docs/PLAIN.md) · [Download](https://github.com/Abinavmoto/BotMR-Toolpack/releases) · [Connect your agent](#connect-your-agent) · [CLI reference](docs/CLI.md) · [50-issue benchmark](docs/TRIAGE.md) · [GitHub tool benchmark](docs/GITHUB_BENCHMARK.md) · [Local workspace tools](docs/LOCAL.md) · [Coding-agent benchmark](docs/AGENT_BENCHMARK.md)

[![Three recorded comparisons. A 50-issue GitHub scan drops from 105,659 tokens to 12,237. A 20-commit history drops from 1,616 to 900. Five short coding questions rise from 190 to 327.](docs/site/benchmark.gif)](https://abinavmoto.github.io/BotMR-Toolpack/#results)

[![On 12 synthetic records, the raw array takes 4,397 tokens, the list takes 1,203 and the list plus issue 1 takes 1,600.](docs/assets/comparison.svg)](https://abinavmoto.github.io/BotMR-Toolpack/#demo)

**What stayed in the list?** All 11 issues and one pull request, in order.
The [recorded run](docs/evidence/mcp-fixture-beta.json) checked 141 values.
Fetching issue 1 added 397 tokens and returned the complete original record.

These are `o200k_base` counts for response text in a [synthetic example](examples/github-demo.json)
with repetitive issue bodies. **The 72.64% figure compares the default list with a minified raw GitHub-style array.** An existing client may already strip issue bodies. A simple field selector can produce an even shorter list. The list includes paging and verification metadata. Asking for many
details can erase the difference. The experiment excludes prompts, tool
definitions, model output and provider billing.

## What the measurements mean

A token is a small piece of text. Toolpack helps when the original answer is large. A 50-issue GitHub replay used 12,237 tokens for the brief list and five full issues, against 105,659 tokens for the raw records. A 20-commit history used 900 tokens, against 1,616 for the ordinary `git log`.

Short answers can go the other way. One coding agent answered five short questions about a tiny practice project. Ordinary commands used 190 tokens. A later recount of the same tasks measured 327 Toolpack tokens after search results began reporting skipped files. The five facts were still present. The [plain-language guide](docs/PLAIN.md) explains the same results without the tool names. Version 0.3.0-beta.1 returns ordinary text when a local result is complete and that text is smaller. Those recorded counts stay as measured.

## How many tokens did a 50-issue replay use?

In a [replay of 50 open issues from rust-lang/rust](docs/TRIAGE.md), the script
read five pages of ten issues and requested the first five full records.
The raw baseline already included all bodies, so it needed no detail calls.

| Response format | List tokens | Detail tokens | Total |
| --- | ---: | ---: | ---: |
| Raw GitHub records, minified | 105,659 | 0 | 105,659 |
| Four fields selected by hand | 2,456 | 9,311 | **11,767** |
| Toolpack with `brief: true` | 2,926 | 9,311 | **12,237** |
| Toolpack labeled list (replay default) | 7,453 | 9,311 | 16,764 |

The four-field list was smallest. Toolpack's brief mode used 470 extra tokens
to keep the record kind, pagination and checks. The labeled list also includes
compact label names, assignee logins and dates. Choose it when those fields
affect your shortlist.
These are `o200k_base` response counts from one sample. The script chose the
five issues in advance and made no comment requests.

## Triage an issue queue

1. **Scan.** For titles, try `"per_page": 50` and `"brief": true` to keep number, title, URL, state and kind plus page and check metadata. For labels or assignees, set `"brief": false`. If you omit `brief`, Toolpack can switch to the shorter view when a labeled page exceeds 1,500 tokens. GitHub includes pull requests, so filter on `kind` before counting issues.
2. **Investigate.** Read the full issue only if the list leaves a question unanswered. Request recent conversation comments when you need the latest update. Neither call retrieves inline PR reviews.
3. **Check coverage.** Follow `next_page` with the same page size and state. Report partial results if a page fails or a limit is reached. Compare total response size across all calls against your current tool.

If every task needs full bodies or entire discussions, the extra calls can cost more. Toolpack works best when a small shortlist answers most of the question.

## Run the offline demo

[Download the v0.3.0-beta.1 prerelease](https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.3.0-beta.1)
for macOS on Apple silicon, Linux x86-64 or Windows x86-64. Each archive includes the offline demo, setup commands and both MCP servers.
[Check the archive against `SHA256SUMS`](docs/INSTALL.md), extract it and
open a terminal in the directory containing `toolpack` (or `toolpack.exe`), `examples/` and `docs/`. The demo needs only the binary.
It works offline without GitHub credentials, Python or a model. You can also open `docs/site/index.html` in your browser to read the guide offline.

**macOS and Linux**

```sh
chmod +x toolpack
./toolpack demo
```

**Windows PowerShell**

```powershell
.\toolpack.exe demo
```

Run `./toolpack demo --json` for machine-readable output. For the examples
below, use `.\toolpack.exe` on Windows or `toolpack` if installed on your PATH.

<details>
<summary>Build from source with Rust 1.88 or newer</summary>

```sh
git clone https://github.com/Abinavmoto/BotMR-Toolpack.git
cd BotMR-Toolpack
cargo install --path . --locked
toolpack demo
```

The executable is `toolpack` and the crate is `botmr-toolpack`.
Use the release archive or the Git checkout for the bundled examples and scripts.

</details>

## Connect your agent

Put `toolpack` on your PATH and run these commands in the project you want your agent to read. This example configures Cursor. For Codex CLI, Claude Code or Gemini CLI, replace `cursor` with `codex`, `claude` or `gemini`.

```sh
toolpack init --client cursor
toolpack init --client cursor --yes
toolpack doctor
```

Check the preview before running the second command. Reconnect the client, ask it to use Toolpack to check Git status, then run `toolpack stats` to see the response tokens by tool. Add `--github owner/name` to both setup commands to include one GitHub repository. [Setup and removal](docs/SETUP.md)

### Try the offline GitHub fixture

For a manual demo, start with the fictional repository. In a client that supports
`mcpServers` and local stdio, add this entry with your **absolute paths**.
The client starts the binary and talks to it over standard input and output.

```json
{
  "mcpServers": {
    "toolpack": {
      "command": "/absolute/path/to/toolpack",
      "args": [
        "mcp", "github", "--repo", "demo/toolpack",
        "--fixture", "/absolute/path/to/examples/github-demo.json"
      ]
    }
  }
}
```

[Codex CLI, Claude Code and Gemini CLI examples](docs/AGENT_INTEGRATION.md) · [Project setup commands](docs/SETUP.md) · [Usage guide](https://abinavmoto.github.io/BotMR-Toolpack/#connect)

Reconnect the server and try these three requests. Check the calls your client makes.

> Use Toolpack to list open and closed records, including pull requests, on page 1 with 100 records per page. Which title mentions Unicode? Use only the list.

> Now read issue 1. Give me the exact filename and resolution code from the body.

> For issue 2, read only the latest conversation comment. When should I retry? Are any earlier comments missing?

| Tool | Arguments | Expected result |
| --- | --- | --- |
| `list_issues` | `{"state":"all","page":1,"per_page":100}` | 12 rows. Issue 1 is **Preserve Unicode filenames**. No bodies. |
| `get_issue` | `{"number":1}` | The body contains `café_தமிழ்.txt` and `FIX-001`. The comment thread stays out. |
| `get_recent_comments` | `{"number":2,"limit":1}` | Retry after the reset time. One older comment is omitted. |

To check the protocol without an agent, run
`python3 scripts/mcp_smoke.py --binary ./toolpack` from the extracted directory.
See the [evaluation report](docs/EVALUATION.md) for the client tests completed so far.

### Read a live repository

Replace the entire `args` array with the following, changing the owner and repository as needed.

```json
["mcp", "github", "--repo", "Abinavmoto/BotMR-Toolpack"]
```

The server reads one repository per process. Your agent must call Toolpack
explicitly. Public reads are subject to GitHub rate limits. For private
repositories, set `GITHUB_TOKEN` in the server environment with read access
limited to that repository. Keep credentials out of prompts and committed files.

### Read one project folder

If you used `toolpack init`, the project server is already configured. For manual setup, use these arguments in a separate server entry.

```json
["mcp", "local", "--root", "/absolute/path/to/your/project"]
```

The twelve workspace tools are listed in [LOCAL.md](docs/LOCAL.md). Paths stay inside that folder. `.env` files and private keys are refused. The server does not run a shell.

- **Paging.** A default page holds up to 20 open records. Try `{"state":"open","page":1,"per_page":50}` on a large queue. Follow `next_page` and check `page_limit_reached` before claiming a complete list. Use `kind` to distinguish pull requests.
- **Comments.** The default is three, newest first. Ask for up to ten. If `incomplete` is true, check `has_more` for older comments and `truncated` for clipped text. Open GitHub for the complete conversation.
- **Large results.** Restart from page 1 with a smaller `per_page` if the list exceeds 12,000 tokens or 256 KiB. The server rejects oversized pages instead of silently dropping rows. Details have a 1 MiB limit.
- **Connection.** This beta uses direct HTTPS to GitHub and ignores HTTP proxy settings. Toolpack provides a local stdio server only.

## Test your own JSON responses

A compact result can still be wrong. The [sample policy](examples/issues.policy.json)
keeps each issue's ID, title, state, URL and labels. It also checks the error
flag, total count and pagination cursor. Try it on a separate offline example.

```sh
./toolpack optimize examples/issues.raw.json --policy examples/issues.policy.json --out issues-demo
./toolpack verify examples/issues.raw.json issues-demo/optimized.json --policy examples/issues.policy.json
```

Compare `issues-demo/original.json` with `issues-demo/optimized.json` and read `issues-demo/report.md`. Use a **new directory**
for each run. The directory contains the full original input even if a budget
or field check fails. Keep sensitive data out of shared reports and fixtures.

**Can it catch a missing link?** This candidate drops a required URL.

```sh
./toolpack verify examples/issues.raw.json examples/issues.broken-url.json --policy examples/issues.policy.json
```

Expect exit code **3**. Run `./toolpack test examples/suite.json` to check
all six cases, including a dropped row and a changed error flag.
A passing policy proves that the declared fields and budgets held.
Test separately that the agent can still complete its task.

For a botMR pipeline, call these commands explicitly on a saved tool response.
Forward the checked view only on success, and retain a way to fetch omitted data.
This repository ships standalone tools. It does not automatically change an existing botMR deployment.

[Write a policy](docs/CLI.md) · [Add a fixture to CI](docs/FIRST_USERS.md) · [Read the security notes](SECURITY.md)

## Contribute

[Report a reproducible issue](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose)
with the Toolpack version, OS, MCP client and a sanitized example.
A response that passed the checks but left your agent unable to answer a
question is especially useful.

[Contributing](CONTRIBUTING.md) · [CI runs](https://github.com/Abinavmoto/BotMR-Toolpack/actions) · [Changelog](CHANGELOG.md) · [Apache-2.0](LICENSE) · [Notices](NOTICE)
