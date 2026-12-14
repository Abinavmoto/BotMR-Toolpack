# Changelog

## 0.1.0 — unreleased alpha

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
