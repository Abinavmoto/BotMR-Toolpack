# Evaluation evidence and limits

## Beta evidence

The [public issue replay](TRIAGE.md) compares two checked lists, a four-field projection and raw arrays for the same 50 issues. Start there for a triage workload. The [beta synthetic measurement](evidence/mcp-fixture-beta.json) reproduces the original 12-record payloads with the updated fixture. Its additional comment data stays out of both the list and the full issue record.

The [GitHub tool benchmark](GITHUB_BENCHMARK.md) measures all twelve read-only tools on the fixture and one live rust-lang/rust sample. The release workflow checks the MCP fixture tools, exercises the CLI walkthrough from each extracted ZIP and compares demo hashes with the actual MCP responses. The live smoke check also reads the newest three conversation comments on rust-lang/rust issue 1. [Check the workflow results](https://github.com/Abinavmoto/BotMR-Toolpack/actions) for each release.

## Historical alpha results

The original measurements and test counts below describe **0.2.0-alpha.1**, recorded on 14 December 2026. Starting in **0.2.0-alpha.2**, run `toolpack demo` to reproduce the payload comparison directly inside the executable. The script in section 2 exercises the MCP transport separately.

This report separates deterministic data/protocol checks, actual GitHub API access, and model behavior. They answer different questions; a passing fixture is not a passing agent task.

## 1. Local deterministic checks: completed

- **60 Rust tests passed**, with zero failures. The separate network-dependent smoke is ignored in the default suite.
- Formatting and Clippy with warnings denied passed.
- All six original offline fixture-suite cases met their declared outcomes, including intentionally broken views.
- The actual executable passed three stdio process-level tests covering lifecycle, tool discovery, projection, on-demand details, invalid arguments, malformed/oversized message recovery, and EOF shutdown.
- The standalone Python MCP smoke passed its nine checks over all twelve synthetic records.
- Nine offline release-guard tests passed, including refusal of existing tags, an advanced main branch, incorrect commit metadata, unsafe archive paths, corrupted uploaded downloads, and secret-bearing API diagnostics. These tests use fake release assets, not live uploads.
- Dependency integrity verification covers 370 real notice files for all 198 third-party locked packages.

The example list removes bodies before sending its tool result. A body-only sentinel is absent from the list and present in the explicit detail response. List rows are not dropped or reordered. Tool errors remain errors; missing records do not become fabricated records.

## 2. Reproducible MCP payload measurement: completed

Source: [machine-readable evidence](evidence/mcp-fixture-measurements.json).

| Payload | UTF-8 bytes | `o200k_base` tokens |
|---|---:|---:|
| Minified raw GitHub-style array, 12 synthetic records | 18,770 | 4,397 |
| Actual MCP list JSON text, including paging/check metadata | 3,838 | 1,203 |
| Actual full record #1 detail JSON text | 1,713 | 397 |
| List plus one detail, measured separately and summed | 5,551 | 1,600 |

For this fixture, the list text is **72.64% smaller** than the minified raw array. List plus one scripted detail response is **63.61% smaller**. The list preserves all 12 rows, one PR, and 141 checked values. The returned detail exactly matches its original record.

Reproduce from a source checkout or extracted archive:

```sh
python3 scripts/measure_mcp_fixture.py --binary /absolute/path/to/toolpack \
  --output new-measurements.json
```

Use a new output filename. The script measures actual returned text with Toolpack's named tokenizer and records the fixture and executable hashes. A different platform build has a different executable hash even when the fixture measurements agree.

### What these numbers do not establish

The fixture includes deliberately repeated demonstration prose. It is not a random sample of real repositories. The baseline is the raw API-style array; the compact result includes Toolpack metadata. Neither side includes a model prompt, tool schema, tool-call arguments, JSON-RPC escaping, model reasoning/output, retries, or provider framing/accounting. Detail #1 was selected by the script, not by an AI.

Fetching many details can remove the apparent savings or increase total cost. A shorter list can also omit facts needed for a task. These figures do not establish a percentage reduction in total context, billed tokens, money, latency, or errors across agents.

The earlier offline projection example remains independently reproducible with `toolpack test examples/suite.json`: minified 2,925 to 525 `o200k_base` tokens for its own narrower policy. Do not mix its 82.05% result with the new MCP list's 72.64% result; they use different fixtures and retained fields.

## 3. Live public GitHub access: passed in CI

[CI run 49214325083](https://github.com/Abinavmoto/BotMR-Toolpack/actions/runs/49214325083) passed on source commit `c79411a0df244155797d31edb8ae07e1c87c448c`. Stable Rust 1.100.1 and minimum Rust 1.88.0 both passed their 60 offline tests, fixture suite, and MCP protocol smoke. The stable job also passed the separate live public GitHub list-and-detail test, reading a real issue page and the selected full record without authentication.

The earlier local attempt stopped before receiving an HTTP response because this workspace could not resolve `api.github.com`; moving that specific check to the hosted CI runner resolved the environmental restriction.

The stable CI job explicitly runs:

```sh
cargo test --locked --test github_adapter \
  live_public_list_and_detail_smoke -- --ignored --nocapture
```

It fetches one public `rust-lang/rust` list page and then that record, without writes. Current CI supplies its temporary job token through `TOOLPACK_CI_GITHUB_TOKEN` to avoid shared-runner anonymous rate limits; local opt-in runs remain anonymous unless that test-specific variable is explicitly supplied. The successful initial source/release checks described above used anonymous access. Successful completion is a required CI gate for publication. Inspect the [Actions runs](https://github.com/Abinavmoto/BotMR-Toolpack/actions) for observed results on the source commit. Minimum-Rust and platform test suites remain deterministic/offline apart from dependency installation. A separate normal-CI run on the release commit encountered an anonymous HTTP 403 rate limit after its offline tests passed; the release workflow's own live check passed. This prompted the explicit CI-credential change, without weakening assertions or altering the release binary.

## 4. Actual Codex-agent trial: blocked locally

The installed client is `codex-cli 0.172.0-alpha.2`, and its normal login-status command reported an existing ChatGPT login. An ephemeral, read-only execution failed during app-server initialization with a read-only-filesystem error, before any model response or MCP tool call. The documented invocation-only `sqlite_home` override resolved the SQLite-path warning but did not resolve the remaining initialization error. Authentication files, global settings, and protected directories were not changed.

**Zero model tasks completed. This is a blocked trial, not a 0% answer-accuracy score.** No native Codex compatibility or quality improvement is inferred from a saved configuration or a protocol test.

The repeatable runner [scripts/codex_trial.py](../scripts/codex_trial.py) now contains five small tasks, including a bounded comment read. The original four covered paged open-issue listing excluding PRs; an exact Unicode filename/code from a body; PR detail plus comments-coverage reporting; and a missing record. It checks actual tool-call events and final answers, and rejects non-Toolpack data tools. Running it needs an installed, authenticated Codex CLI with writable runtime state and model connectivity. It uses that account's model quota.

A successful run of those examples would establish a narrow integration result. It would still not be a representative agent-quality study or paired cost benchmark. Claude Code and Gemini CLI end-to-end runs have not been performed; their guides are documented configuration examples.

## 5. Downloadable artifact checks

[The first release run](https://github.com/Abinavmoto/BotMR-Toolpack/actions/runs/49214668410) passed all three target builds and extracted-archive checks. Publication then stopped at tag creation with HTTP 403; no tag or release was created. The CI credential fix had advanced the default branch's workflow files while the older release commit was building, consistent with [GitHub's documented workflow-permission restriction](https://docs.github.com/en/rest/releases/releases#create-a-release). The [subsequent release run](https://github.com/Abinavmoto/BotMR-Toolpack/actions/runs/49215994618) published [v0.2.0-alpha.1](https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.2.0-alpha.1) from commit `96c11af`. Publication now also checks that remote main still equals the triggering commit before creating any tag. Keep main unchanged through publication; if it advances, create a fresh request and rerun the gates.

The release workflow tests stable Rust and Rust 1.88, then builds Linux x86-64 musl, macOS Apple silicon, and Windows x86-64. On each runner it executes the target tests, extracts the archive, runs the actual binary, checks the offline fixture suite, and opens an MCP session. It verifies uploaded draft downloads before publication. The release and workflow links are the evidence of completed remote platform runs; merely having a workflow file is not execution evidence.

## Next evidence needed before broad production claims

Use sanitized real responses and a fixed set of realistic tasks, including cases requiring omitted bodies and comments, not only list-only questions. Compare an unprojected baseline with Toolpack using the same model/client/version and task conditions. Measure task correctness, missing facts, calls/retries, end-to-end latency, all input/output usage, and provider-reported billing where available. Report failed tasks and uncertainty, not just an average token reduction.

Start with a small number of real users and retain explicit prerelease status. This release has no hosted availability promise, production support SLA, or general guarantee about all agents.
