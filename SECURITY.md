# Security policy

## Alpha support

Security fixes target the current development line and the latest alpha release. There is no response-time commitment, paid support plan, or certification.

## Reporting privately

Use the [project repository's](https://github.com/Abinavmoto/BotMR-Toolpack) **Security → Report a vulnerability** feature if enabled. If that route is unavailable, ask the maintainer for a private reporting channel without including sensitive details in the public request. A private reporting route has not yet been verified.

Include the affected version, a minimal synthetic reproduction, expected behaviour, observed behaviour, and impact. Avoid sharing real credentials or customer payloads.

## Data handling

Toolpack 0.1.0 operates on local JSON files and does not need a model API or live MCP server. Building and installing dependencies may require network access through Cargo.

`optimize` saves the **entire original input** along with the view, policy, and reports. This is deliberate review evidence, not redaction. Failed checks also leave snapshots for review. Treat the output directory with the same access restrictions as the source data.

Reports do not embed source values, but paths, field names, and policy names can still reveal sensitive metadata. Review them before publishing or uploading them as CI artifacts.

- Use approved or synthetic fixtures in public repositories and CI uploads.
- Keep generated runs outside version control unless they have been reviewed.
- Choose a new output path for each run; overwriting existing snapshot directories is refused.
- Do not treat a checksum as encryption, authentication, or proof that an artifact is safe.
- Do not send an optimized view to an agent solely because a token budget passes. Validate the intended task and integration contract.

## Trust boundaries

Policies determine which fields remain. A policy can intentionally remove facts the task needs, even when its own checks pass. Review policy changes as application changes.

The preservation checker is not a full JSON Schema validator. It does not enforce an upstream MCP output schema, redact secrets, evaluate prompt injection, or certify privacy compliance. Unknown or malicious JSON should be handled as untrusted input, and reasonable file-size limits should be used in calling environments.

Release archives include checksums for transfer verification. The draft release workflow does not currently provide code signing, macOS notarisation, or a signed software attestation.
