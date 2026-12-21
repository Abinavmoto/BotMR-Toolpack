# Local workspace tools

`toolpack mcp local --root DIR` starts a second read-only MCP server. It reads one directory. Git commands and file paths cannot leave that root.

| Tool | What it returns |
| --- | --- |
| `workspace_info` | Root name, whether Git is present, and the current branch. |
| `list_files` | One directory. `.git` and secret-like names are omitted. |
| `read_file` | A UTF-8 file, bounded to 64 KiB. Check `truncated` and `incomplete`. |
| `search_files` | Up to 50 name or content hits. `.git`, `target`, `node_modules` and `dist` are skipped. |
| `git_status` | Branch, upstream and compact status rows. |
| `git_log` | Up to 50 commits with SHA, author, date and subject. |
| `git_diff` | A bounded diff. Pass `path` or `staged`. |
| `git_show` | One commit subject and a bounded patch. |

Absolute paths, `..`, symlink escapes, `.git` internals, `.env` files and common private key names are refused. Git is started with a fixed argument list. The server does not run a shell.

## Measurement

On 21 December 2026 the eight tools were measured against this repository's working tree. Counts are `o200k_base` tokens in the returned text. [Evidence](evidence/local-tools.json).

| Call | Toolpack tokens | Raw output tokens |
| --- | ---: | ---: |
| `git_status` | 130 | 167 for `git status` |
| `git_log` limit 20 | 839 | 1,490 for `git log -n 20` |
| `git_diff` | 1,247 | 1,137 for `git diff` |
| `read_file` README.md | 2,744 | 2,536 for the file text |
| `git_show` of `40c7cb6` | 100 | 117 for `git show` |

Compact status and log were smaller. A bounded diff and a whole-file read were larger than the raw text because the tool result adds JSON fields. Use these tools for a checked, bounded read. Do not assume every local response is smaller than the shell command.

```sh
toolpack mcp local --root "$PWD"
python3 scripts/local_smoke.py --binary ./toolpack
python3 scripts/local_benchmark.py --binary ./toolpack --output my-local-benchmark.json
```
