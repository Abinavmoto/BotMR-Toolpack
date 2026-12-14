# Security policy

## Alpha support

Security fixes target the current development line and the latest alpha release. There is no response-time commitment, paid support plan, or certification.

## Reporting privately

Use the [project repository's](https://github.com/Abinavmoto/BotMR-Toolpack) **Security → Report a vulnerability** feature if enabled. If that route is unavailable, ask the maintainer for a private reporting channel without including sensitive details in the public request. A private reporting route has not yet been verified.

Include the affected version, a minimal synthetic reproduction, expected behaviour, observed behaviour, and impact. Avoid sharing real credentials or customer payloads.

## Data handling

The offline JSON commands operate on local files. The MCP GitHub adapter either reads a fixed local fixture or makes HTTPS GET requests to `api.github.com` for a repository selected at startup. It has no issue write tools, arbitrary URL tool arguments, or remote listener. Fixture mode does not construct an HTTP client or use credentials. Building and installing dependencies may require network access through Cargo.

Live mode optionally reads `GITHUB_TOKEN` from its process environment. Use repository-limited read permissions where possible. Toolpack does not print the token or upstream error bodies, follow HTTP redirects, or inherit proxy settings. A client may log successful tool results, and those results are sent to the client's model provider according to that client's behavior. Read-only access does not make private issue content public-safe.

MCP mode keeps responses in process memory and does not create automatic disk snapshots. It bounds incoming protocol frames to 64 KiB, active tool calls to four, upstream responses to 4 MiB, compact lists to 256 KiB/12,000 `o200k_base` tokens, and full detail results to 1 MiB. Oversized results fail explicitly; the token budget is not a bound on all client/model conversation overhead.

`optimize` saves the **entire original input** along with the view, policy, and reports. This is deliberate review evidence, not redaction. Failed checks also leave snapshots for review. Treat the output directory with the same access restrictions as the source data.

Reports do not embed source values, but paths, field names, and policy names can still reveal sensitive metadata. Review them before publishing or uploading them as CI artifacts.

- Use approved or synthetic fixtures in public repositories and CI uploads.
- Keep generated runs outside version control unless they have been reviewed.
- Choose a new output path for each run; overwriting existing snapshot directories is refused.
- Do not treat a checksum as encryption, authentication, or proof that an artifact is safe.
- Do not send an optimized view to an agent solely because a token budget passes. Validate the intended task and integration contract.

## Trust boundaries

Policies determine which fields remain. A policy can intentionally remove facts the task needs, even when its own checks pass. Review policy changes as application changes.

The preservation checker is not a full JSON Schema validator. It does not enforce an arbitrary upstream MCP output schema, redact secrets, neutralize prompt injection, or certify privacy compliance. Issue titles, bodies, labels, and URLs are untrusted repository content. The server describes them as data, but the agent still needs to enforce its own instruction boundary. A full issue body can contain malicious instructions.

The local server exposes only its two declared tools and returns each result once as JSON text. Its input schemas reject extra tool arguments. It does not advertise an output schema for these alpha tools. An MCP `readOnlyHint` is descriptive metadata; the actual implementation must continue to make read-only requests.

Public-repository mode works without credentials but remains subject to GitHub rate limits. Errors expose safe status/retry metadata without automatically retrying. There is no atomic multi-page snapshot; new or edited issues can change a later page or detail call.

Release archives include checksums for transfer verification. The release workflow does not currently provide code signing, macOS notarisation, or a signed software attestation.
