# BotMR Toolpack 0.2.0-alpha.1

Prepared 14 December 2026. This alpha adds a working local MCP transport and one read-only GitHub connector to the existing JSON projection/checking core. Download published artifacts from [GitHub Releases](https://github.com/Abinavmoto/BotMR-Toolpack/releases); inspect [Actions](https://github.com/Abinavmoto/BotMR-Toolpack/actions) for the actual release run and platform results.

## New behavior

- `toolpack mcp github --repo OWNER/REPO` serves one bound repository through stdio MCP.
- `list_issues` returns checked fields and pagination before the result reaches the agent. All fetched rows and their order remain, including PRs identified by kind.
- `get_issue` retrieves the full record and body when needed. It does not retrieve comments.
- `--fixture examples/github-demo.json` runs the same MCP tools with synthetic local data and no network.
- Request and response limits fail explicitly without quietly dropping rows or truncating bodies.
- GitHub credentials are read only from the server environment. There are no write tools, arbitrary URL inputs, automatic retries, or automatic disk snapshots in MCP mode.

The original `measure`, `optimize`, `verify`, and `test` commands remain available. `optimize` deliberately writes the original input and review artifacts to a new directory.

## Installation and first use

See [INSTALL.md](INSTALL.md) for the Linux x86-64 musl, macOS Apple silicon, and Windows x86-64 archives, checksums, and source installation. The native executable needs neither Rust nor Python to serve MCP. Python 3 is used by the optional smoke runner; release-maintenance scripts require Python 3.11 or newer.

See [AGENT_INTEGRATION.md](AGENT_INTEGRATION.md) for local Codex, Claude Code, and Gemini CLI configuration. Client examples are distinguished from completed live agent tests in [EVALUATION.md](EVALUATION.md).

## Release gates

An explicit release manifest opts into publication from its immutable main-branch commit. The workflow checks stable Rust and minimum Rust 1.88, builds and tests all three targets, packages the tracked source and executable, extracts each archive and runs its examples and MCP smoke test, creates a draft, and verifies uploaded downloads before publishing the prerelease. Existing tags/releases are refused rather than silently replaced.

Every archive includes `BUILD_INFO.json` with the source commit, compiler, target, and executable hash. `SHA256SUMS` checks transfer integrity. The release does not include code signing or macOS notarisation.

## Evidence and limits

The deterministic transport tests establish protocol behavior, selected-value preservation, row retention, field omission, and detail recovery for their fixtures. [The evaluation report](EVALUATION.md) records actual execution and measurements. A short result is not automatically a sufficient result: body-dependent tasks need the detail tool, and comment-dependent tasks are outside this connector's current coverage.

Counts use a named tokenizer and measure supplied JSON text. They are not measured reductions in total provider billing. End-to-end agent evaluation, including retries, tool schemas, all turns, task correctness, and billed usage, remains separate work. No universal agent compatibility or production support commitment is claimed.

There is no hosted endpoint, remote chat connector URL, paid plan, or crates.io package in this alpha. The complete local core and GitHub connector remain Apache-2.0. Dependencies retain their own notices in `THIRD_PARTY_LICENSES`.

## First users

Follow [FIRST_USERS.md](FIRST_USERS.md) for the test-user path and [PRODUCT_AND_DISTRIBUTION.md](PRODUCT_AND_DISTRIBUTION.md) for the commercial hypothesis. Bug and use-case forms are available in the repository. No external users, customers, sales, or outreach are implied by this release.

Historical 0.1.0 implementation and measurements remain available in [the earlier source](https://github.com/Abinavmoto/BotMR-Toolpack/tree/e59a2f9211fe56c2da5341bf17a29b5fce6c9721).
