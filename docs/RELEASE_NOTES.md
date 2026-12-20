# BotMR Toolpack v0.2.0-alpha.2

**Run `toolpack demo` to see exactly what a coding agent receives when it scans issues and then opens one.** The new command embeds a synthetic repository in the executable. It runs offline without credentials, Python or a model.

[Interactive walkthrough](https://abinavmoto.github.io/BotMR-Toolpack/) · [Installation and checksums](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-alpha.2/docs/INSTALL.md) · [MCP setup](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-alpha.2/docs/AGENT_INTEGRATION.md)

## Try the new demo

Download the ZIP for your system and compare its SHA-256 with `SHA256SUMS`. Extract it and run the command from inside the extracted directory.

| Platform | Archive suffix | First command |
| --- | --- | --- |
| macOS on Apple silicon | `aarch64-apple-darwin.zip` | `chmod +x toolpack && ./toolpack demo` |
| Linux x86-64 | `x86_64-unknown-linux-musl.zip` | `chmod +x toolpack && ./toolpack demo` |
| Windows x86-64, PowerShell | `x86_64-pc-windows-msvc.zip` | `.\toolpack.exe demo` |

Use `demo --json` to inspect each payload and the checks. The demo uses the same Rust service as the GitHub MCP server. The separate [measurement script](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-alpha.2/scripts/measure_mcp_fixture.py) measures an actual stdio exchange.

## What the demo checks

All 12 records stay in order. The list omits issue bodies and checks 141 values. Opening issue 1 returns its full original record, including the Unicode filename.

| Synthetic response text | o200k_base tokens |
| --- | ---: |
| Minified raw array | 4,397 |
| Checked list | 1,541 |
| List plus one detail | 1,938 |

The 64.95% reduction applies only to the list text on this fixture. Additional detail calls can erase it. These counts exclude client prompts, model output and billing. [See the evidence and limitations](https://github.com/Abinavmoto/BotMR-Toolpack/blob/v0.2.0-alpha.2/docs/EVALUATION.md).

## Packaging and limits

Each archive includes source, examples and dependency notices. Open `docs/site/index.html` for the interactive guide offline. Each target runs the demo, fixture suite and MCP smoke test from its extracted archive. Checksums verify file integrity. The binaries are unsigned and macOS builds are unnotarised.

The GitHub connector remains read-only, bound to one repository over local stdio. It retrieves issue bodies on demand and does not fetch comment threads. [Report an issue or suggest a use case](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose).
