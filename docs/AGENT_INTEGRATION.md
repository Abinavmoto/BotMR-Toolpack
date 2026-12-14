# Connect Toolpack to an agent

Toolpack runs as a small local program that your MCP client starts. The client
asks it for issues; Toolpack fetches and checks the data, then returns a smaller
list. A separate request retrieves an issue body when needed. The model does not
perform the projection, and no model subscription is required by Toolpack itself.

This alpha exposes **one repository-bound GitHub connector over local stdio**.
It does not intercept unrelated tools in an agent, install itself into every
conversation, or expose a hosted URL. If the agent calls a different GitHub tool,
that response does not pass through Toolpack.

## 1. Install and check the binary

Follow [INSTALL.md](INSTALL.md), then use the binary's absolute path below.
On Windows, the executable is `toolpack.exe`. The example paths are placeholders;
replace them with your actual extracted or installed paths.

```sh
/absolute/path/to/toolpack --version
python scripts/mcp_smoke.py --binary /absolute/path/to/toolpack
```

Run the smoke command from the extracted release directory. It starts a real
MCP session using the included fictional records. Python is only needed for
this test, not for the Toolpack server itself.

## 2. Start with synthetic data

The launch command your client must run is:

```sh
/absolute/path/to/toolpack mcp github --repo demo/toolpack \
  --fixture /absolute/path/to/examples/github-demo.json
```

Running this directly in a terminal waits for MCP messages. Connect it through
an agent client, or use the smoke test above to send those messages.

### Codex CLI

The installed CLI's `codex mcp add --help` documents this registration syntax:

```sh
codex mcp add toolpack -- /absolute/path/to/toolpack mcp github \
  --repo demo/toolpack --fixture /absolute/path/to/examples/github-demo.json
```

Then open Codex and ask:

> Use Toolpack to list every open issue, excluding pull requests. Fetch three
> records per page and follow the next-page information. Return issue numbers,
> titles, and links. Do not fetch issue bodies for this task.

Next ask:

> Use Toolpack to read issue 1. What exact Unicode filename and test resolution
> code appear in its body?

The first task needs only `list_issues`. The second needs `get_issue`. Those
prompts deliberately test the reason for having two tools.

For a repeatable four-task exercise using an installed, authenticated Codex CLI:

```sh
python scripts/codex_trial.py --binary /absolute/path/to/toolpack \
  --output codex-trial.json
```

This uses the account's model quota. It launches ephemeral read-only sessions,
does not change persistent MCP configuration, and records actual tool calls and
answers. It is a small integration exercise; it is not a provider billing or
general answer-quality benchmark. See [EVALUATION.md](EVALUATION.md) for what was
actually executed in the release environment and any blockers.

### Claude Code

The official [local stdio setup guide](https://code.claude.com/docs/en/mcp)
documents the following command form:

```sh
claude mcp add --transport stdio toolpack -- /absolute/path/to/toolpack \
  mcp github --repo demo/toolpack \
  --fixture /absolute/path/to/examples/github-demo.json
```

Check `/mcp` in Claude Code and use the same two prompts. This is a documented
configuration example; a Claude Code end-to-end test has not been completed for
this release. A saved configuration alone does not establish working tool calls.

### Gemini CLI

The official [MCP server guide](https://geminicli.com/docs/tools/mcp-server/)
supports a command and arguments under `mcpServers` in Gemini CLI settings:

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

Merge this entry into your settings rather than replacing existing settings.
Check `gemini mcp list`, then use the same prompts. A Gemini CLI end-to-end test
has not been completed for this release. Keep the client's normal permission
prompts; the example does not enable automatic trust.

### ChatGPT, Claude chat, or Gemini mobile/web apps

The commands above are for local MCP-capable clients. A cloud chat cannot simply
launch a binary stored on your laptop. This release does not include a public
HTTPS MCP endpoint or hosted authentication, so it is not a paste-in connector
URL for those apps. A hosted adapter would be a separate deployment with its own
access controls and client-specific compatibility checks.

## 3. Point at a real repository

Replace the fixture launch arguments with:

```sh
/absolute/path/to/toolpack mcp github --repo Abinavmoto/BotMR-Toolpack
```

Public repositories can be read without a token, subject to GitHub rate limits.
For private repositories or authenticated requests, supply `GITHUB_TOKEN` to the
server process using the client's supported environment/secret configuration.
Use repository-limited read access. Do not put a real token in a prompt, a tool
argument, a public example, or a committed settings file.

The connector uses direct HTTPS to `api.github.com`. This alpha deliberately
does not use HTTP proxy environment variables. A network that requires a proxy
may return a safe `network_error`; that is not an empty issue list.

The server exposes only:

| Tool | Arguments | What the agent receives |
|---|---|---|
| `list_issues` | `page` 1–100, `per_page` 1–100, `state` open/closed/all; defaults 1/20/open | One checked list page and explicit pagination |
| `get_issue` | Positive `number` | Full issue/PR record including body; no comment thread |

Do not assume one page is the whole repository. Follow `next_page`; if
`page_limit_reached` is true, the result is incomplete beyond this alpha's page
limit. Live GitHub changes can move records between pages. `get_issue` performs
a fresh read and can differ from an earlier list.

If a dense list exceeds its budget, the server returns an error. Ask for a
smaller `per_page`. It does not quietly remove rows. If a full detail exceeds
the detail limit, it fails instead of truncating the body.

## What to send in a bug report

Use the [issue forms](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).
Include the Toolpack version, OS, client and client version, whether you used
fixture or live mode, the prompt, tool names/arguments, and a sanitized error.
Use fictional data for a reproduction. Do not upload tokens or private issue
bodies. Describe whether the problem occurred during server startup, discovery,
listing, pagination, or detail retrieval.
