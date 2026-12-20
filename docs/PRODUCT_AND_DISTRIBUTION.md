# BotMR Toolpack: product and distribution notes

Historical distribution notes from 14 December 2026 for 0.2.0-alpha.1. See [the current release notes](RELEASE_NOTES.md) for the beta and [triage benchmark](TRIAGE.md) for its scope. This document separates implemented behavior from proposed distribution and commercial experiments. It records no customers, revenue, or paid conversions. The current release adds a repository-bound GitHub MCP connector to the offline core; current installation, measured evidence, and release status are in [INSTALL.md](INSTALL.md), [EVALUATION.md](EVALUATION.md), and [GitHub Releases](https://github.com/Abinavmoto/BotMR-Toolpack/releases). A crates.io package remains unpublished.

## The product decision

Build a small, original Rust tool for developers who maintain AI tool responses: **declare a task-specific JSON view, check what must remain, and prevent the view from growing past its budget.**

The first customer hypothesis is a developer or small team maintaining several tools that return long lists of issues, search results, repository metadata, or API records. They already have fixtures and can decide which fields a task needs. They want a reviewable check in their own development workflow.

The implemented alpha combines JSON measurement, opt-in projections, preserved-value checks, exact expected-view comparison, budget gates, original-byte snapshots, and fixture suites. Its local GitHub MCP server now applies the same checks before a list reaches an agent and provides full issue details separately. The core and synthetic demo run offline; live GitHub mode needs network access and optionally a GitHub token. Toolpack itself needs no VPS, AI subscription, or model API key.

Rust supports a native CLI distribution and a reusable library. It is an implementation choice, not evidence of a market or a benchmark advantage. Performance claims require a published workload and measurements against alternatives.

## Evidence and its limits

The MCP project's [discussion #1709](https://github.com/modelcontextprotocol/modelcontextprotocol/discussions/1709), converted from issue #1704 on 23 October 2025, requests field projection for tool results to reduce unnecessary context. It is a community proposal, not evidence that projection was adopted into MCP or that buyers will pay for Toolpack. Its author's percentage-saving and revenue examples are not our measured results.

The current [MCP tools specification](https://modelcontextprotocol.io/specification/2026-07-28/server/tools) allows structured content and declared output schemas, and expects structured results to conform to their declared schema. That makes a view's data contract relevant: trimming a result can invalidate its schema. Toolpack does not claim protocol-level projection support or automatically fix an upstream schema.

The narrower hypothesis to validate is: developers prefer one reproducible workflow for a view, its required facts, its budget, and its review evidence over maintaining those pieces separately. A usable alpha can test that hypothesis; this research cannot establish it.

## Alternatives already solve parts of the job

| Alternative | What it already provides | Where Toolpack must earn its place |
|---|---|---|
| [jq](https://jqlang.org/manual/) | JSON transformations and explicit field selection | Convenient, repeatable preservation checks, budgets, snapshots, and suite expectations around the transformation |
| [tiktoken](https://github.com/openai/tiktoken) and [tiktoken-rs](https://github.com/zurawiki/tiktoken-rs) | Named encodings and token counts | These are dependencies and foundations; counting alone is not the product |
| [MCP Inspector CLI](https://github.com/modelcontextprotocol/inspector/blob/main/clients/cli/README.md) | Tool inspection, scripted calls, load tests, latency/throughput gates, and baseline regressions | Focus on offline content contracts and output budgets; avoid duplicating its latency profiler |
| [mcp-size](https://github.com/zororaka00/mcp-size) | Tool-definition size analysis, token budgets, baseline differences and CI checks | Token counting alone is already served; make the projection and required-value workflow useful |
| [mcp-eval-gate](https://github.com/Umer-2612/mcp-eval-gate) | Golden MCP calls, output assertions, baselines and regression gates | This is an established testing category; Toolpack starts with local, explicit JSON views and combined preservation/budget checks |
| [Promptfoo assertions](https://www.promptfoo.dev/docs/configuration/expected-outputs/) | Assertions and evaluations for model/application outputs | Complement downstream task evaluation with deterministic checks on the tool response view |
| A few scripts in an existing test suite | The team can assemble projections, comparisons, and token counts itself | Installation, diagnostics, report clarity, and maintenance must save enough effort to justify another tool |

For example, a short jq command can already project an `items` array while retaining siblings. Toolpack's proposed value is the complete review-and-regression workflow around that operation. It is not a claim that field selection is a new invention.

## What stays free

The Apache-2.0 local core includes measurement, both initial encodings, projection, preservation checks, expected-view verification, budgets, fixture suites, reports, and snapshots. No login, per-file quota, or paid unlock is planned for those functions. Basic reliability and security fixes belong in the core.

Keep the licence, contribution terms, and dependency notices explicit. A published open-source version remains available under the rights it grants. Names, logos, and another project's commercial package should not be treated as interchangeable with its source-code licence.

### Lessons from the examples Moto suggested

[FUXA's public code is MIT](https://github.com/frangoteam/FUXA/blob/master/LICENSE). Its [README](https://github.com/frangoteam/FUXA/blob/master/README.md) advertises FUXA Pro at **€100 once**, including professional features such as branding and event logging, while the official site also offers commercial services. I did not establish public Pro redistribution/OEM terms. [PlantCraft](https://plantcraft.io/) follows a different approach: Apache-2.0, no paid edition, and no locked features; its [commercial facts](https://github.com/jonathanwvd/PlantCraft/blob/main/site/knowledge/facts.md) publish no prices and invite enquiries. Its [alpha support policy](https://github.com/jonathanwvd/PlantCraft/blob/main/docs/support-policy.md) says there is no paid support or response-time guarantee. Neither project's public price or policy demonstrates revenue. The useful lesson is to make the free utility real and state the paid boundary plainly.

## A possible paid service, later

The commercial hypothesis is managed fixture runs and reports across repositories:

- Private fixture storage with explicit retention and access controls.
- Scheduled runs and comparisons across policy or application versions.
- A team history of what changed, who reviewed it, and which checks passed.
- Repository integration that produces a concise review report.
- Central configuration for teams with many tools or repositories.

The local tool should remain sufficient for a team that wants to operate this itself. Customers would pay for operation and coordination, not the right to run a projection or see a security fix.

Possible **pricing tests** are US$29 per month for a small-team service and US$99 per month for multiple repositories and shared reporting. These are hypotheses, not active offers or established market prices. No service, checkout, retention guarantee, support SLA, or paying customer is implied. Before offering one, define included storage/runs, deletion behaviour, failure handling, and support scope from actual usage.

Avoid a consulting-led promise to rewrite arbitrary customer agents. That creates bespoke work and conflicts with the intended self-service operation. A narrow hosted workflow is easier to automate, but unattended operations still require monitoring and cannot be assumed from a working CLI.

## First users and first paying customer

### Stage 1: publish a useful, reproducible alpha

Use one synthetic issue-list example. Show the raw response, the declared keep-list, the resulting view, and a report. Then deliberately alter an ID or remove a row and show the check fail. The failure demo explains why the product includes contracts rather than presenting only a smaller number.

Publish source, install instructions, the exact policy, and the fixture suite together. Report token counts with the selected encoding and representation. Do not turn the example's reduction into a claim about all tools or provider bills.

### Stage 2: distribution through the work itself

The initial channels are Moto's [X account](https://x.com/abinavmoto), a public repository, reproducible example reports, and searchable documentation for specific problems. Useful topics include preserving IDs in a projected response, catching row loss, distinguishing minification from field removal, and measuring both named encodings.

Use relevant community show-and-tell spaces only when their rules permit it. The contribution should be a useful example with runnable files and a clear limitation. A closed standards issue is not a distribution permission or a reason to post unsolicited promotion. No posts, direct messages, comments, or outreach have been sent as part of this build.

The release workflow now produces native archives and checksums after its gates pass. Keep crates.io and package-manager recipes as later distribution work based on actual user demand; no unpublished install command should be advertised.

### Stage 3: learn from usage

Track evidence that shows actual utility, with consent where needed:

- Can a new user run the included example without help?
- Can they bring one sanitized real response and express the view they need?
- Does the checker catch a mistake in a fixture that matters to their task?
- Do they add the suite to CI and use it on a second change?
- What still requires a handwritten script or manual review?

Repository stars and social impressions are distribution signals, not retention or payment evidence. The offline CLI has no reason to acquire hidden telemetry merely to populate a dashboard.

### Stage 4: offer a small paid pilot only after repeated use

Use an initial decision threshold, not a forecast: seek five independent teams trying their own fixtures, three running a suite again on a later change, and at least one asking for recurring team reporting or hosted operation. If the need is only a local script, keep the project useful and do not build a service to force a business model.

The first paid pilot should have one explicit outcome: scheduled runs and reviewed reports for an agreed set of repositories. Ask the team to pay for that continuing service; free downloads and enthusiastic comments do not substitute for a payment decision. Any provider checkout and merchant verification must be configured by the account owner.

## Drafts for @abinavmoto

These are unsent drafts for the initial public-source alpha. The initial source commit passed remote CI. Binary downloads are now available from [GitHub Releases](https://github.com/Abinavmoto/BotMR-Toolpack/releases).

### Announcement

> Building BotMR Toolpack in Rust. Give it a JSON tool response, choose the fields your agent needs, then check the IDs, URLs and records that must survive. It keeps the original and can fail CI when a view breaks its contract or budget. Alpha: https://github.com/Abinavmoto/BotMR-Toolpack

### Demo follow-up

> Today's Toolpack test: a smaller issue list that accidentally changes an ID. The token budget passes. The contract check fails. That's the behaviour I want. The fixture and policy are in the repo so you can reproduce it.

### Candid progress note

> Toolpack currently works on JSON files. No live MCP proxy and no claim that fewer tokens means a better answer. I'm testing explicit views for specific tasks. If you have a tool response that is painful to maintain, a sanitized example would help shape the next version.

Avoid claims such as “save 90% on every agent,” “zero information loss,” “production proven,” or “faster than every Python tool.” Publish actual measurements and what they include when there is enough evidence.

## Infrastructure and account enablement

No VPS is needed for the local alpha. The source repository is [Abinavmoto/BotMR-Toolpack](https://github.com/Abinavmoto/BotMR-Toolpack), with GitHub Actions workflows included. Verify remote CI before distributing release artifacts.

For a later service, enable domain DNS, a small deployment environment, secret storage, a billing account, and a real support route. User subscriptions to chat products should not be assumed to include API capacity or automation rights. Use each service through the access actually configured.

## Concrete publication checklist

1. Use [Abinavmoto/BotMR-Toolpack](https://github.com/Abinavmoto/BotMR-Toolpack) as the source repository. The initial public-source alpha includes installation instructions, example policies, and the fixture suite.
2. Add the actual repository metadata and security contact route. Enable private vulnerability reports if supported.
3. Review the licence and bundled dependency notices, ensure Cargo.lock is committed, and check that generated runs and secrets are excluded.
4. Run formatting, clippy, Rust tests, and the included fixture suite. Run the README commands from a clean checkout.
5. Review a passing snapshot and an intentional failing snapshot. Confirm the original file is byte-for-byte preserved and the command returns the documented status.
6. Check the selected tokenizer and actual report figures. Keep the raw, minified, and projected measurement bases distinct in the demo.
7. Push the version tag only when the source and changelog are ready. The release workflow checks the tag against Cargo.toml, runs CI, builds three target archives, verifies checksums, and creates a **draft prerelease**.
8. Review the CI results and archives. Linux x86-64 with musl on Ubuntu 24.04, macOS Apple silicon, and Windows x86-64 are the configured targets; a workflow definition is not evidence of completed execution on all three. Locally built GNU-target binaries have separate libc requirements and must be labelled accordingly.
9. Publish the reviewed prerelease and then use its real URL in the announcement. Check crates.io name availability and package contents before a separate crate publication.
10. Record feedback as concrete fixtures or issues. Choose the next feature from a repeated task, not social engagement alone.

The generated archives include source, examples, policies, documentation, licence material, and the executable. SHA-256 checksums help identify transfer changes; they are not signatures. Windows signing and macOS notarisation are outside this initial release workflow.
