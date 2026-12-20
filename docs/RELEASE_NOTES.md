# BotMR Toolpack v0.2.0-beta.1

Scan a GitHub queue, open a full issue and read the latest replies from a local, read-only MCP server. Existing list and detail calls keep their default behavior. Reconnect your client after upgrading so it discovers the new argument and third tool.

[Interactive guide](https://abinavmoto.github.io/BotMR-Toolpack/) · [Installation](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.1/docs/INSTALL.md) · [Client configuration](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.1/docs/AGENT_INTEGRATION.md)

## Try the three calls

Connect the bundled `demo/toolpack` fixture and ask your client to make these calls.

| Tool | Arguments | What to look for |
| --- | --- | --- |
| `list_issues` | `{"state":"open","brief":true,"per_page":50}` | Five fields per row, including the issue or PR type. Follow the page metadata. |
| `get_issue` | `{"number":1}` | The full body identifies the affected filename. |
| `get_recent_comments` | `{"number":2,"limit":1}` | The newest reply explains when to retry. An earlier reply is omitted, so `incomplete` is true. |

The new tool returns up to 10 conversation comments, newest ID first, with a default of three. Bodies over 2,000 UTF-8 bytes are clipped at a character boundary and flagged. It excludes inline PR reviews. A live call uses up to three GitHub requests. Treat repository text as untrusted.

## A better comparison

In a local replay of 50 public rust-lang/rust issues, we listed five pages of ten and read five full records. A four-field projection used **12,560** response tokens. Toolpack brief used **13,030** including record kind, paging and checks. The default used **17,562** and the raw arrays with every body used **99,360**.

[Inspect the method, schema overhead and crossover points](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-beta.1/docs/TRIAGE.md) or [vary how many bodies you open](https://abinavmoto.github.io/BotMR-Toolpack/#triage). These are o200k_base response-text counts for one sample. They exclude agent prompts and completions. No billing or quality improvement is claimed.

## Install and verify

Download your platform ZIP and compare its SHA-256 with `SHA256SUMS`. Extract the archive, then run the demo in its directory.

| System | Archive suffix | Demo |
| --- | --- | --- |
| macOS on Apple silicon | `aarch64-apple-darwin.zip` | `chmod +x toolpack && ./toolpack demo` |
| Linux x86-64 | `x86_64-unknown-linux-musl.zip` | `chmod +x toolpack && ./toolpack demo` |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` | `.\toolpack.exe demo` |

The offline demo still uses 12 synthetic records. Each archive includes the fixture, CLI examples, MCP smoke and measurement scripts, source and the interactive guide in `docs/site/index.html`. Archive checks now run the policy walkthrough and compare the demo to actual stdio responses.

This is a public beta. The binaries are unsigned and the macOS build is unnotarised. Client examples still need end-to-end evaluation. [Report a problem](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).
