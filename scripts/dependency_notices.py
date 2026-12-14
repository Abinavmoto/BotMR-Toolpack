#!/usr/bin/env python3
"""Refresh or verify notices for every third-party package in Cargo.lock.

Refresh reads `cargo metadata --locked --format-version 1` JSON. Public output
contains registry URLs and hashes, never local Cargo cache paths. --check is
offline and does not require Cargo or the metadata file.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import tempfile
import tarfile
import tomllib
import urllib.request


ROOT = Path(__file__).resolve().parent.parent
NOTICE_NAME = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense|authors?|contributors?)(?:[._-]|$)", re.I)
NOTICE_DIRS = {"license", "licenses", "licence", "licences", "third_party_licenses", "third-party-licenses"}
SUPPLEMENTS = {
    ("tiktoken-rs", "0.12.1"): {
        "path": "LICENSE",
        "upstream_commit": "72a5a800651a1cea1ad609292446ba02c80e3bcd",
        "url": "https://raw.githubusercontent.com/zurawiki/tiktoken-rs/72a5a800651a1cea1ad609292446ba02c80e3bcd/LICENSE",
        "sha256": "f7c6ddf9d84fd7b8ad5917e4074d4c05e4c1dfb752a28a0058f06bd0f5e2edcc",
    },
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def locked_packages() -> dict:
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    return {(item["name"], item["version"]): item for item in lock["package"] if item.get("source")}


def published_notices(base: Path, package: dict, lock: dict) -> tuple[dict, str | None]:
    stem = f"{package['name']}-{package['version']}"
    crate = base.parents[2] / "cache" / base.parent.name / f"{stem}.crate"
    if not crate.is_file() or digest(crate.read_bytes()) != lock.get("checksum"):
        raise ValueError(f"Published registry archive is missing or differs from Cargo.lock: {stem}")
    files = {}
    upstream_commit = None
    declared = package.get("license_file")
    with tarfile.open(crate, "r:gz") as archive:
        for member in archive.getmembers():
            name = PurePosixPath(member.name)
            if not name.parts or name.parts[0] != stem or name.is_absolute() or ".." in name.parts:
                raise ValueError(f"Unexpected path in published registry archive: {stem}")
            relative = PurePosixPath(*name.parts[1:])
            if str(relative) == ".cargo_vcs_info.json":
                stream = archive.extractfile(member)
                upstream_commit = json.loads(stream.read()).get("git", {}).get("sha1")
            selected = (
                NOTICE_NAME.match(relative.name)
                or any(part.lower() in NOTICE_DIRS for part in relative.parts[:-1])
                or (declared is not None and str(relative) == declared)
            )
            if selected:
                if not member.isfile():
                    if member.isdir():
                        continue
                    raise ValueError(f"License material must be regular files: {stem} {relative}")
                stream = archive.extractfile(member)
                files[relative.as_posix()] = stream.read()
    if declared and declared not in files:
        raise ValueError(f"Declared license file is unavailable in the published archive: {stem}")
    return files, upstream_commit


def refresh(metadata_path: Path, allow_network: bool) -> None:
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    packages = {(item["name"], item["version"]): item for item in metadata["packages"] if item.get("source")}
    locked = locked_packages()
    if set(packages) != set(locked):
        raise ValueError("Metadata package versions do not match Cargo.lock; regenerate metadata with --locked")
    records = []
    existing_notices = ROOT / "THIRD_PARTY_LICENSES"
    with tempfile.TemporaryDirectory(prefix="toolpack-notices-") as temporary:
        stage = Path(temporary) / "THIRD_PARTY_LICENSES"
        stage.mkdir()
        for key in sorted(packages):
            package = packages[key]
            lock = locked[key]
            base = Path(package["manifest_path"]).resolve().parent
            if package["source"] != lock["source"]:
                raise ValueError(f"Source mismatch for {key[0]} {key[1]}")
            published_files, upstream_commit = published_notices(base, package, lock)
            destination = stage / f"{key[0]}-{key[1]}"
            destination.mkdir()
            sources = []
            for relative, data in sorted(published_files.items()):
                checksum = digest(data)
                output = destination / relative
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(data)
                sources.append({"path": relative, "sha256": checksum, "origin": "published_crate"})
            supplement = SUPPLEMENTS.get(key)
            if supplement and not (destination / supplement["path"]).exists():
                if upstream_commit != supplement["upstream_commit"]:
                    raise ValueError(f"Supplement does not match the published crate's upstream commit: {key}")
                cached = existing_notices / destination.name / supplement["path"]
                if cached.is_file() and digest(cached.read_bytes()) == supplement["sha256"]:
                    data = cached.read_bytes()
                elif allow_network:
                    with urllib.request.urlopen(supplement["url"], timeout=30) as response:
                        data = response.read(1024 * 1024 + 1)
                    if len(data) > 1024 * 1024 or digest(data) != supplement["sha256"]:
                        raise ValueError(f"Supplement download does not match its recorded checksum: {key}")
                else:
                    raise ValueError(f"Verified supplemental license unavailable for {key}; use --allow-network")
                (destination / supplement["path"]).write_bytes(data)
                sources.append({"path": supplement["path"], "sha256": supplement["sha256"],
                                "origin": "exact_upstream_commit", "url": supplement["url"]})
            if not sources:
                raise ValueError(f"No actual license/notice material found for {key[0]} {key[1]}")
            records.append({
                "name": key[0], "version": key[1], "license": package.get("license"),
                "repository": package.get("repository"),
                "registry_source": lock["source"], "registry_checksum": lock.get("checksum"),
                "crate_download": f"https://crates.io/api/v1/crates/{key[0]}/{key[1]}/download",
                "upstream_commit": upstream_commit,
                "included_notice_files": sorted(source["path"] for source in sources),
                "notice_sources": sorted(sources, key=lambda source: source["path"]),
            })
        # All packages have been read and validated before replacing generated output.
        if existing_notices.exists():
            shutil.rmtree(existing_notices)
        shutil.copytree(stage, existing_notices)
        (ROOT / "docs/DEPENDENCIES.json").write_text(json.dumps(records, indent=2) + "\n", encoding="utf-8")
    check()


def check() -> None:
    locked = locked_packages()
    records = json.loads((ROOT / "docs/DEPENDENCIES.json").read_text(encoding="utf-8"))
    indexed = {(record["name"], record["version"]): record for record in records}
    if len(indexed) != len(records) or set(indexed) != set(locked):
        raise ValueError("Bundled notice index must cover every third-party locked package exactly once")
    directories = {f"{name}-{version}" for name, version in locked}
    notice_root = ROOT / "THIRD_PARTY_LICENSES"
    if {path.name for path in notice_root.iterdir()} != directories:
        raise ValueError("Notice directory list differs from the locked package list")
    total = 0
    for key, record in indexed.items():
        if record["registry_source"] != locked[key]["source"] or record["registry_checksum"] != locked[key].get("checksum"):
            raise ValueError(f"Notice registry source/checksum differs from Cargo.lock: {key}")
        base = notice_root / f"{key[0]}-{key[1]}"
        actual = {path.relative_to(base).as_posix() for path in base.rglob("*") if path.is_file()}
        expected = set(record["included_notice_files"])
        if not expected or actual != expected:
            raise ValueError(f"Bundled notice files do not match the index: {key}")
        sources = record["notice_sources"]
        if len(sources) != len(expected) or {source["path"] for source in sources} != expected:
            raise ValueError(f"Notice file provenance is incomplete: {key}")
        for source in sources:
            path = (base / source["path"]).resolve()
            if not path.is_relative_to(base.resolve()) or path.is_symlink() or digest(path.read_bytes()) != source["sha256"]:
                raise ValueError(f"Bundled notice checksum differs from the source record: {key} {source['path']}")
            total += 1
    print(f"Verified {total} actual notice files covering all {len(indexed)} third-party locked packages")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--metadata", type=Path, help="Path to cargo metadata --locked --format-version 1 JSON")
    parser.add_argument("--allow-network", action="store_true", help="Allow retrieval of hash-pinned upstream supplements")
    parser.add_argument("--check", action="store_true", help="Verify the bundled files offline")
    args = parser.parse_args()
    if args.check:
        check()
    elif args.metadata:
        refresh(args.metadata, args.allow_network)
    else:
        parser.error("Provide --check or --metadata PATH")


if __name__ == "__main__":
    main()
