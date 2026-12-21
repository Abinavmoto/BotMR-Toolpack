# Changelog

## 0.3.0-beta.1 — 2026-12-21

- Added `toolpack init`, `doctor`, `stats`, and `uninstall` for local Codex, Claude Code, Cursor, and Gemini CLI setup. Init writes client files only after `--yes`, records response sizes without tool arguments or file contents, and can reject an MCP response that exceeds `--max-tokens`.
- Local MCP tools return ordinary text when a result is complete and that text is smaller than the JSON view. Truncated or incomplete results stay JSON so `truncated` and `incomplete` remain visible.
- GitHub list tools keep labeled rows when `brief` is omitted and the page is already small. When that labeled page exceeds 1,500 `o200k_base` tokens and the brief view is smaller, the omitted argument selects the brief view. `brief: false` still keeps labels. Issue bodies stay out of list responses.
- Restricted `uninstall --purge-stats --yes` to the previewed usage log. Other files in `.toolpack/` stay in place.

## 0.2.0-beta.2 — 2026-12-21

- Fixed large Git reads that could stall until the 15-second timeout, review-comment reads that stopped at the first 100 comments, and pull-request diffs that stopped after 300 files without saying so.
- Recounted diff tokens after clipping, allowed Git history for a deleted path, and reported content-search files that were skipped.
- Made fixture `kind` paging follow the same post-page filter as a live GitHub page, and stopped issue search at GitHub's 1,000-result ceiling.
- Compared GitHub comment benchmarks with the newest comments, and recounted the five-question payload total as 327 Toolpack tokens after `search_files` began reporting skipped files.
- Explained the recorded benchmarks in plain language in the README, the browser guide, and [PLAIN.md](docs/PLAIN.md). The guide now shows the GitHub replay, the 20-commit history, and the five-question coding-agent run, including the case where Toolpack used more tokens.
- Added `toolpack mcp local --root` with read-only workspace and Git tools: file listing, bounded reads, search, status, log, diff, commit show, branches, blame, file info and a shallow tree.
- Recorded a [coding-agent benchmark](docs/AGENT_BENCHMARK.md) for five fixture questions. A later payload recount measured 327 Toolpack tokens against 190 for the matching shell commands. The five facts were still present.
- Added repository-bound read tools for issue search, pull requests, changed files, bounded diffs, review comments, check runs and commits. Default `list_issues` and full `get_issue` calls keep their previous response shape.
- Added optional `list_issues` filters and a brief `get_issue` view. Search stays inside the configured repository.
- Recorded a [GitHub tool benchmark](docs/GITHUB_BENCHMARK.md) and a fresh [50-issue replay](docs/TRIAGE.md).
- Compact default `list_issues` rows to label names, assignee logins and pull-request links. Full nested GitHub objects remain available from `get_issue`.
- Replayed 50 live rust-lang/rust issues and recorded the smaller default-list payload.

## 0.2.0-beta.1 — 2026-12-20

- Added `list_issues` with optional `brief: true` to retain number, title, link, state and kind. Existing calls keep the richer row shape.
- Added bounded `get_recent_comments` for issues and PR discussions. The tool reports older comments and clipped bodies separately. Inline reviews remain out of scope.
- Published a [50-issue replay](docs/TRIAGE.md) with four baselines, full-record crossover counts and separate transport measurements. The browser guide lets you vary the number of details.
- Added extracted-archive checks for the MCP measurement script, saved original and verified CLI projection. Clarified where those files live, the distinction between fixture testing and normal pagination, and how to use the offline CLI in a pipeline.

## 0.2.0-alpha.2 — 2026-12-20

- Run `toolpack demo` with just the executable to compare a minified GitHub-style array, a checked issue list and one retrieved detail. Use `--json` for machine-readable measurements.
- Verify record order, body omission and exact detail recovery on the embedded synthetic data. The command uses the same GitHub service as the MCP server and makes no network requests.
- Explore the [interactive usage guide](https://abinavmoto.github.io/BotMR-Toolpack/), follow the new README walkthrough or consult the [CLI reference](docs/CLI.md).
- Exercise the demo from each extracted release archive alongside the existing fixture and MCP checks.

## 0.2.0-alpha.1 — 2026-12-14

### Added

- Local stdio MCP server using the official Rust MCP SDK.
- Repository-bound, read-only GitHub `list_issues` and `get_issue` tools.
- Checked issue-list projection before tool delivery, explicit pagination, PR identification, and on-demand full issue bodies.
- Offline synthetic fixture mode, transport smoke runner, process-level protocol tests, and bounded HTTP/error handling.
- Native release workflow for Linux x86-64 musl, macOS Apple silicon, and Windows x86-64 with extracted-package checks, checksums, and verified draft publication.
- Stable and Rust 1.88 CI, installation/client guides, and bug/use-case forms.

### Scope

- Lists retain every fetched row; size violations return an explicit error.
- Detail records can have changed since a live list. Comments are not fetched.
- No hosted endpoint, universal tool interception, crates.io publication, or measured general billing savings is implied.
- The historical offline core and its policy semantics remain available.

## 0.1.0 — initial public source

### Added

- Offline JSON measurements using explicitly named `o200k_base` and `cl100k_base` encodings.
- Policy-based projections of direct fields in arrays of objects.
- Preservation checks and exact expected-view comparison.
- Byte, token, and minimum-reduction budgets.
- Review snapshots with original input, projected output, policy, hashes, and reports.
- Fixture suites with expected passing and failing cases.
- Source installation instructions, contribution guidance, and security reporting guidance.
- Stable-Rust CI and a tagged, three-platform draft-prerelease workflow.

### Scope

- This is an original Rust implementation released under Apache-2.0.
- Views can be lossy; declared checks do not establish general semantic equivalence or task quality.
- Token counts are encoding-specific measurements, not provider usage or billing estimates.
- No live MCP client/proxy, arbitrary JSON Schema validation, or hosted service is included.
- No GitHub release or crates.io publication is implied by this changelog.
