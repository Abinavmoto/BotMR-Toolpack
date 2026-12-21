#!/usr/bin/env python3
"""Build and publish an explicitly requested prerelease from one immutable commit.

Python 3.11+, the standard library, and GitHub CLI are sufficient. Publishing
is restricted to the manifest-triggered main-branch GitHub Actions workflow.
Existing tags, releases, and assets are never replaced.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tempfile
import tomllib
from urllib.parse import urlsplit, urlunsplit
import zipfile


REPOSITORY = "Abinavmoto/BotMR-Toolpack"
TARGETS = {
    "x86_64-unknown-linux-musl": "toolpack",
    "aarch64-apple-darwin": "toolpack",
    "x86_64-pc-windows-msvc": "toolpack.exe",
}
ROOT_FILES = {
    "Cargo.toml", "Cargo.lock", "README.md", "LICENSE", "NOTICE",
    "CHANGELOG.md", "CONTRIBUTING.md", "SECURITY.md", ".gitignore",
    "release-manifest.json",
}
SOURCE_DIRS = {"src", "tests", "examples", "docs", "scripts", "THIRD_PARTY_LICENSES", ".github"}
REQUIRED_FILES = ROOT_FILES | {
    "src/main.rs", "src/lib.rs", "src/demo.rs",
    "docs/RELEASE_NOTES.md", "docs/CLI.md", "docs/assets/comparison.svg",
    "docs/INSTALL.md", "docs/FIRST_USERS.md", "docs/site/index.html",
    "docs/site/style.css", "docs/site/mark.svg", "docs/site/guide.js",
    "examples/suite.json", "examples/github-demo.json", "scripts/mcp_smoke.py",
    "scripts/measure_mcp_fixture.py", "scripts/triage_benchmark.py",
    "scripts/github_benchmark.py", "scripts/local_smoke.py", "scripts/local_benchmark.py",
    "scripts/agent_benchmark.py",
    "docs/LOCAL.md", "docs/evidence/local-tools.json",
    "docs/AGENT_BENCHMARK.md", "docs/evidence/agent-benchmark.json",
    "src/local.rs", "src/local_mcp.rs", "src/github/comments.rs", "src/github/search.rs",
    "src/github/pulls.rs", "src/github/checks.rs", "src/github/commits.rs",
    "examples/issues.raw.json", "examples/issues.policy.json", "examples/issues.broken-url.json",
    "docs/TRIAGE.md", "docs/evidence/triage.json", "docs/AGENT_INTEGRATION.md",
}


def fail(message: str) -> None:
    raise RuntimeError(message)


def run(command: list[str], *, cwd: Path | None = None) -> str:
    completed = subprocess.run(command, cwd=cwd, text=True, capture_output=True, check=False)
    if completed.returncode:
        # Commands here are fixed build/check commands, never secret-bearing arguments.
        fail(f"Command failed ({completed.returncode}): {' '.join(command)}\n"
             f"{completed.stdout}\n{completed.stderr}")
    return completed.stdout.strip()


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def manifest(root: Path) -> dict:
    value = json.loads((root / "release-manifest.json").read_text(encoding="utf-8"))
    expected_keys = {"schema", "version", "prerelease", "publish", "source"}
    if not isinstance(value, dict) or set(value) != expected_keys:
        fail(f"Release manifest must contain exactly {sorted(expected_keys)}")
    if type(value["schema"]) is not int or value["schema"] != 1:
        fail("Only release-manifest schema 1 is supported")
    if value["prerelease"] is not True or value["publish"] is not True:
        fail("This workflow requires an explicit publish=true, prerelease=true opt-in")
    if value["source"] != "triggering_commit":
        fail("Release source must be the immutable triggering_commit")
    version = value["version"]
    if not isinstance(version, str) or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+-(alpha|beta)\.[0-9]+", version):
        fail("This workflow only publishes explicit X.Y.Z-alpha.N or X.Y.Z-beta.N versions")
    cargo = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    if cargo["package"]["name"] != "botmr-toolpack" or cargo["package"]["version"] != version:
        fail("Release manifest and Cargo.toml package/version must match exactly")
    return value


def verify_commit(root: Path, commit: str) -> None:
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        fail("Source commit must be a full 40-character lowercase Git SHA")
    if run(["git", "rev-parse", "HEAD"], cwd=root) != commit:
        fail("Checkout HEAD does not match the requested source commit")
    if run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=root):
        fail("Tracked source changed after checkout; refusing to package or publish it")


def workflow_context(commit: str) -> None:
    required = {
        "GITHUB_ACTIONS": "true",
        "GITHUB_EVENT_NAME": "push",
        "GITHUB_REF": "refs/heads/main",
        "GITHUB_SHA": commit,
    }
    for name, expected in required.items():
        if os.environ.get(name) != expected:
            fail(f"Publishing requires the expected GitHub Actions context: {name}")
    if os.environ.get("GITHUB_REPOSITORY", "").lower() != REPOSITORY.lower():
        fail("Publishing is restricted to the intended BotMR Toolpack repository")
    event_path = os.environ.get("GITHUB_EVENT_PATH")
    if not event_path:
        fail("The triggering GitHub event is required")
    event = json.loads(Path(event_path).read_text(encoding="utf-8"))
    if event.get("after") != commit or event.get("deleted") is True:
        fail("Push event does not identify the source commit")


def safe_github_error_detail(response: str) -> str:
    """Keep only bounded error text and a GitHub Docs URL, never raw headers/body."""
    parts = re.split(r"\r?\n\r?\n", response, maxsplit=1)
    if len(parts) != 2 or len(parts[1]) > 8192:
        return ""
    try:
        data = json.loads(parts[1])
    except (ValueError, TypeError):
        return ""
    if not isinstance(data, dict):
        return ""
    secrets = [os.environ[name] for name in ("GH_TOKEN", "GITHUB_TOKEN") if os.environ.get(name)]
    details = []
    message = data.get("message")
    if isinstance(message, str):
        for secret in secrets:
            message = message.replace(secret, "[REDACTED]")
        message = re.sub(r"\b(?:gh[pousr]_[A-Za-z0-9_]+|github_pat_[A-Za-z0-9_]+)\b", "[REDACTED]", message)
        message = re.sub(r"(?i)\b(?:bearer|basic)\s+[A-Za-z0-9._~+/=-]+", "[REDACTED AUTH]", message)
        message = re.sub(r"(?i)\b(?:token|authorization)\s*[:=]\s*\S+", "[REDACTED AUTH]", message)
        message = " ".join("".join(char if char.isprintable() else " " for char in message).split())
        if message:
            details.append(message[:320])
    documentation = data.get("documentation_url")
    if isinstance(documentation, str) and len(documentation) <= 512 and all(char.isprintable() for char in documentation):
        parsed = urlsplit(documentation)
        if (parsed.scheme == "https" and parsed.netloc == "docs.github.com"
                and re.fullmatch(r"/(?:en/)?rest/[A-Za-z0-9/_@.\-]*", parsed.path)
                and re.fullmatch(r"[A-Za-z0-9_\-]*", parsed.fragment)
                and not any(secret in documentation for secret in secrets)):
            # Queries can contain arbitrary values; keep only the documented path/anchor.
            details.append(urlunsplit((parsed.scheme, parsed.netloc, parsed.path, "", parsed.fragment)))
    return "; ".join(details)


def github(method: str, endpoint: str, payload: dict | None = None,
           *, allow_missing: bool = False) -> dict | list | None:
    command = ["gh", "api", "--include", "--method", method, endpoint]
    if payload is not None:
        command.extend(["--input", "-"])
    result = subprocess.run(command, input=json.dumps(payload) if payload is not None else None,
                            text=True, capture_output=True, check=False)
    match = re.search(r"^HTTP/\S+\s+(\d{3})\b", result.stdout, flags=re.MULTILINE)
    status_code = int(match.group(1)) if match else None
    if status_code == 404 and allow_missing:
        return None
    if result.returncode or status_code is None or status_code >= 400:
        detail = safe_github_error_detail(result.stdout)
        suffix = f": {detail}" if detail else ""
        fail(f"GitHub API {method} {endpoint} failed (HTTP {status_code}, exit {result.returncode}){suffix}")
    parts = re.split(r"\r?\n\r?\n", result.stdout, maxsplit=1)
    if len(parts) != 2 or not parts[1].strip():
        return None
    return json.loads(parts[1])


def ensure_new_release(version: str) -> None:
    tag = "v" + version
    prefix = f"repos/{REPOSITORY}"
    if github("GET", f"{prefix}/git/ref/tags/{tag}", allow_missing=True) is not None:
        fail(f"Tag {tag} already exists; tags are never replaced")
    if github("GET", f"{prefix}/releases/tags/{tag}", allow_missing=True) is not None:
        fail(f"Release {tag} already exists; releases and assets are never replaced")


def ensure_main_head(commit: str) -> None:
    reference = github("GET", f"repos/{REPOSITORY}/git/ref/heads/main")
    target = reference.get("object") if isinstance(reference, dict) else None
    current = target.get("sha") if isinstance(target, dict) else None
    if not isinstance(current, str) or not re.fullmatch(r"[0-9a-f]{40}", current):
        fail("Could not verify the remote main commit; no publication mutations were attempted")
    if current != commit:
        fail(f"Remote main advanced: release source {commit}, current main {current}. "
             "This attempt created no tag or release. Re-request the unpublished version "
             "from current main and rebuild; keep main unchanged through publication.")


def gate(root: Path, args: argparse.Namespace) -> None:
    data = manifest(root)
    verify_commit(root, args.commit)
    workflow_context(args.commit)
    ensure_main_head(args.commit)
    ensure_new_release(data["version"])
    if args.output:
        with Path(args.output).open("a", encoding="utf-8") as output:
            output.write(f"version={data['version']}\ntag=v{data['version']}\ncommit={args.commit}\n")
    print(f"Release request validated: v{data['version']} from {args.commit}")


def package(root: Path, args: argparse.Namespace) -> None:
    data = manifest(root)
    verify_commit(root, args.commit)
    executable = TARGETS[args.target]
    binary = (root / args.binary).resolve()
    if not binary.is_file() or binary.name != executable:
        fail("Expected release executable was not found")
    if run([str(binary), "--version"], cwd=root) != f"toolpack {data['version']}":
        fail("Executable version does not match the release manifest")
    tracked = set(run(["git", "ls-files", "-z"], cwd=root).split("\0")) - {""}
    selected = sorted(path for path in tracked if path in ROOT_FILES or PurePosixPath(path).parts[0] in SOURCE_DIRS)
    if not REQUIRED_FILES.issubset(set(selected)):
        fail(f"Required release files are missing: {sorted(REQUIRED_FILES - set(selected))}")
    for name in selected:
        path = root / name
        if not path.is_file() or path.is_symlink():
            fail(f"Release source must be regular files: {name}")
    stem = f"botmr-toolpack-{data['version']}-{args.target}"
    dist = root / "dist"
    dist.mkdir(exist_ok=True)
    archive_path = dist / f"{stem}.zip"
    if archive_path.exists() or archive_path.with_suffix(".zip.sha256").exists():
        fail("Release outputs already exist; refusing to overwrite")
    build_info = {
        "version": data["version"], "target": args.target,
        "source_commit": args.commit, "repository": REPOSITORY,
        "binary_sha256": sha256(binary),
        "rustc": run(["rustc", "--version"], cwd=root),
        "status": data["version"].split("-")[1].split(".")[0], "checksums_are_signatures": False,
    }
    with zipfile.ZipFile(archive_path, "x", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        archive.write(binary, f"{stem}/{executable}")
        for name in selected:
            archive.write(root / name, f"{stem}/{name}")
        archive.writestr(f"{stem}/BUILD_INFO.json", json.dumps(build_info, indent=2) + "\n")
    archive_path.with_suffix(".zip.sha256").write_text(
        f"{sha256(archive_path)}  {archive_path.name}\n", encoding="utf-8"
    )
    print(archive_path)


def inspect_archive(archive_path: Path, version: str, target: str, commit: str) -> dict:
    stem = f"botmr-toolpack-{version}-{target}"
    with zipfile.ZipFile(archive_path) as archive:
        names = archive.namelist()
        if len(names) != len(set(names)):
            fail("Archive contains duplicate paths")
        for info in archive.infolist():
            name = PurePosixPath(info.filename)
            if name.is_absolute() or ".." in name.parts or not name.parts or name.parts[0] != stem:
                fail("Archive contains a path outside its expected root")
            if stat.S_ISLNK(info.external_attr >> 16):
                fail("Release archives must not contain symlinks")
        data = json.loads(archive.read(f"{stem}/BUILD_INFO.json"))
        if any(data.get(key) != value for key, value in {
            "version": version, "target": target, "source_commit": commit, "repository": REPOSITORY,
        }.items()):
            fail("Archive build metadata does not match the release source")
        binary = archive.read(f"{stem}/{TARGETS[target]}")
        if hashlib.sha256(binary).hexdigest() != data["binary_sha256"]:
            fail("Packaged executable does not match its recorded checksum")
        cargo = tomllib.loads(archive.read(f"{stem}/Cargo.toml").decode("utf-8"))
        if cargo["package"]["version"] != version:
            fail("Packaged source version does not match the release")
        for name in REQUIRED_FILES:
            if f"{stem}/{name}" not in names:
                fail(f"Archive is missing required source file: {name}")
    return data


def smoke(root: Path, args: argparse.Namespace) -> None:
    data = manifest(root)
    archive_path = root / args.archive
    inspect_archive(archive_path, data["version"], args.target, args.commit)
    with tempfile.TemporaryDirectory(prefix="toolpack-release-smoke-") as temporary:
        destination = Path(temporary)
        with zipfile.ZipFile(archive_path) as archive:
            archive.extractall(destination)
        extracted = destination / archive_path.stem
        binary = (extracted / TARGETS[args.target]).resolve()
        if os.name != "nt":
            binary.chmod(binary.stat().st_mode | 0o111)
        if run([str(binary), "--version"], cwd=extracted) != f"toolpack {data['version']}":
            fail("Extracted executable reported an unexpected version")
        # Run outside the archive to ensure the demo really is self-contained.
        print(run([str(binary), "demo"], cwd=destination))
        print(run([str(binary), "test", "examples/suite.json", "--json"], cwd=extracted))
        print(run([sys.executable, "scripts/mcp_smoke.py", "--binary", str(binary)], cwd=extracted))
        measurements = json.loads(run(
            [sys.executable, "scripts/measure_mcp_fixture.py", "--binary", str(binary)], cwd=extracted
        ))
        demo = json.loads(run([str(binary), "demo", "--json"], cwd=destination))
        for name, payload in demo["payloads"].items():
            if any(measurements["payloads"][name][key] != payload[key] for key in ("sha256", "bytes", "tokens")):
                fail(f"Demo and stdio measurements disagree for {name}")
        # Run the CLI walkthrough independently on every extracted platform.
        raw = "examples/issues.raw.json"
        policy = "examples/issues.policy.json"
        run([str(binary), "optimize", raw, "--policy", policy, "--out", "first-run"], cwd=extracted)
        snapshot = extracted / "first-run"
        if (snapshot / "original.json").read_bytes() != (extracted / raw).read_bytes():
            fail("The saved snapshot differs from the original fixture")
        if not (snapshot / "report.md").is_file():
            fail("CLI walkthrough report is missing")
        run([str(binary), "verify", raw, "first-run/optimized.json", "--policy", policy, "--json"], cwd=extracted)
    print(f"Extracted archive smoke test passed: {archive_path.name}")


def assemble(root: Path, args: argparse.Namespace) -> None:
    data = manifest(root)
    verify_commit(root, args.commit)
    dist = root / "dist"
    expected = {f"botmr-toolpack-{data['version']}-{target}.zip": target for target in TARGETS}
    if {path.name for path in dist.glob("*.zip")} != set(expected):
        fail("Expected exactly the three declared platform archives")
    lines = []
    for name, target in sorted(expected.items()):
        archive = dist / name
        actual = f"{sha256(archive)}  {name}"
        if archive.with_suffix(".zip.sha256").read_text(encoding="utf-8").strip() != actual:
            fail(f"Archive checksum mismatch: {name}")
        inspect_archive(archive, data["version"], target, args.commit)
        lines.append(actual)
    checksums = dist / "SHA256SUMS"
    if checksums.exists():
        fail("SHA256SUMS already exists; refusing to overwrite")
    checksums.write_text("\n".join(lines) + "\n", encoding="utf-8")
    notes = (root / "docs/RELEASE_NOTES.md").read_text(encoding="utf-8").rstrip()
    if notes.splitlines()[:1] != [f"# BotMR Toolpack v{data['version']}"]:
        fail("Release notes must start with the requested version")
    notes += f"\n\nSource commit: `{args.commit}`\n"
    (dist / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")
    print(checksums.read_text(encoding="utf-8"))


def publish(root: Path, args: argparse.Namespace) -> None:
    data = manifest(root)
    verify_commit(root, args.commit)
    workflow_context(args.commit)
    ensure_new_release(data["version"])
    version = data["version"]
    tag = "v" + version
    dist = root / "dist"
    archives = [dist / f"botmr-toolpack-{version}-{target}.zip" for target in TARGETS]
    checksum_lines = []
    for archive, target in zip(archives, TARGETS):
        inspect_archive(archive, version, target, args.commit)
        checksum_lines.append(f"{sha256(archive)}  {archive.name}")
    checksums = dist / "SHA256SUMS"
    if sorted(checksums.read_text(encoding="utf-8").splitlines()) != sorted(checksum_lines):
        fail("Collected checksums do not match the publication assets")
    notes = (dist / "RELEASE_NOTES.md").read_text(encoding="utf-8")
    prefix = f"repos/{REPOSITORY}"
    ensure_main_head(args.commit)
    github("POST", f"{prefix}/git/refs", {"ref": f"refs/tags/{tag}", "sha": args.commit})
    tagged = github("GET", f"{prefix}/git/ref/tags/{tag}")
    if not isinstance(tagged, dict) or tagged.get("object", {}).get("sha") != args.commit:
        fail("Created tag did not resolve to the tested source commit")
    release = github("POST", f"{prefix}/releases", {
        "tag_name": tag, "target_commitish": args.commit,
        "name": f"BotMR Toolpack {tag}", "body": notes,
        "draft": True, "prerelease": True, "make_latest": "false",
    })
    if not isinstance(release, dict) or release.get("draft") is not True or release.get("prerelease") is not True:
        fail("Expected a draft prerelease before uploading assets")
    release_id = release["id"]
    assets = archives + [checksums]
    run(["gh", "release", "upload", tag, *[str(path) for path in assets], "--repo", REPOSITORY])
    remote_assets = github("GET", f"{prefix}/releases/{release_id}/assets?per_page=100")
    if not isinstance(remote_assets, list) or {item["name"] for item in remote_assets} != {path.name for path in assets}:
        fail("Draft release assets differ from the expected files")
    expected_hashes = {path.name: sha256(path) for path in assets}
    with tempfile.TemporaryDirectory(prefix="toolpack-release-verify-") as temporary:
        for asset in remote_assets:
            destination = Path(temporary) / asset["name"]
            with destination.open("xb") as output:
                result = subprocess.run([
                    "gh", "api", "-H", "Accept: application/octet-stream",
                    f"{prefix}/releases/assets/{asset['id']}",
                ], stdout=output, stderr=subprocess.PIPE, check=False)
            if result.returncode or sha256(destination) != expected_hashes[asset["name"]]:
                fail(f"Uploaded asset verification failed: {asset['name']}; release remains a draft")
    published = github("PATCH", f"{prefix}/releases/{release_id}", {
        "draft": False, "prerelease": True, "make_latest": "false",
    })
    if not isinstance(published, dict) or published.get("draft") is not False or published.get("prerelease") is not True:
        fail("Release publication did not return the expected prerelease state")
    print(published["html_url"])
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with Path(summary).open("a", encoding="utf-8") as stream:
            stream.write(f"## Published prerelease\n\n{published['html_url']}\n\nSource: `{args.commit}`\n")


def check_package(root: Path, _args: argparse.Namespace) -> None:
    names = set(run(["cargo", "package", "--locked", "--list"], cwd=root).splitlines())
    required = {
        "Cargo.toml", "Cargo.lock", "README.md", "LICENSE", "NOTICE",
        "CONTRIBUTING.md", "SECURITY.md", "src/main.rs", "src/lib.rs",
        "docs/INSTALL.md", "docs/FIRST_USERS.md", "examples/github-demo.json",
        "scripts/mcp_smoke.py", "scripts/measure_mcp_fixture.py", "scripts/triage_benchmark.py",
        "scripts/github_benchmark.py", "scripts/local_smoke.py", "scripts/local_benchmark.py",
        "scripts/agent_benchmark.py",
        "src/local.rs", "src/local_mcp.rs",
        "docs/site/index.html", "docs/site/guide.js", "docs/evidence/triage.json",
        "docs/GITHUB_BENCHMARK.md", "docs/evidence/github-tools.json",
        "docs/LOCAL.md", "docs/evidence/local-tools.json",
        "docs/AGENT_BENCHMARK.md", "docs/evidence/agent-benchmark.json",
        "src/github/comments.rs", "src/github/search.rs", "src/github/pulls.rs",
        "src/github/checks.rs", "src/github/commits.rs",
        "examples/issues.raw.json", "examples/issues.policy.json",
    }
    if not required.issubset(names):
        fail(f"Cargo package omits required source/docs: {sorted(required - names)}")
    # The offline guide embeds the replay series so it can run from a ZIP.
    # Fail CI if the published numbers drift from the checked-in report.
    guide = (root / "docs/site/index.html").read_text(encoding="utf-8")
    script = (root / "docs/site/guide.js").read_text(encoding="utf-8")
    report = json.loads((root / "docs/evidence/triage.json").read_text(encoding="utf-8"))
    curve = re.search(r"const cumulativeTokens\s*=\s*(\[[0-9,\s]+\])", script)
    if not curve or json.loads(curve[1]) != report["cumulative_detail_tokens_from_zero"]:
        fail("The offline slider differs from the triage replay")
    for view, result in report["results"].items():
        if f'id="{view}" data-tokens="{result["list_tokens"]}"' not in guide:
            fail(f"Missing or stale guide data for {view}")
    version = manifest(root)["version"]
    if f">v{version}<" not in guide or f"botmr-toolpack-{version}-" not in guide:
        fail("The offline guide must reference the requested version")
    print("Verified package contents, usage guide version and recorded triage data")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check-package")
    for name in ("gate", "package", "smoke", "assemble", "publish"):
        command = commands.add_parser(name)
        command.add_argument("--commit", required=True)
        if name == "gate":
            command.add_argument("--output")
        if name in ("package", "smoke"):
            command.add_argument("--target", choices=TARGETS, required=True)
        if name == "package":
            command.add_argument("--binary", required=True)
        if name == "smoke":
            command.add_argument("--archive", required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    handlers = {"gate": gate, "package": package, "smoke": smoke,
                "assemble": assemble, "publish": publish, "check-package": check_package}
    try:
        handlers[args.command](root, args)
    except (RuntimeError, OSError, ValueError, KeyError, zipfile.BadZipFile) as error:
        print(f"Release stopped: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    main()
