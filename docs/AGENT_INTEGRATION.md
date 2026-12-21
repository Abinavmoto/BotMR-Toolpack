# Connect Toolpack to an agent

Toolpack runs as a small local program that your MCP client starts. The client
asks it for issues. Toolpack fetches and checks the data, then returns a smaller
list. Separate requests retrieve a full record or recent conversation comments. The model does not
perform the projection, and no model subscription is required by Toolpack itself.

This beta exposes **one repository-bound GitHub connector** and **one local workspace connector** over stdio. Start the workspace server with `toolpack mcp local --root DIR`. Its tools are listed in [LOCAL.md](LOCAL.md). A plain explanation of the token results is in [PLAIN.md](PLAIN.md).

From the project directory, preview setup with `toolpack init`. Review the listed files, then use `toolpack init --yes` to write the entries. See [project setup](SETUP.md) for client selection, usage counts and removal. The manual examples below are an alternative.

For a project folder, use a second server entry with the same binary:

```json
{
  "mcpServers": {
    "toolpack-local": {
      "command": "/absolute/path/to/toolpack",
      "args": ["mcp", "local", "--root", "/absolute/path/to/your/project"]
    }
  }
}
```

The local server reads that folder only. It refuses `.env` files and does not run a shell.
It does not intercept unrelated tools in an agent, install itself into every
conversation, or expose a hosted URL. If the agent calls a different GitHub tool,
that response does not pass through Toolpack.

## 1. Install and check the binary

Follow [INSTALL.md](INSTALL.md), then use the binary's absolute path below.
On Windows, the executable is `toolpack.exe`. The example paths are placeholders. Replace them with your actual extracted or installed paths.

```sh
/absolute/path/to/toolpack --version
python3 scripts/mcp_smoke.py --binary /absolute/path/to/toolpack
```

Run the smoke command from the extracted release directory. It starts a real
MCP session using the included fictional records. Python is only needed for
this test, not for the Toolpack server itself.

## 2. Start with synthetic data

Configure the client to launch Toolpack with the fixture path.

```sh
/absolute/path/to/toolpack mcp github --repo demo/toolpack \
  --fixture /absolute/path/to/examples/github-demo.json
```

Running this directly in a terminal waits for MCP messages. Connect it through
an agent client, or use the smoke test above to send those messages.

### Codex CLI

Register the fixture server with Codex CLI. Check `codex mcp add --help` if your version uses different flags.

```sh
codex mcp add toolpack -- /absolute/path/to/toolpack mcp github \
  --repo demo/toolpack --fixture /absolute/path/to/examples/github-demo.json
```

Try the following **pagination test** with an MCP client. A page size of three forces multiple calls on the small fixture. For day-to-day triage, start with 50.

Open Codex and ask the following questions.

> Use Toolpack to list every open issue, excluding pull requests. Fetch three
> records per page and follow the next-page information. Return issue numbers,
> titles, and links. Do not fetch issue bodies for this task.

> Use Toolpack to read issue 1. What exact Unicode filename and test resolution
> code appear in its body?

> Use Toolpack to get the newest conversation comment on issue 2. Request one comment. What did it suggest, and were any older comments omitted?

Expect seven open issues (1, 2, 5, 6, 8, 9 and 12). Exclude pull request 4 by checking `kind`. The first task needs only `list_issues`. The second needs `get_issue` and should return `café_தமிழ்.txt` and `FIX-001`. The third uses `get_recent_comments` and should report that the caller must wait for the reset time, with one earlier comment omitted.

Run the five-task exercise after signing in to Codex CLI.

```sh
python3 scripts/codex_trial.py --binary /absolute/path/to/toolpack \
  --output codex-trial.json
```

This uses the account's model quota. It launches ephemeral read-only sessions,
does not change persistent MCP configuration, and records actual tool calls and
answers. It measures tool use on these examples only. Billing and broader answer quality need separate tests. See [EVALUATION.md](EVALUATION.md) for what was
actually executed in the release environment and any blockers.

### Claude Code

The official [local stdio setup guide](https://code.claude.com/docs/en/mcp)
covers the registration options used below.

```sh
claude mcp add --transport stdio toolpack -- /absolute/path/to/toolpack \
  mcp github --repo demo/toolpack \
  --fixture /absolute/path/to/examples/github-demo.json
```

Check `/mcp` in Claude Code and use the same three prompts. This is a documented
configuration example. A Claude Code end-to-end test has not been completed for
this release. A saved configuration alone does not establish working tool calls.

### Gemini CLI

The official [MCP server guide](https://geminicli.com/docs/tools/mcp-server/)
shows how to add a local command under `mcpServers` in Gemini CLI settings.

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
prompts. The example does not enable automatic trust.

### ChatGPT, Claude chat, or Gemini mobile/web apps

The commands above are for local MCP-capable clients. A cloud chat cannot simply
launch a binary stored on your laptop. This release does not include a public
HTTPS MCP endpoint or hosted authentication, so it is not a paste-in connector
URL for those apps. A hosted adapter would be a separate deployment with its own
access controls and client-specific compatibility checks.

## 3. Point at a real repository

Remove the fixture path and launch the server with one live repository.

```sh
/absolute/path/to/toolpack mcp github --repo Abinavmoto/BotMR-Toolpack
```

Public repositories can be read without a token, subject to GitHub rate limits.
For private repositories or authenticated requests, supply `GITHUB_TOKEN` to the
server process using the client's supported environment/secret configuration.
Use repository-limited read access. Do not put a real token in a prompt, a tool
argument, a public example, or a committed settings file.

The connector uses direct HTTPS to `api.github.com`. This beta deliberately
does not use HTTP proxy environment variables. A network that requires a proxy
may return a safe `network_error`. Treat the result as unavailable.

## 4. Choose the smallest view that answers the question

| Tool | Arguments | What the agent receives |
|---|---|---|
| `list_issues` | `page` and `per_page` from 1 to 100, `state`, optional `brief`, `labels`, `assignee`, `creator`, `since`, `sort`, `direction` and `kind` | One checked page. Defaults to page 1 and 20 open records. Omit `brief` to keep labels when the page is at most 1,500 `o200k_base` tokens. Send `brief: false` to keep labels on a larger page. `kind` filters the fetched page, including in fixture mode, so a filtered page can be shorter than `per_page`. |
| `get_issue` | Positive `number`, optional `brief` | The default is the full GitHub record, including the body. `brief` keeps the body with compact labels, assignees and author. |
| `get_recent_comments` | Positive `number`, optional `limit` from 1 to 10 (default 3) | Recent conversation comments, newest ID first. Inline review comments use `get_review_comments`. |
| `search_issues` | `query`, optional `brief`, `page` and `per_page` | Search inside the configured repository only. GitHub returns at most 1,000 results. Check `search_limit_reached`. Omit `brief` for the same size-based choice as `list_issues`. |
| `list_pull_requests` | Optional `brief`, `page`, `per_page` and `state` | Pull requests only. Bodies are omitted. Omit `brief` to keep the default rows when the page is small. |
| `get_pull_request` | Positive `number`, optional `brief` | The default is the full pull request record. `brief` keeps number, title, URL, state and draft. |
| `list_pull_files` | Positive `number`, optional paging and `include_patch` | Changed files. Patches are omitted unless requested. |
| `get_pull_diff` | Positive `number`, optional `path` | A bounded diff. The tool reads up to GitHub's 3,000-file limit and sets `incomplete` when coverage stops early. Check `truncated` and `incomplete`. |
| `get_review_comments` | Positive `number`, optional `limit` | Recent inline review comments, newest ID first, including comments after the first 100. |
| `get_check_runs` | Positive `number` | Check runs for the pull request head commit. |
| `list_commits` | Optional `brief`, `page` and `per_page` | Recent commits. Omit `brief` to keep author and date when the page is small. |
| `get_commit` | `sha`, optional `include_patch` | One commit. File patches are omitted unless requested. |

For a scan of 50 open issue and PR titles, send these `list_issues` arguments.

```json
{"page":1,"per_page":50,"state":"open","brief":true}
```

Brief rows keep `number`, `title`, `html_url`, `state` and `kind`, with paging and check metadata on the response. Send `brief: false` when IDs, label names, assignee logins, dates or comment counts are needed and the page may be large. If `brief` is omitted and the labeled page exceeds 1,500 tokens, Toolpack returns the brief view only when that view is smaller, and marks it with `view: brief` and `auto_selected: true`. Default list rows keep those triage fields and drop nested GitHub label, assignee and pull-request metadata. Call `get_issue` for the original nested record. Both list modes omit bodies. Toolpack still reads the GitHub page before selecting fields, so a smaller response to the model does not imply fewer bytes from GitHub.

### Cover a complete queue

Follow `next_page` with the same `per_page` and `state`. Stop at a null next page or a page limit. If `page_limit_reached` is true, report incomplete coverage. Live changes can move rows between calls, so deduplicate by repository and number. Details and comments also use fresh reads.

If a page exceeds 12,000 tokens or 256 KiB, start again from page 1 with fewer records per page. Changing page size halfway changes the offsets. A full detail above 1 MiB fails. Treat errors as missing evidence.

### Read the latest discussion

Try `get_recent_comments` with `{"number":2,"limit":1}` in fixture mode. The latest comment contains the retry instruction. The output flags distinguish two ways the result can be partial.

- `has_more` signals that older comments were omitted.
- `truncated` signals at least one clipped body. Each body is bounded to 2,000 UTF-8 bytes.
- `incomplete` combines both signals. Check individual `body_truncated` flags, then open the thread on GitHub if more context is needed.

A live call can require up to three GitHub requests, including the issue count lookup. Account for these requests and all returned text before comparing the workflow with a direct fetch. The [triage study](TRIAGE.md) describes its particular set of calls.

## What to send in a bug report

Use the [issue forms](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).
Include the Toolpack version, OS, client and client version, whether you used
fixture or live mode, the prompt, tool names/arguments, and a sanitized error.
Use fictional data for a reproduction. Do not upload tokens or private issue
bodies. Describe whether the problem occurred during server startup, discovery,
listing, pagination, or detail retrieval.
