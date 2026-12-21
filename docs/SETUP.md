# Set up Toolpack for a coding agent

[Install the v0.3.0-beta.1 binary](INSTALL.md), put it on your PATH and open your project directory. Preview setup, review the files and apply the changes with `--yes`. Reconnect your client and ask it to use Toolpack to show Git status before checking stats.

```sh
toolpack init
toolpack init --yes
toolpack doctor
toolpack stats
```

## What init writes

`toolpack init` looks at the current project and prints the files it would change. Nothing is written until `--yes`.

| Client | Project file |
| --- | --- |
| Codex CLI | `.codex/config.toml` |
| Claude Code | `.mcp.json` |
| Cursor | `.cursor/mcp.json` |
| Gemini CLI | `.gemini/settings.json` |

If no `--client` is given, init configures clients it can detect from `PATH` or a home configuration directory. If none are detected, it prepares all four files.

Each file gets a `toolpack` server that runs:

```text
toolpack mcp local --root /absolute/path/to/this/project
```

`--github owner/name` adds `toolpack-github` for that one repository. The token is not stored. Put `GITHUB_TOKEN` in the client environment when the repository is private.

The server environment includes `TOOLPACK_USAGE`, pointing at `.toolpack/usage.jsonl`. `--max-tokens` also sets `TOOLPACK_MAX_TOKENS`. A successful tool response above that `o200k_base` count is replaced with an error. Toolpack does not silently cut the response.

Existing MCP servers stay in place. If a `toolpack` entry already exists and differs, init stops unless `--force` is set. Generated paths are absolute for the machine that ran init. Review them before committing. Codex reads a project config only after you trust the project. Gemini tool approval stays at the client default.

In a Git checkout, `init --yes` adds `.toolpack/` to `.gitignore` so the usage log stays local.

## Doctor and stats

`toolpack doctor` checks the binary, the project directory, Git, each client file, and a short local MCP handshake. A failed check exits `3`. A warning, such as a missing usage log before the first coding session, does not fail the command.

`toolpack stats` reads the local usage log. Each line stores the server, tool name, success flag, response bytes, `o200k_base` response tokens, and duration. It does not store arguments, file paths, file contents, issue bodies, or credentials. These counts are not provider billing and do not include prompts or tool definitions.

`toolpack uninstall` previews removal of the Toolpack entries. `--yes` applies it. With `--yes`, `--purge-stats` removes only `.toolpack/usage.jsonl` and leaves other files in place.
