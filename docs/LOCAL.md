# Local workspace tools

`toolpack mcp local --root DIR` starts a second read-only MCP server. It reads one directory. Git commands and file paths cannot leave that root.

In plain language: this is the helper for the project folder already on your computer. The agent can ask what changed, read one file, search for a function, or see who last edited a line. It cannot edit the folder, and it cannot open secret files such as `.env`.

| Tool | What it returns |
| --- | --- |
| `workspace_info` | Root name, whether Git is present, and the current branch. |
| `list_files` | One directory. `.git` and secret-like names are omitted. |
| `read_file` | A UTF-8 file, bounded to 64 KiB. A complete read from line 1 may return the file text when that text is smaller. Otherwise check `truncated` and `incomplete`. |
| `search_files` | Up to 50 name or content hits. `.git`, `target`, `node_modules` and `dist` are skipped. Content search skips files over 256 KiB, binary files and unreadable files, then sets `skipped_files` and `incomplete`. |
| `git_status` | Branch, upstream and compact status rows. |
| `git_log` | Up to 50 commits with SHA, author, date and subject. Pass `path` to limit the history to one file, including a path that is no longer in the working tree. |
| `git_diff` | A bounded diff. Pass `path` or `staged`. A deleted path can still be diffed. The response stays within 12,000 `o200k_base` tokens. |
| `git_show` | One commit subject and a bounded patch. The response stays within 12,000 `o200k_base` tokens. |
| `git_branches` | Local branches, with the current branch marked. |
| `git_blame` | Up to 80 lines of blame for one file. |
| `file_info` | Kind, byte size and line count, without the file body. |
| `list_tree` | A shallow tree, depth 1 to 3. |

Absolute paths, `..`, symlink escapes, `.git` internals, `.env` files and common private key names are refused. Git is started with a fixed argument list. The server does not run a shell.

## Measurement

On 21 December 2026 at 08:16 IST the eight tools were measured against a clean checkout of commit `38de7fa`. Counts are `o200k_base` tokens in the returned text. [Evidence](evidence/local-tools.json).

| Call | Toolpack tokens | Raw output tokens |
| --- | ---: | ---: |
| `git_status` | 32 | 44 for `git status` |
| `git_log` limit 20 | 900 | 1,616 for `git log -n 20` |
| `git_diff` on a clean tree | 26 | 0 for `git diff` |
| `read_file` README.md | 2,767 | 2,559 for the file text |
| `git_show` of `38de7fa` | 9,713 | 16,397 for `git show` |

`git_log` was smaller than the raw log. The clean status and the README read were slightly larger because the tool result adds JSON fields. The empty diff also costs a small wrapper. `git_show` was smaller because the patch exceeded the diff budget: the tool set `truncated` and `incomplete`. Use these tools for a checked, bounded read. A smaller number can mean truncation.

Current source chooses the smaller complete reply. A complete `read_file` from line 1 can return the file text. A truncated or incomplete result stays JSON so `truncated` and `incomplete` stay visible. An empty diff stays JSON, because an empty ordinary reply would not say that the diff was empty. The table above is the earlier recording, before that selection. It is not a new measurement.

```sh
toolpack mcp local --root "$PWD"
python3 scripts/local_smoke.py --binary ./toolpack
python3 scripts/local_benchmark.py --binary ./toolpack --output my-local-benchmark.json
```

The [coding-agent benchmark](AGENT_BENCHMARK.md) compares these tools with raw command output on five fixture questions.
