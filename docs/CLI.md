# Toolpack CLI reference

[Install Toolpack](INSTALL.md) · [Connect an MCP client](AGENT_INTEGRATION.md) · [Evaluation](EVALUATION.md)

The examples use a binary on your PATH. In a release directory use `./toolpack` on macOS or Linux and `.\toolpack.exe` on Windows. Run file examples from the root of the extracted archive or repository.

## Set up a project, then check it

Run setup in your project directory. Review each preview before using `--yes`. Reconnect your client and use a Toolpack tool before checking stats. The final two commands preview and apply removal.

```sh
toolpack init
toolpack init --yes
toolpack doctor
toolpack stats
toolpack uninstall
toolpack uninstall --yes
```

`init` prints the client files it would change and writes nothing until `--yes`. The default local server is `toolpack mcp local --root` for this project. `--client` selects `codex`, `claude`, `cursor`, or `gemini`. `--github owner/name` adds a second read-only GitHub server. `--max-tokens` stores an `o200k_base` response budget in that server environment. A response over the budget is rejected instead of truncated. Generated files contain absolute paths for this machine. Review them before committing. Codex loads `.codex/config.toml` only after the project is trusted. Init does not write a GitHub token and does not turn on automatic tool approval.

`doctor` checks the binary, Git, client configuration, and a live local MCP handshake. It exits `0` when nothing failed and `3` when a check failed. Warnings do not fail the command.

`stats` summarizes `.toolpack/usage.jsonl`. The log records tool names, success, and response size. It does not record arguments, paths, file contents, or issue bodies. Counts use `o200k_base` on MCP response text and are not provider billing.

`uninstall` removes the Toolpack client entries and leaves other MCP servers in place. With `--yes`, `--purge-stats` removes only `.toolpack/usage.jsonl` and leaves other files in place.

## Compare a list with a full record

```sh
toolpack demo
toolpack demo --json
```

The demo runs the GitHub service in memory with 12 embedded synthetic records. It requests all states on page 1, then retrieves issue 1. It checks row count, order, omission of bodies and recovery of the full record. It runs offline without writing files.

The baseline is the full minified array of synthetic GitHub records, including repetitive bodies. The comparison counts the list and one scripted issue read, excluding comment calls. A hand-picked field list can be smaller. See the [50-issue triage comparison](TRIAGE.md) before using the demo to choose an approach.

The JSON report includes separate byte and token counts under `payloads`, reductions relative to the minified array, and verification results under `checks`. The demo uses `o200k_base`. To measure actual MCP text blocks through a separate stdio process, run [the transport measurement](EVALUATION.md#2-reproducible-mcp-payload-measurement-completed).

## Choose a workflow

- For a local checkout, start `toolpack mcp local --root DIR` and use the [workspace tools](LOCAL.md). A complete result may come back as ordinary text when that text is smaller. A truncated or incomplete result stays JSON.
- For GitHub triage, [connect a local MCP client](AGENT_INTEGRATION.md). Call `list_issues` or `search_issues` first, then open a selected issue, pull request, diff, check run or commit only when the shorter row is not enough. For title triage, send `{"state":"open","per_page":50,"brief":true}` to `list_issues`. These are MCP arguments, separate from CLI flags. Recent comments default to three, with a maximum of ten. Inspect `incomplete` before reporting coverage.
- For saved JSON from a tool or botMR pipeline, use `measure` → `optimize` → `verify` and run `test` on reviewed examples. Your integration must call the CLI, check its exit status and choose how to handle failures. No background process intercepts botMR calls.
- If the upstream tool already selects exactly the fields your task needs, compare against that result. Count details and comments too. Use a full fetch when missing context would make the answer unreliable.

## The reusable offline core

- Measures JSON with explicitly selected `o200k_base` or `cl100k_base` encodings.
- Projects direct fields from records while preserving array length, order, and untouched data.
- Checks required JSON pointer patterns and exact agreement with the declared view.
- Enforces byte, token, and minimum-reduction budgets.
- Saves the original bytes, view, policy, hashes, and report when you explicitly run `optimize`.
- Runs fixture suites with expected passing and failing cases.

**A projection deliberately removes information.** Its checks establish the declared comparisons and budgets on the supplied data. They do not prove that the view is sufficient for every task. The GitHub adapter gives the agent a separate detail tool so body-dependent questions can retrieve the omitted content. General task quality still needs evaluation.

## Try the example

These commands run entirely on local files. The included issue records are synthetic.

```sh
toolpack measure examples/issues.raw.json --encoding o200k_base --json

toolpack optimize examples/issues.raw.json \
  --policy examples/issues.policy.json \
  --out issues-demo

toolpack verify examples/issues.raw.json issues-demo/optimized.json \
  --policy examples/issues.policy.json --json

toolpack test examples/suite.json --json
```

`optimize` requires a **new output directory** and refuses to overwrite an existing one. Choose a different path for another run.

Compare `issues-demo/original.json` with `issues-demo/optimized.json`. Review `issues-demo/report.md` and use the following file list to locate the policy and machine-readable report.

| File | Purpose |
|---|---|
| `original.json` | Exact original input bytes |
| `optimized.json` | Minified JSON for the declared view |
| `policy.json` | The policy used for this run |
| `report.json` | Machine-readable measurements and check results |
| `report.md` | Human-readable review report |

Contract or budget failures still leave these snapshots available for review. A saved directory is not proof of a passing result. Check the exit code and report.

## Declare a view

This sample policy keeps three fields per item and requires each one to be present.

```json
{
  "version": 1,
  "name": "issue-list",
  "projections": [
    {
      "array_pointer": "/items",
      "keep": ["id", "title", "url"]
    }
  ],
  "preserve": [
    "/items/*/id",
    "/items/*/title",
    "/items/*/url"
  ],
  "budget": {
    "max_tokens": 512,
    "max_bytes": 4096,
    "min_reduction_percent": 20
  }
}
```

These numbers are an illustrative policy, not a recommended universal budget. Set them from your actual fixtures and agent task.

`array_pointer` identifies an array using [JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901). Each member must be an object. `keep` lists direct field names. The retained value is kept as a whole. It is not JSONPath or a dotted-path expression. For example, keeping `owner` retains the whole `owner` object.

Projection paths must be disjoint. Avoid declaring both a parent array and an array inside one of its records. A field listed in `keep` may be absent in a record. Add a matching `preserve` pattern when its presence is required.

The projection does not select the first N records, sort records, or discard rows. Siblings outside the selected arrays remain in the expected view. A candidate must match the complete view that the policy generates from the original, so retaining one ID while changing an undeclared sibling does not pass verification.

`preserve` adds explicit comparisons. The pattern `/items/*/id` checks the ID at each corresponding array position. Use JSON Pointer escaping for literal `/` and `~` in names with `~1` and `~0` respectively. A preservation pattern with zero matches fails the check. An empty array therefore does not silently prove that its records' required fields were exercised.

## Commands

```text
toolpack demo [--json]

toolpack mcp github --repo OWNER/REPO [--fixture FILE]

toolpack measure FILE [--encoding o200k_base|cl100k_base] [--json]

toolpack optimize FILE --policy POLICY --out NEW_DIRECTORY
  [--encoding o200k_base|cl100k_base]

toolpack verify ORIGINAL CANDIDATE --policy POLICY
  [--encoding o200k_base|cl100k_base] [--json]

toolpack test SUITE [--json] [--report NEWFILE]
```

The default encoding is `o200k_base`. `--report` writes a suite report to a new file. Use a fresh path for each run.

### Fixture suites

Place the suite beside these fixtures so that its relative paths resolve correctly.

```json
{
  "version": 1,
  "encoding": "o200k_base",
  "cases": [
    {
      "name": "approved-view",
      "original": "issues.raw.json",
      "candidate": "issues.compact.json",
      "policy": "issues.policy.json",
      "expect": "pass"
    },
    {
      "name": "generate-and-check",
      "original": "issues.raw.json",
      "policy": "issues.policy.json",
      "expect": "pass"
    }
  ]
}
```

Omit `candidate` to generate the policy's view before checking it. Use `"expect": "fail"` for a deliberately broken candidate. That expectation is satisfied only by an actual contract or budget failure. Invalid JSON, missing files, and invalid policies do not count as successful negative tests.

### Exit codes

| Code | Meaning |
|---|---|
| `0` | Operation passed. For a suite, all case expectations were met |
| `2` | Invalid command/input or execution error that prevents the operation from running |
| `3` | Contract/budget failure, or a suite case did not meet its expectation |

A malformed suite itself returns `2`. A suite case with invalid input is recorded as a failed case and makes the overall suite return `3`. It never satisfies `"expect": "fail"`.

## What the token numbers mean

Toolpack counts the selected representation with a named tokenizer. It reports an **encoding-specific proxy for context size**. It does not call a model, use a provider's billing API, or measure the final conversation your agent sends.

`measure` counts the exact supplied UTF-8 text, including whitespace. `optimize` compares the original text with its minified candidate, so its reported reduction can include both formatting changes and removed fields. `verify` measures the candidate exactly as supplied. Extra formatting can therefore affect a budget even when the JSON values agree.

The report also includes `original_minified` and `candidate_minified` measurements. Its `projection_reduction_percent` compares those two minified representations, separating field selection from formatting. This still does not establish that removed fields are irrelevant to an agent task.

The existing `reduction_percent` and `min_reduction_percent` budget compare the exact supplied texts. `max_tokens` and `max_bytes` apply to the exact candidate text. Keep the same encoding and representation when comparing runs.

The supplied encodings come from [tiktoken-rs](https://github.com/zurawiki/tiktoken-rs), based on [tiktoken](https://github.com/openai/tiktoken). Other model families can use different tokenizers. Message framing, tool definitions, and multimodal inputs also affect provider accounting. Do not interpret the counts as billed tokens, dollar savings, or a quality score.

## Scope and limits

Version 0.3.0-beta.1 includes the offline JSON core, one read-only GitHub MCP server and one read-only local workspace server over local stdio. The CLI includes `init`, `doctor`, `stats`, and `uninstall`. It is not a universal MCP proxy, an agent runtime, a hosted HTTPS endpoint, or a transparent intercept of every tool in a chat. The agent must call Toolpack's tools for these views to be used. The offline core and fixture mode need no model or API. Live mode needs network access to GitHub.

File reads are bounded to 16 MiB and require UTF-8. Projection and verification reject duplicate object keys and unsupported parser-reserved keys. `measure` can count supplied UTF-8 text without treating a successful count as JSON validation.

The contract checker is deliberately smaller than a JSON Schema validator. It does not validate arbitrary JSON Schema or MCP `outputSchema`. When adapting an MCP result, a projected view may no longer satisfy the original output schema. The integration must declare an appropriate schema and preserve its protocol requirements. Toolpack does not silently rewrite those contracts.

It also does not summarise prose, judge factual sufficiency, redact secrets, certify privacy compliance, or guarantee lower model bills. Snapshots contain the complete original data. Use synthetic or approved fixtures in public repositories and CI artifacts. See [SECURITY.md](../SECURITY.md).
