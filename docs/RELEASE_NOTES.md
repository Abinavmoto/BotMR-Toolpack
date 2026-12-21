# BotMR Toolpack v0.3.0-beta.1

Set up Toolpack in a project, ask your coding agent to use it, then run `toolpack stats` to see which tools returned the most tokens. This beta adds project configuration for Codex CLI, Claude Code, Cursor and Gemini CLI.

## Try it

Download the ZIP for your system, compare its SHA-256 with `SHA256SUMS`, then extract it. Run `./toolpack demo` on macOS or Linux, or `.\toolpack.exe demo` on Windows. The demo runs offline with 12 synthetic records.

| System | ZIP suffix |
| --- | --- |
| macOS on Apple silicon | `aarch64-apple-darwin.zip` |
| Linux x86-64 | `x86_64-unknown-linux-musl.zip` |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` |

For a real project, put the executable on your PATH and run the following from the project directory. This example uses Cursor. Substitute `codex`, `claude` or `gemini` for your client.

```sh
toolpack init --client cursor
# Review the preview before applying it.
toolpack init --client cursor --yes
toolpack doctor
```

Reconnect your client and ask it to use Toolpack to show Git status. Run `toolpack stats` to see response counts by tool. Add `--github owner/name` to both `init` commands for read access to one GitHub repository.

## What changed

- `init` previews setup. With `--yes`, it writes the selected project configuration and enables a local usage log. `doctor` checks the configuration and performs a local MCP handshake.
- `stats` counts MCP response text with `o200k_base`. The log excludes tool arguments, file paths, file contents and issue bodies. These counts exclude prompts, tool definitions, model output and provider charges.
- `init --max-tokens N` sets a per-response budget. An oversized result returns an error so the agent can request a narrower view.
- `uninstall` previews removal of Toolpack entries. Use `--yes` to apply it. Add `--purge-stats` to delete the usage log while preserving other files in `.toolpack/`.

## Upgrading from v0.2

**Check any client that parses every local reply as JSON.** Complete local results can now arrive as plain text when it uses fewer tokens. Truncated and incomplete results stay in JSON so the client can see the flags.

For GitHub lists, pass `"brief": false` when you need labels or assignees. If you omit `brief`, Toolpack can switch to the brief view when the labeled page exceeds 1,500 tokens and the brief view is smaller. Look for `"auto_selected": true`.

The binaries are unsigned and the macOS build is unnotarized. Client setup still needs end-to-end testing in each editor. The [50-issue replay](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.3.0-beta.1/docs/TRIAGE.md) uses an earlier beta and measures response text only.

[Install](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.3.0-beta.1/docs/INSTALL.md) · [Project setup](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.3.0-beta.1/docs/SETUP.md) · [Compare changes](https://github.com/Abinavmoto/BotMR-Toolpack/compare/v0.2.0-beta.2...v0.3.0-beta.1) · [Report a problem](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose)
