# BotMR Toolpack

**Smaller tool responses. Explicit checks for what stays.**

Toolpack is a Rust CLI, library, and local MCP server that prepares smaller, checked JSON responses **before an AI agent receives them**. Its first live connector reads GitHub issues: the agent gets a compact issue list, then asks for an individual issue body only when the task needs it.

The CLI is `toolpack`; the crate is `botmr-toolpack`. **0.2.0-alpha.1 is an early public alpha.** The complete local core and GitHub connector are free under [Apache-2.0](LICENSE), with no Toolpack account or usage quota. No model call is needed to select and check fields.

## Start here

1. [Download an alpha release](https://github.com/Abinavmoto/BotMR-Toolpack/releases) for Linux x86-64, macOS Apple silicon, or Windows x86-64. See [installation and checksum instructions](docs/INSTALL.md).
2. Run `toolpack --version` and the included offline demo.
3. Connect the binary to a local MCP-capable agent using [the agent guide](docs/AGENT_INTEGRATION.md).
4. [Report a reproducible problem or use case](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).

Source installation requires Rust 1.88 or newer:

```sh
git clone https://github.com/Abinavmoto/BotMR-Toolpack.git
cd BotMR-Toolpack
cargo install --path . --locked
toolpack --help
```

A crates.io package is not published. Use the binary release or source command above.

## What the GitHub connector changes

When an agent calls `list_issues`, Toolpack fetches one page from GitHub, validates the records, selects the declared list fields, checks their values and order, and returns that view. Issue bodies never enter that list result. If the agent needs a body, it calls `get_issue` with the issue number.

```sh
# Live public repository; run through your MCP client.
toolpack mcp github --repo Abinavmoto/BotMR-Toolpack

# Synthetic offline demonstration; no GitHub credential or network needed.
toolpack mcp github --repo demo/toolpack --fixture examples/github-demo.json
```

These are **MCP server commands**, so they wait for a client on standard input. They are not interactive chat commands. For a quick automated first run after extracting an archive:

```sh
python scripts/mcp_smoke.py --binary ./toolpack
```

Use `./toolpack.exe` on Windows. The smoke runner uses Python 3's standard library; the server itself does not require Python.

| Tool | Result |
|---|---|
| `list_issues` | One page with issue number, ID, title, state, URL, labels, assignees, comment count, dates, kind, and explicit paging metadata |
| `get_issue` | The full issue record and body by number; comments are not fetched |

The server is bound to one repository at startup. It makes read-only GitHub API requests, has no write tools, and accepts no repository override, arbitrary URL, or token in tool arguments. Private repositories need a narrowly scoped `GITHUB_TOKEN` in the **server process environment**. It uses direct HTTPS and does not inherit HTTP proxy settings in this alpha.

Lists preserve every record in the fetched page, including pull requests marked with `kind: "pull_request"`. The output is rejected if it exceeds 12,000 `o200k_base` tokens or 256 KiB; it is never silently shortened by dropping records. Reduce `per_page` if that happens. Full issue responses have a 1 MiB output limit. These bounds apply to JSON tool text, not the complete MCP envelope or a provider's bill.

The connector has a deterministic [MCP smoke test](scripts/mcp_smoke.py) and process-level tests. Actual agent findings and remaining limits are recorded in [the evaluation report](docs/EVALUATION.md). Passing a protocol test alone does not prove compatibility with every agent.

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

Open `issues-demo/report.md` to review the result. The output directory contains:

| File | Purpose |
|---|---|
| `original.json` | Exact original input bytes |
| `optimized.json` | Minified JSON for the declared view |
| `policy.json` | The policy used for this run |
| `report.json` | Machine-readable measurements and check results |
| `report.md` | Human-readable review report |

Contract or budget failures still leave these snapshots available for review. A saved directory is not proof of a passing result: check the exit code and report.

## Declare a view

A policy has a version, a name, optional projections, preservation patterns, and budgets. For example:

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

`array_pointer` identifies an array using [JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901). Each member must be an object. `keep` lists direct field names; the retained value is kept as a whole. It is not JSONPath or a dotted-path expression. For example, keeping `owner` retains the whole `owner` object.

Projection paths must not overlap: do not declare both a parent array and an array inside one of its records. A field listed in `keep` may be absent in a record. Add a matching `preserve` pattern when its presence is required.

The projection does not select the first N records, sort records, or discard rows. Siblings outside the selected arrays remain in the expected view. A candidate must match the complete view that the policy generates from the original, so retaining one ID while changing an undeclared sibling does not pass verification.

`preserve` adds explicit comparisons. The pattern `/items/*/id` checks the ID at each corresponding array position. Use JSON Pointer escaping for literal `/` and `~` in names: `~1` and `~0`. A preservation pattern with zero matches fails the check. An empty array therefore does not silently prove that its records' required fields were exercised.

## Commands

```text
toolpack mcp github --repo OWNER/REPO [--fixture FILE]

toolpack measure FILE [--encoding o200k_base|cl100k_base] [--json]

toolpack optimize FILE --policy POLICY --out NEW_DIRECTORY
  [--encoding o200k_base|cl100k_base]

toolpack verify ORIGINAL CANDIDATE --policy POLICY
  [--encoding o200k_base|cl100k_base] [--json]

toolpack test SUITE [--json] [--report NEWFILE]
```

The default encoding is `o200k_base`. `--report` writes a suite report to a new file; use a fresh path for each run.

### Fixture suites

Paths in a suite are relative to the suite file:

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
| `0` | Operation passed; for a suite, all case expectations were met |
| `2` | Invalid command/input or execution error that prevents the operation from running |
| `3` | Contract/budget failure, or a suite case did not meet its expectation |

A malformed suite itself returns `2`. A suite case with invalid input is recorded as a failed case and makes the overall suite return `3`; it never satisfies `"expect": "fail"`.

## What the token numbers mean

Toolpack counts the selected representation with a named tokenizer. It reports an **encoding-specific proxy for context size**. It does not call a model, use a provider's billing API, or measure the final conversation your agent sends.

`measure` counts the exact supplied UTF-8 text, including whitespace. `optimize` compares the original text with its minified candidate, so its reported reduction can include both formatting changes and removed fields. `verify` measures the candidate exactly as supplied; extra formatting can therefore affect a budget even when the JSON values agree.

The report also includes `original_minified` and `candidate_minified` measurements. Its `projection_reduction_percent` compares those two minified representations, separating field selection from formatting. This still does not establish that removed fields are irrelevant to an agent task.

The existing `reduction_percent` and `min_reduction_percent` budget compare the exact supplied texts. `max_tokens` and `max_bytes` apply to the exact candidate text. Keep the same encoding and representation when comparing runs.

The supplied encodings come from [tiktoken-rs](https://github.com/zurawiki/tiktoken-rs), based on [tiktoken](https://github.com/openai/tiktoken). Other model families can use different tokenizers; message framing, tool definitions, and multimodal inputs also affect provider accounting. Do not interpret the counts as billed tokens, dollar savings, or a quality score.

## Scope and limits

Version 0.2.0-alpha.1 includes the offline JSON core and one read-only GitHub MCP server over local stdio. It is not a universal MCP proxy, an agent runtime, a hosted HTTPS endpoint, or a transparent intercept of every tool in a chat. The agent must call Toolpack's tools for these views to be used. The offline core and fixture mode need no model or API. Live mode needs network access to GitHub.

File reads are bounded to 16 MiB and require UTF-8. Projection and verification reject duplicate object keys and unsupported parser-reserved keys. `measure` can count supplied UTF-8 text without treating a successful count as JSON validation.

The contract checker is deliberately smaller than a JSON Schema validator. It does not validate arbitrary JSON Schema or MCP `outputSchema`. When adapting an MCP result, a projected view may no longer satisfy the original output schema; the integration must declare an appropriate schema and preserve its protocol requirements. Toolpack does not silently rewrite those contracts.

It also does not summarise prose, judge factual sufficiency, redact secrets, certify privacy compliance, or guarantee lower model bills. Snapshots contain the complete original data. Use synthetic or approved fixtures in public repositories and CI artifacts. See [SECURITY.md](SECURITY.md).

## Develop and contribute

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo run --locked -- test examples/suite.json --json
python scripts/mcp_smoke.py --binary target/debug/toolpack
python scripts/release_test.py
```

Useful contributions include a minimal failing fixture, a clearer diagnostic, or a new real-world response shape with sensitive data removed. See [CONTRIBUTING.md](CONTRIBUTING.md).

CI checks stable Rust and Rust 1.88, formatting, linting, unit/integration tests, fixture examples, MCP transport, source-package contents, and release guards. An explicit main-branch release manifest requests a three-platform prerelease. Each archive is extracted and tested on its target runner; assets are downloaded and checksum-verified before a draft becomes public. The triggering commit must remain at `main` through publication; if main advances, the script stops before creating a tag and requires a fresh request/build. See the [workflow runs](https://github.com/Abinavmoto/BotMR-Toolpack/actions) for completed results. Checksums are not code signing or notarisation.

## Project direction

The local core remains fully usable and open. A possible later service would manage private fixture sets, scheduled regression runs, and reports across repositories. It is a hypothesis, not an available paid plan. The product and distribution notes are in [docs/PRODUCT_AND_DISTRIBUTION.md](docs/PRODUCT_AND_DISTRIBUTION.md). The [launch draft and first-tester questions](docs/LAUNCH.md) are ready for the maintainer's build-in-public posts.

## License and acknowledgements

Original Toolpack code is Apache-2.0; see [LICENSE](LICENSE) and [NOTICE](NOTICE). Dependencies retain their own licences and notices. This project uses established JSON and tokenizer tools and is independent of the MCP project, OpenAI, and the tokenizer maintainers.
