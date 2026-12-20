#!/usr/bin/env python3
"""Offline tests of publication guards; no GitHub calls or releases are made."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.dont_write_bytecode = True
import release


VERSION = "0.2.0-beta.1"
COMMIT = "a" * 40


class ReleaseGuards(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="toolpack-release-tests-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.request = {"schema": 1, "version": VERSION, "prerelease": True,
                        "publish": True, "source": "triggering_commit"}
        self.write_manifest()
        (self.root / "docs").mkdir()
        (self.root / "docs/RELEASE_NOTES.md").write_text(
            f"# BotMR Toolpack v{VERSION}\n\nTest release notes.\n", encoding="utf-8"
        )
        (self.root / "Cargo.toml").write_text(
            f'[package]\nname = "botmr-toolpack"\nversion = "{VERSION}"\n', encoding="utf-8"
        )

    def write_manifest(self):
        (self.root / "release-manifest.json").write_text(json.dumps(self.request), encoding="utf-8")

    def make_archives(self):
        dist = self.root / "dist"
        dist.mkdir()
        for target, executable in release.TARGETS.items():
            stem = f"botmr-toolpack-{VERSION}-{target}"
            binary = f"synthetic test executable: {target}".encode()
            info = {"version": VERSION, "target": target, "source_commit": COMMIT,
                    "repository": release.REPOSITORY, "binary_sha256": hashlib.sha256(binary).hexdigest()}
            path = dist / f"{stem}.zip"
            with zipfile.ZipFile(path, "x") as archive:
                archive.writestr(f"{stem}/{executable}", binary)
                for name in release.REQUIRED_FILES:
                    content = (self.root / name).read_bytes() if (self.root / name).exists() else b"synthetic source"
                    archive.writestr(f"{stem}/{name}", content)
                archive.writestr(f"{stem}/BUILD_INFO.json", json.dumps(info))
            path.with_suffix(".zip.sha256").write_text(
                f"{release.sha256(path)}  {path.name}\n", encoding="utf-8"
            )
        with patch.object(release, "verify_commit"):
            release.assemble(self.root, argparse.Namespace(commit=COMMIT))
        return dist

    def test_release_notes_match_the_manifest(self):
        (self.root / "docs/RELEASE_NOTES.md").write_text("# Stale notes", encoding="utf-8")
        with self.assertRaisesRegex(RuntimeError, "Release notes"):
            self.make_archives()

    def test_manifest_requires_explicit_prerelease_and_exact_cargo_version(self):
        self.assertEqual(release.manifest(self.root)["version"], VERSION)
        for field, value in [("publish", False), ("prerelease", 1), ("source", "main"),
                             ("version", "0.2.0"), ("version", "0.2.0-alpha.2")]:
            with self.subTest(field=field, value=value):
                original = self.request[field]
                self.request[field] = value
                self.write_manifest()
                with self.assertRaises(RuntimeError):
                    release.manifest(self.root)
                self.request[field] = original
        self.write_manifest()

    def test_stable_and_unknown_channels_rejected_even_if_cargo_matches(self):
        for version in ["0.2.0", "0.2.0-rc.1", "0.2.0-beta", "0.2.0-beta.1+build"]:
            self.request["version"] = version
            self.write_manifest()
            (self.root / "Cargo.toml").write_text(
                f'[package]\nname = "botmr-toolpack"\nversion = "{version}"\n', encoding="utf-8"
            )
            with self.assertRaisesRegex(RuntimeError, "explicit X.Y.Z"):
                release.manifest(self.root)

    def test_publication_context_requires_main_push_and_matching_source(self):
        event = self.root / "event.json"
        event.write_text(json.dumps({"after": COMMIT, "deleted": False}), encoding="utf-8")
        environment = {
            "GITHUB_ACTIONS": "true", "GITHUB_EVENT_NAME": "push",
            "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": COMMIT,
            "GITHUB_REPOSITORY": release.REPOSITORY, "GITHUB_EVENT_PATH": str(event),
        }
        with patch.dict(os.environ, environment, clear=True):
            release.workflow_context(COMMIT)
            for key, value in [("GITHUB_EVENT_NAME", "workflow_dispatch"),
                               ("GITHUB_REF", "refs/heads/feature"),
                               ("GITHUB_SHA", "b" * 40),
                               ("GITHUB_REPOSITORY", "someone/another-repo")]:
                with self.subTest(key=key), patch.dict(os.environ, {key: value}):
                    with self.assertRaises(RuntimeError):
                        release.workflow_context(COMMIT)

    def test_existing_tag_stops_before_any_mutation(self):
        calls = []

        def github(method, endpoint, payload=None, **kwargs):
            calls.append((method, endpoint))
            return {"object": {"sha": COMMIT}}

        with patch.object(release, "verify_commit"), patch.object(release, "workflow_context"), \
                patch.object(release, "github", side_effect=github):
            with self.assertRaisesRegex(RuntimeError, "already exists"):
                release.publish(self.root, argparse.Namespace(commit=COMMIT))
        self.assertEqual([method for method, _ in calls], ["GET"])

    def test_advanced_main_stops_publication_before_tag_or_release(self):
        self.make_archives()
        calls = []

        def github(method, endpoint, payload=None, **kwargs):
            calls.append((method, endpoint))
            if method == "GET" and endpoint.endswith("/git/ref/heads/main"):
                return {"object": {"sha": "b" * 40}}
            if method == "GET" and ("/git/ref/tags/" in endpoint or "/releases/tags/" in endpoint):
                return None
            self.fail(f"Unexpected mutation or API operation: {method} {endpoint}")

        with patch.object(release, "verify_commit"), patch.object(release, "workflow_context"), \
                patch.object(release, "github", side_effect=github):
            with self.assertRaisesRegex(RuntimeError, "Remote main advanced"):
                release.publish(self.root, argparse.Namespace(commit=COMMIT))
        self.assertTrue(any(endpoint.endswith("/git/ref/heads/main") for _, endpoint in calls))
        self.assertTrue(all(method == "GET" for method, _ in calls))

    def test_api_error_diagnostics_exclude_secrets_headers_and_other_body_fields(self):
        secret = "TEST_SECRET_NEVER_LOG_THIS_VALUE"
        body = {
            "message": f"Resource not accessible by integration. Bearer {secret} ghp_EXAMPLE_SECRET_VALUE\n" + "x" * 500,
            "documentation_url": "https://docs.github.com/rest/git/refs?unsafe=value#create-a-reference",
            "private_payload": "NEVER_LOG_OTHER_FIELDS",
        }
        response = SimpleNamespace(
            returncode=1,
            stdout="HTTP/2.0 403 Forbidden\nX-Private: NEVER_LOG_HEADERS\n\n" + json.dumps(body),
            stderr="NEVER_LOG_STDERR",
        )
        with patch.dict(os.environ, {"GH_TOKEN": secret}), \
                patch.object(release.subprocess, "run", return_value=response):
            with self.assertRaises(RuntimeError) as caught:
                release.github("POST", "repos/example/project/git/refs", {"sha": COMMIT})
        text = str(caught.exception)
        self.assertIn("Resource not accessible by integration", text)
        self.assertIn("https://docs.github.com/rest/git/refs#create-a-reference", text)
        for excluded in (secret, "ghp_EXAMPLE_SECRET_VALUE", "NEVER_LOG_OTHER_FIELDS", "NEVER_LOG_HEADERS", "NEVER_LOG_STDERR", "unsafe=value"):
            self.assertNotIn(excluded, text)
        self.assertLess(len(text), 600)
        body["documentation_url"] = "https://untrusted.invalid/private?token=value"
        detail = release.safe_github_error_detail("HTTP/2.0 403 Forbidden\n\n" + json.dumps(body))
        self.assertNotIn("untrusted.invalid", detail)

    def test_archives_bind_source_commit(self):
        dist = self.make_archives()
        target = next(iter(release.TARGETS))
        archive = dist / f"botmr-toolpack-{VERSION}-{target}.zip"
        with self.assertRaisesRegex(RuntimeError, "metadata"):
            release.inspect_archive(archive, VERSION, target, "b" * 40)

    def test_archive_traversal_is_rejected_before_extraction(self):
        dist = self.make_archives()
        target = next(iter(release.TARGETS))
        archive = dist / f"botmr-toolpack-{VERSION}-{target}.zip"
        with zipfile.ZipFile(archive, "a") as stream:
            stream.writestr("../outside.txt", "must never be extracted")
        with self.assertRaisesRegex(RuntimeError, "outside"):
            release.inspect_archive(archive, VERSION, target, COMMIT)

    def exercise_publication(self, corrupt_download):
        dist = self.make_archives()
        assets = [*sorted(dist.glob("*.zip")), dist / "SHA256SUMS"]
        remote_assets = [{"id": index + 1, "name": path.name} for index, path in enumerate(assets)]
        mutations = []
        tag_created = False

        def github(method, endpoint, payload=None, **kwargs):
            nonlocal tag_created
            if method == "GET" and endpoint.endswith("/git/ref/heads/main"):
                return {"object": {"sha": COMMIT}}
            if method == "GET" and "/git/ref/tags/" in endpoint:
                return {"object": {"sha": COMMIT}} if tag_created else None
            if method == "GET" and "/releases/tags/" in endpoint:
                return None
            if method == "POST" and endpoint.endswith("/git/refs"):
                mutations.append((method, payload))
                self.assertEqual(payload["sha"], COMMIT)
                tag_created = True
                return {"object": {"sha": COMMIT}}
            if method == "POST" and endpoint.endswith("/releases"):
                mutations.append((method, payload))
                self.assertIs(payload["draft"], True)
                self.assertIs(payload["prerelease"], True)
                return {"id": 99, "draft": True, "prerelease": True}
            if method == "GET" and endpoint.endswith("/releases/99/assets?per_page=100"):
                return remote_assets
            if method == "PATCH" and endpoint.endswith("/releases/99"):
                mutations.append((method, payload))
                return {"draft": False, "prerelease": True, "html_url": "https://example.invalid/release"}
            self.fail(f"Unexpected API operation: {method} {endpoint}")

        def download(command, **kwargs):
            asset_id = int(command[-1].rsplit("/", 1)[1])
            content = assets[asset_id - 1].read_bytes()
            if corrupt_download and asset_id == 1:
                content += b"corruption"
            kwargs["stdout"].write(content)
            return SimpleNamespace(returncode=0, stderr=b"")

        with patch.object(release, "verify_commit"), patch.object(release, "workflow_context"), \
                patch.object(release, "github", side_effect=github), \
                patch.object(release, "run", return_value=""), \
                patch.object(release.subprocess, "run", side_effect=download), \
                patch.dict(os.environ, {}, clear=True):
            if corrupt_download:
                with self.assertRaisesRegex(RuntimeError, "remains a draft"):
                    release.publish(self.root, argparse.Namespace(commit=COMMIT))
            else:
                release.publish(self.root, argparse.Namespace(commit=COMMIT))
        return mutations

    def test_corrupt_uploaded_asset_keeps_release_in_draft(self):
        operations = self.exercise_publication(corrupt_download=True)
        self.assertEqual([method for method, _ in operations], ["POST", "POST"])

    def test_success_publishes_only_after_draft_downloads_match(self):
        operations = self.exercise_publication(corrupt_download=False)
        self.assertEqual([method for method, _ in operations], ["POST", "POST", "PATCH"])
        self.assertEqual(operations[-1][1], {"draft": False, "prerelease": True, "make_latest": "false"})


if __name__ == "__main__":
    unittest.main()
