# Coding-agent benchmark

In plain language: the agent had five short questions. Ordinary commands answered them in 190 tokens. Toolpack answered them in 327 tokens. The five facts were still present. Toolpack did not save text on this small practice project. The [plain-language guide](PLAIN.md) puts this next to the larger GitHub and Git measurements.

On 21 December 2026 at 08:25 IST, one coding agent answered five questions about a temporary Git fixture. The same agent used raw command output first, then Toolpack local tools. No external model API was available, so this is one agent run, not a multi-model study. A later recount at 09:31 IST measured the same tasks after `search_files` began reporting `skipped_files`. That recount did not call a model. The five facts were still in the payloads. Counts are `o200k_base` tokens in the text returned for those tasks. The fixture directory is named `checkout` and the initial branch is `main`. [Evidence](evidence/agent-benchmark.json).

## Tasks

1. Which paths have uncommitted changes?
2. What integer does `total` currently return?
3. Which commit subject changed the checkout total?
4. Which file defines `fn total`?
5. Who is blamed for the line that returns the current total?

Both conditions answered all five correctly:

- uncommitted paths: `docs/notes.md` and `.env`
- `total` returns `41`
- commit subject: `Change checkout total`
- definition file: `src/checkout.rs`
- blame author: `Bug Author`

`git_status` reports `.env` because Git reports it as untracked. The file tools, including `file_info` and `git_blame`, still refuse to return its contents. The secret value did not appear in any Toolpack response.

## Tokens the agent read

| Step | Raw command | Raw tokens | Toolpack tool | Toolpack tokens |
| --- | --- | ---: | --- | ---: |
| Uncommitted paths | `git status --porcelain=v1` | 10 | `git_status` | 42 |
| Current return value | read `src/checkout.rs` | 13 | `read_file` | 55 |
| Commit subject | `git log` for that file | 121 | `git_log` | 122 |
| Definition file | `grep` | 15 | `search_files` | 42 |
| Blame | `git blame` for line 2 | 31 | `git_blame` | 66 |
| Five-task total | | **190** | | **327** |

The twelve local tool schemas used 799 tokens. A client that loads those schemas once adds that cost to the first Toolpack session. Raw shell commands do not send a schema.

A separate read of the longer notes file used 288 raw tokens and 370 Toolpack tokens. That read was not required for the five answers.

`search_files` in content mode returned the path `src/checkout.rs` and omitted the matching line. That was enough for the file question. An agent that also needed the line would have to call `read_file`.

## What this run shows

On this small fixture, Toolpack used more response tokens than the matching shell commands. The files and command outputs were already short, and the JSON wrapper cost more than it saved. Correctness was the same: five of five in both conditions. The file log was the closest step: 122 Toolpack tokens against 121 raw tokens.

This does not overturn the larger Git measurements. In the clean-tree local measurement, `git_log` for 20 commits used 900 tokens against 1,616 for raw `git log`. Short agent tasks and long command output are different workloads. Pack more tools when the tool gives the agent a fact it would otherwise miss, or when the raw output is large enough for the wrapper to pay for itself.

The table above is the recorded run from before response selection. Current source returns ordinary text when a local result is complete and that text is smaller. The recorded 327-token total is unchanged.

Each local response also repeats the workspace directory name. A longer directory name raises every Toolpack count. This run uses the short name `checkout`.

## Limits

One agent, one synthetic fixture and five questions cannot establish typical savings or typical accuracy. The agent already knew the task list. No billed usage, latency or model comparison was measured. Repeat with:

```sh
python3 scripts/agent_benchmark.py --binary ./toolpack --output my-agent-benchmark.json --payload-dir my-agent-payloads
```
