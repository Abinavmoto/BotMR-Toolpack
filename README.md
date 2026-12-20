<h1><img src="docs/site/mark.svg" width="34" height="34" alt="" align="absmiddle"> BotMR Toolpack</h1>

**BotMR Toolpack lets coding agents scan GitHub issues without reading every issue body.**

**Which issue mentions Unicode?** In the bundled demo, issue #1 is **Preserve Unicode filenames**. **Which filename broke?** Open that one issue to find `café_தமிழ்.txt`.

Toolpack runs locally as a read-only GitHub MCP server. It checks every row, keeps the list compact and returns full records on demand. The same Rust library powers a CLI for testing your own JSON responses. Field selection needs no model call.

[**Try the browser demo**](https://abinavmoto.github.io/BotMR-Toolpack/#demo) · [Download](https://github.com/Abinavmoto/BotMR-Toolpack/releases) · [Connect your agent](#connect-your-agent) · [CLI reference](docs/CLI.md) · [Evidence](docs/EVALUATION.md)

[![On 12 synthetic records, the raw array takes 4,397 tokens, the list takes 1,541 and the list plus issue 1 takes 1,938.](docs/assets/comparison.svg)](https://abinavmoto.github.io/BotMR-Toolpack/#demo)

**What stayed in the list?** All 11 issues and one pull request, in order.
The [recorded run](docs/evidence/mcp-fixture-measurements.json) checked 141 values.
Fetching issue 1 added 397 tokens and returned the complete original record.

These are `o200k_base` counts for response text in a [synthetic example](examples/github-demo.json)
with repetitive issue bodies. The baseline is a minified GitHub-style
array. The list includes paging and verification metadata. Asking for many
details can erase the difference. The experiment excludes prompts, tool
definitions, model output and provider billing.

## Run the offline demo

[Download the v0.2.0-alpha.2 prerelease](https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.2.0-alpha.2)
for macOS on Apple silicon, Linux x86-64 or Windows x86-64.
[Check the archive against `SHA256SUMS`](docs/INSTALL.md), extract it and
open a terminal in the extracted directory. The demo needs only the binary.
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

Start with the same fictional repository. In a client that supports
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

[Codex CLI, Claude Code and Gemini CLI examples](docs/AGENT_INTEGRATION.md) · [Usage guide](https://abinavmoto.github.io/BotMR-Toolpack/#connect)

Reconnect the server and try these two requests. Check the calls your client makes.

> Use Toolpack to list open and closed records, including pull requests, on page 1 with 100 records per page. Which title mentions Unicode? Use only the list.

> Now read issue 1. Give me the exact filename and resolution code from the body.

| Tool | Arguments | Expected result |
| --- | --- | --- |
| `list_issues` | `{"state":"all","page":1,"per_page":100}` | 12 rows. Issue 1 is **Preserve Unicode filenames**. No bodies. |
| `get_issue` | `{"number":1}` | The body contains `café_தமிழ்.txt` and `FIX-001`. The comment thread stays out. |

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

- **Paging.** A default page holds up to 20 open records. Follow `next_page` and check `page_limit_reached` before claiming a complete list. Use `kind` to distinguish pull requests.
- **Large results.** Reduce `per_page` if the list exceeds 12,000 tokens or 256 KiB. The server rejects oversized pages instead of silently dropping rows. Details have a 1 MiB limit.
- **Connection.** This alpha uses direct HTTPS to GitHub and ignores HTTP proxy settings. Toolpack provides a local stdio server only.

## Test your own JSON responses

A compact result can still be wrong. The [sample policy](examples/issues.policy.json)
keeps each issue's ID, title, state, URL and labels. It also checks the error
flag, total count and pagination cursor. Try it on a separate offline example.

```sh
./toolpack optimize examples/issues.raw.json --policy examples/issues.policy.json --out issues-demo
./toolpack verify examples/issues.raw.json issues-demo/optimized.json --policy examples/issues.policy.json
```

Read `issues-demo/report.md` alongside `optimized.json`. Use a **new directory**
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

[Write a policy](docs/CLI.md) · [Add a fixture to CI](docs/FIRST_USERS.md) · [Read the security notes](SECURITY.md)

## Contribute

[Report a reproducible issue](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose)
with the Toolpack version, OS, MCP client and a sanitized example.
A response that passed the checks but left your agent unable to answer a
question is especially useful.

[Contributing](CONTRIBUTING.md) · [CI runs](https://github.com/Abinavmoto/BotMR-Toolpack/actions) · [Changelog](CHANGELOG.md) · [Apache-2.0](LICENSE) · [Notices](NOTICE)
