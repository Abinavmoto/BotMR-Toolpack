# Install and try BotMR Toolpack

Toolpack is a beta for developers preparing and checking AI tool responses. The executable includes the local JSON commands and a GitHub MCP server over standard input/output. It runs on your machine. A VPS or model subscription is not required.

## Download an executable

Open [GitHub Releases](https://github.com/Abinavmoto/BotMR-Toolpack/releases) and choose a **published prerelease**. Download its platform ZIP and `SHA256SUMS` from the same release. A draft release is not a public download. If the release has no platform assets yet, use the source installation below.

Choose the matching archive from [v0.3.0-beta.1](https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.3.0-beta.1). Each archive includes the offline demo, [client setup and usage commands](SETUP.md) and both MCP servers. The automatic source ZIP and tarball require a build.

| System | Archive |
| --- | --- |
| Linux x86-64 | `botmr-toolpack-0.3.0-beta.1-x86_64-unknown-linux-musl.zip` |
| macOS on Apple silicon | `botmr-toolpack-0.3.0-beta.1-aarch64-apple-darwin.zip` |
| Windows x86-64 | `botmr-toolpack-0.3.0-beta.1-x86_64-pc-windows-msvc.zip` |

Rust and Python are not required to run these executables. Archives also contain examples, source, documentation, and dependency notices. Intel Macs and Linux ARM64 do not have a declared binary target in this release. Build from source on those systems and report the result without assuming support.

### Check the download

Compare the archive's SHA-256 with its filename's entry in `SHA256SUMS`.

**Linux**

```sh
sha256sum botmr-toolpack-0.3.0-beta.1-x86_64-unknown-linux-musl.zip
```

**macOS**

```sh
shasum -a 256 botmr-toolpack-0.3.0-beta.1-aarch64-apple-darwin.zip
```

**Windows PowerShell**

```powershell
Get-FileHash .\botmr-toolpack-0.3.0-beta.1-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

These checks detect a different download. They are not code signatures. The initial binaries are not code-signed or notarised. If your operating system blocks an unsigned executable, follow its normal application trust process or build from source. Keep the operating system's security protections enabled.

### Linux

```sh
unzip botmr-toolpack-0.3.0-beta.1-x86_64-unknown-linux-musl.zip
cd botmr-toolpack-0.3.0-beta.1-x86_64-unknown-linux-musl
chmod +x toolpack
./toolpack --version
./toolpack demo
./toolpack test examples/suite.json
```

### macOS on Apple silicon

```sh
unzip botmr-toolpack-0.3.0-beta.1-aarch64-apple-darwin.zip
cd botmr-toolpack-0.3.0-beta.1-aarch64-apple-darwin
chmod +x toolpack
./toolpack --version
./toolpack demo
./toolpack test examples/suite.json
```

### Windows PowerShell

```powershell
Expand-Archive .\botmr-toolpack-0.3.0-beta.1-x86_64-pc-windows-msvc.zip -DestinationPath .
Set-Location .\botmr-toolpack-0.3.0-beta.1-x86_64-pc-windows-msvc
.\toolpack.exe --version
.\toolpack.exe demo
.\toolpack.exe test examples/suite.json
```

The demo compares 4,397 tokens of minified synthetic records with a 1,203-token list and one 397-token detail. Use `demo --json` for the individual counts and checks. It measures JSON response text only. The [interactive guide](https://abinavmoto.github.io/BotMR-Toolpack/) walks through the same example. Open `docs/site/index.html` from the extracted archive to follow along offline.

The extracted ZIP contains one top-level folder. Run all file examples **inside that folder**, beside `toolpack` or `toolpack.exe`. The binary alone is sufficient for `demo`. Keep `examples/` and `scripts/` in place for the fixture and smoke tests.

The fixture suite should finish with every expected result matched. Some cases deliberately fail a contract. The suite passes when those failures are correctly detected.

## Try a useful local check

**Linux and macOS**

```sh
./toolpack optimize examples/issues.raw.json \
  --policy examples/issues.policy.json \
  --out first-run
```

**Windows PowerShell**

```powershell
.\toolpack.exe optimize examples/issues.raw.json --policy examples/issues.policy.json --out first-run
```

Read `first-run/report.md`, then compare `first-run/original.json` and `first-run/optimized.json`. The same directory holds `first-run/policy.json` and `first-run/report.json`. The policy selects a specific view and checks the facts it requires. `optimize` needs a new output directory, so choose a different name for the next run.

The original snapshot retains the full input. Use a sanitized fixture when sharing feedback. A successful check does not establish that removed fields are unnecessary for every agent task.

## Connect an MCP client using the offline example

With **stdio**, the client starts `toolpack` and exchanges protocol messages through its input and output. Running that command in a terminal by itself may wait for a client. It is not a web server and has no browser port.

This is an example configuration for a client that supports a `mcpServers` configuration object and stdio servers. Client settings vary. This example alone is not a claim of compatibility with every client.

```json
{
  "mcpServers": {
    "toolpack-github": {
      "command": "/absolute/path/to/toolpack",
      "args": [
        "mcp", "github",
        "--repo", "demo/toolpack",
        "--fixture", "/absolute/path/to/examples/github-demo.json"
      ]
    }
  }
}
```

Use the actual absolute executable and fixture paths from your extracted archive. On Windows, use the full `toolpack.exe` path and escape backslashes in JSON, for example `"C:\\Tools\\Toolpack\\toolpack.exe"`.

Restart or reconnect the server through your client's normal controls. Confirm that the twelve GitHub tools appear, starting with `list_issues`, `get_issue` and `get_recent_comments`, before asking the model to use them. Fixture mode operates on bundled synthetic data and does not require GitHub credentials or a network connection. Follow the [connection guide](AGENT_INTEGRATION.md) and [first-user walkthrough](FIRST_USERS.md) and record which client/version you tried.

## Use a real GitHub repository

After the fixture works, replace the entire argument list with the live configuration.

```json
["mcp", "github", "--repo", "owner/repository"]
```

Remove `--fixture` and its path. Public repository reads can be attempted without a token, subject to GitHub's API limits. Private repository access requires a token with the necessary access to that repository. Supply it as **`GITHUB_TOKEN`** to the server process through your client's supported secret/environment settings. Do not commit a token to configuration files or include it in issue reports.

GitHub reads are scoped to the configured `--repo`. Toolpack can list and search issues, open one record, read recent comments, and inspect pull requests, diffs, checks and commits. Use `brief: true` for a title scan, or `brief: false` for labels and assignments. An omitted `brief` keeps labels when the page is small. For a local checkout, start `toolpack mcp local --root DIR`. The token controls GitHub access. Review the specific tools and response contract before using the result in a workflow that matters.

## Build from source

Use the Rust version specified by `rust-version` in `Cargo.toml`, or a newer supported toolchain, with Cargo and Git.

```sh
git clone https://github.com/Abinavmoto/BotMR-Toolpack.git
cd BotMR-Toolpack
cargo install --path . --locked
toolpack --version
toolpack demo
toolpack test examples/suite.json
```

Run fixture commands from the repository root. Cargo installs only the executable on your PATH. Use a full path to the fixture when another process launches Toolpack.

To reproduce a release, check out its published version tag before installing. There is no documented `cargo install botmr-toolpack` registry command until the crate is actually published.

## Report what happened

Use [the issue forms](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose) for installation problems, bugs, or a useful response shape. Include the version, operating system, whether you used a local file, MCP fixture, or live GitHub, and a minimal sanitized reproduction. Use [SECURITY.md](../SECURITY.md) for sensitive vulnerability reports.
