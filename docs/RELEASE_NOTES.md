# BotMR Toolpack 0.1.0 — release notes

Created 14 December 2026. Status: initial public-source alpha with completed local validation and a successful initial GitHub Actions CI run. A GitHub binary release and crates.io publication are pending.

## What was built

An original Rust CLI and library for AI tool authors. It creates explicit JSON views, preserves all array records in order, verifies required values and complete agreement with the declared view, and enforces encoding-specific token and byte budgets. It saves the original byte-for-byte with the policy, optimized output, hashes and reports. No model, API key or VPS is required for the local tool.

The complete local core is Apache-2.0. Dependencies keep their own licences, included in THIRD_PARTY_LICENSES. There is no hosted service or paid plan in this release.

## Measured synthetic demonstration

The fixture is a title-and-link issue triage response containing twelve fictional records. It contains no customer data. The declared view keeps ID, title, state, URL and labels for every record and retains top-level pagination and error metadata.

| Representation | o200k_base tokens |
| --- | ---: |
| Original supplied JSON | 3960 |
| Original minified JSON | 2925 |
| Generated view, minified | 525 |
| Broken view with a required URL removed, minified | 511 |

Field selection alone reduced the minified representation by **82.05%**. The generated view passed 63 preservation-value checks. The broken view failed, despite being smaller. Four expected-failure scenarios reject an oversized/unprojected original, missing URL, dropped row and altered error flag. Both positive cases pass.

These figures measure specific supplied documents with the named encoding. They do not establish total API spend, end-to-end agent accuracy or latency. Projection is task-specific information removal; only the stated requirements and budget are checked.

## Validation completed

- 40 Rust tests passed, including CLI workflows, original-byte preservation, refusal to overwrite, JSON duplicate-key rejection, arbitrary-precision numbers, escaped pointers, row order, required evidence and budgets.
- Formatting and Clippy with warnings denied passed.
- All six demonstration cases matched their declared pass/fail expectations.
- Rust token counts matched reference Python tiktoken 0.14.0 in ten comparisons across two encodings, including Japanese, Tamil, emoji, literal special-token text and JSON fixtures.
- Built and executed a stripped, static PIE Linux x86-64 binary using Rust 1.100.1 and the musl target. It has no glibc runtime dependency.
- The initial source commit passed [GitHub Actions CI on Linux](https://github.com/Abinavmoto/BotMR-Toolpack/actions/runs/49208361241): formatting, Clippy, Rust tests, and the fixture suite all succeeded.
- Draft prerelease workflows are included for Linux x86-64, macOS Apple silicon and Windows x86-64. The release matrix, Windows, and macOS execution have not yet been performed.

## Use the Linux package

Unpack the Linux archive, change into its directory, and run:

```sh
chmod +x toolpack
./toolpack --version
./toolpack test examples/suite.json
./toolpack optimize examples/issues.raw.json --policy examples/issues.policy.json --out issues-demo
```

Use a new output directory for each optimize run. The source-only archive works with Rust 1.88 or newer:

```sh
cargo install --path . --locked
toolpack test examples/suite.json
```

`verify` returns 0 on pass, 3 on a contract/budget failure, and 2 on invalid direct input or usage. A suite returns 3 if an expectation is unmet; malformed per-case input never satisfies an expected contract failure.

## Current scope

Input is UTF-8 JSON, bounded at 16 MiB per input. This release does not connect to MCP servers, rewrite agent configuration, invoke tools, redact secrets or validate full MCP output schemas. Integration authors must declare a suitable output schema for an optimized view. Wildcard preservation rules that match no source values fail conservatively. Reports contain property paths and metadata; snapshots retain complete source content.

## Why this direction

[MCP discussion 1709](https://github.com/modelcontextprotocol/modelcontextprotocol/discussions/1709) shows developers asking for field projection. [RTK issue 2420](https://github.com/rtk-ai/rtk/issues/2420) reports an older-version case where condensed test output hid a failure. These are motivation, not current competitor reproduction or customer validation. Toolpack tests JSON views and does not claim to fix RTK shell-output behavior.

[MCP Inspector](https://github.com/modelcontextprotocol/inspector), [mcp-size](https://github.com/zororaka00/mcp-size), [mcp-eval-gate](https://github.com/Umer-2612/mcp-eval-gate), jq and tokenizer libraries already solve related problems. The experiment is whether developers value a small packaged workflow combining projection, preserved facts, original snapshots and budget gates.

## Distribution and paid extension

Use the source repository and this reproducible failure demo for distribution. Draft X posts show the exact fixture and checks, with documentation for MCP/tool authors. No posts, direct messages or community outreach have been sent.

Keep local optimization and checks free. A possible paid extension is managed private fixture runs, history and reports across repositories. It remains a demand hypothesis; no customer, revenue or price acceptance is claimed. The complete distribution plan and draft X posts are in docs/PRODUCT_AND_DISTRIBUTION.md.

## Publishing status

This is the initial public-source alpha in [Abinavmoto/BotMR-Toolpack](https://github.com/Abinavmoto/BotMR-Toolpack). Source commit `c2b62d5e136dc0a1cb5d26099397c8f611a998b9` passed the initial remote CI run linked above. Local Linux release artifacts have also been prepared and validated as described above. A GitHub binary release and crates.io package have not yet been published.
