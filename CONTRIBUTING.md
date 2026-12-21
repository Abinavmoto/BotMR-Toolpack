# Contributing to BotMR Toolpack

Thank you for helping make tool responses easier to inspect and test.

## Useful changes

Small reproductions are especially useful: an original JSON fixture, a policy, the candidate view, the command, and the expected result. Use fictional records or remove sensitive data before sharing. Include `toolpack --version`, your operating system, and the selected encoding.

A proposal should explain the agent task the view serves and which values must remain. For a new projection feature, identify what information can be removed and how a test detects an incorrect view. Do not use a lower token count alone as evidence of correctness.

## Local workflow

Use Rust 1.88 or newer. Run these checks from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo run --locked -- test examples/suite.json --json
python scripts/mcp_smoke.py --binary target/debug/toolpack
python scripts/local_smoke.py --binary target/debug/toolpack
cargo test --locked --test setup_workflow
python scripts/release_test.py
```

Commit changes to Cargo.lock when dependencies change. Keep test fixtures small and deterministic. Add regression coverage for a substantive parser, projection, contract, or budget bug; avoid tests that only repeat implementation details.

For command changes, update the help text and README together. Preserve the distinction between invalid input (exit 2) and a completed check that fails its contract or budget (exit 3). An invalid candidate must not satisfy an expected-failure fixture.

## Compatibility expectations

Toolpack is in public beta. Reports and policies include a version so changes can be made explicitly. Keep array count and order, original-byte snapshots, explicit tokenizer names, and exact expected-view verification intact unless a proposed version change documents a new contract.

The GitHub MCP adapter is deliberately read-only and bound to one repository. New connectors need their own field contract, bounded transport, failure behavior, and on-demand detail path. Full JSON Schema validation, a universal MCP proxy, a hosted service, and automatic summarisation remain outside this beta. Discuss larger changes before building them.

## Licensing

Submit only code and fixtures you have the right to contribute. Contributions intentionally submitted for inclusion are under Apache-2.0 unless a separate written agreement says otherwise, consistent with section 5 of LICENSE. Dependencies and attributed material retain their own applicable licences. Do not copy implementation code from another project without checking and retaining the required notices.

## Reporting a vulnerability

Use the private process in [SECURITY.md](SECURITY.md). A public bug report should not contain secrets, personal data, or exploit details that expose another system.
