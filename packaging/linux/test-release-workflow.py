#!/usr/bin/env python3
"""Offline regression scenarios for the real release scripts; no GitHub writes."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
VERSION = "0.1.0"
ARCH_FORMATS = {
    "x86_64": ("deb", "rpm", "tar.gz", "pkg.tar.zst", "AppImage", "AppImage.zsync", "flatpak"),
    "aarch64": ("deb", "rpm", "tar.gz", "pkg.tar.zst", "AppImage", "AppImage.zsync", "flatpak"),
    "riscv64": ("deb", "rpm", "tar.gz"),
}
MOCK_GH = """#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
mode = os.environ['MODE']
log = Path(os.environ['CALLS'])
with log.open('a') as f: print('gh', *args, file=f)
path = next(a for a in args if a.startswith('repos/'))
draft = dict(id=42, tag_name='v0.1.0', target_commitish='abc', name='INCOMPLETE - DrawCraft 0.1.0', draft=True)
if '/git/ref/heads/release' in path:
    print('old' if mode == 'stale' or (mode == 'stale-after-upload' and 'curl ' in log.read_text()) else 'abc')
elif '/tags?' in path:
    if mode == 'tag-api-error': sys.exit(1)
    print(json.dumps([[], [], [{'name':'v0.1.0'}]] if mode == 'existing-tag' else [[]]))
elif '/releases?' in path:
    if mode == 'release-api-error': sys.exit(1)
    pages = {
        'existing-release': [[], [], [{'tag_name':'v0.1.0'}]],
        'untagged-draft': [[{'tag_name':None, 'draft':True}]],
        'untagged-plus-existing': [[{'tag_name':None, 'draft':True}], [], [{'tag_name':'v0.1.0'}]],
        'null-published': [[{'tag_name':None, 'draft':False}]],
        'missing-tag': [[{'draft':True}]],
    }
    print('null' if mode == 'bad-list' else json.dumps(pages.get(mode, [[]])))
elif 'POST' in args:
    if mode == 'create-fail': sys.exit(1)
    if mode == 'wrong-draft': draft['target_commitish'] = 'wrong'
    print(json.dumps(draft))
elif 'PATCH' in args:
    if mode == 'patch-fail': sys.exit(1)
    print('https://example.invalid/draft/42')
elif path.endswith('/releases/42'):
    if mode == 'published-during-upload': draft['draft'] = False
    print(json.dumps(draft))
else:
    sys.exit(99)
"""
MOCK_CURL = """#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
mode = os.environ['MODE']
url = args[-1]
asset = Path(args[args.index('--data-binary')+1][1:])
log = Path(os.environ['CALLS'])
with log.open('a') as f: print('curl', url, file=f)
assert '/releases/42/assets?name=' in url
if mode == 'partial-upload' and log.read_text().count('curl ') == 4:
    sys.exit(22)
print(json.dumps(dict(name=asset.name, size=asset.stat().st_size, state='starter' if mode == 'bad-upload-response' else 'uploaded')))
"""


class ReleaseWorkflowTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="drawcraft-release-test-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.release = self.root / "release"
        self.release.mkdir()
        # Exercise the actual scripts and Cargo-version parsing without a checkout.
        scripts = self.root / "packaging/linux"
        scripts.mkdir(parents=True)
        for name in ("release-assets.sh", "prepare-release.sh"):
            shutil.copy(ROOT / "packaging/linux" / name, scripts / name)
        (self.root / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "0.1.0"\n', encoding="utf-8"
        )
        for arch, formats in ARCH_FORMATS.items():
            names = []
            for fmt in formats:
                path = self.release / f"drawcraft-{VERSION}-linux-{arch}.{fmt}"
                path.write_bytes(path.name.encode())
                names.append(path)
            def manifest(name, files):
                (self.release / name).write_text(
                    "\n".join(
                        f"{hashlib.sha256(p.read_bytes()).hexdigest()}  ./{p.name}" for p in files
                    ) + "\n", encoding="utf-8"
                )
            manifest(f"SHA256SUMS-linux-{arch}.txt", [p for p in names if p.suffix != ".flatpak"])
            if arch != "riscv64":
                manifest(f"SHA256SUMS-flatpak-{arch}.txt", [p for p in names if p.suffix == ".flatpak"])
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for name, script in (("gh", MOCK_GH), ("curl", MOCK_CURL)):
            path = self.bin / name
            path.write_text(script, encoding="utf-8")
            path.chmod(0o755)
        self.log = self.root / "calls"

    def collect(self, ok=True):
        result = subprocess.run(
            ["bash", "packaging/linux/release-assets.sh", "collect", VERSION, "release"],
            cwd=self.root, capture_output=True, text=True
        )
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)

    def prepare(self, mode, *, ok, create=False, patch=False, uploads=None):
        self.log.write_text("", encoding="utf-8")
        env = {**os.environ, "PATH": f"{self.bin}:{os.environ['PATH']}",
               "GH_TOKEN": "offline-fixture", "GITHUB_REPOSITORY": "fake/drawcraft",
               "GITHUB_SHA": "abc", "MODE": mode, "CALLS": str(self.log)}
        result = subprocess.run(
            ["bash", "packaging/linux/prepare-release.sh"], cwd=self.root,
            env=env, capture_output=True, text=True
        )
        calls = self.log.read_text()
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        self.assertEqual("--method POST" in calls, create, calls)
        self.assertEqual("--method PATCH" in calls, patch, calls)
        if uploads is not None:
            self.assertEqual(calls.count("curl "), uploads, calls)
        if create:
            self.assertIn("INCOMPLETE - DrawCraft 0.1.0", calls)
            self.assertIn("draft=true", calls)
        if patch:
            self.assertIn("PATCH repos/fake/drawcraft/releases/42", calls)
        self.assertNotIn("draft=false", calls)

    def test_happy_path(self):
        self.collect()
        self.prepare("normal", ok=True, create=True, patch=True, uploads=18)

    def test_unrelated_untagged_draft_does_not_block(self):
        self.collect()
        self.prepare("untagged-draft", ok=True, create=True, patch=True, uploads=18)

    def test_collection_rejects_bad_sets(self):
        rogue = self.release / f"drawcraft-{VERSION}-linux-x86_64-rogue.deb"
        rogue.write_bytes(b"unexpected")
        self.collect(ok=False)
        rogue.unlink()
        path = next(self.release.glob("*.rpm"))
        content = path.read_bytes()
        path.unlink()
        self.collect(ok=False)
        path.write_bytes(b"")
        self.collect(ok=False)
        path.unlink()
        target = self.root / "outside.rpm"
        target.write_bytes(content)
        path.symlink_to(target)
        self.collect(ok=False)
        path.unlink()
        path.write_bytes(content)
        manifest = self.release / "SHA256SUMS-linux-riscv64.txt"
        lines = manifest.read_text().splitlines()
        manifest.write_text("\n".join(lines[:-1]) + "\n")
        self.collect(ok=False)

    def test_post_collection_corruption_and_extra(self):
        self.collect()
        path = next(self.release.glob("*.rpm"))
        original = path.read_bytes()
        path.write_bytes(b"changed")
        self.prepare("normal", ok=False, uploads=0)
        path.write_bytes(original)
        (self.release / f"drawcraft-{VERSION}-linux-x86_64-rogue.deb").write_bytes(b"rogue")
        self.prepare("normal", ok=False, uploads=0)

    def test_api_fail_closed(self):
        self.collect()
        for mode in ("tag-api-error", "release-api-error", "bad-list", "existing-tag", "existing-release",
                     "untagged-plus-existing", "null-published", "missing-tag"):
            with self.subTest(mode=mode):
                self.prepare(mode, ok=False, uploads=0)

    def test_upload_and_finalize_failures(self):
        self.collect()
        for mode, uploads in (("create-fail", 0), ("wrong-draft", 0), ("partial-upload", 4),
                              ("bad-upload-response", 1), ("stale-after-upload", 18),
                              ("published-during-upload", 18)):
            with self.subTest(mode=mode):
                self.prepare(mode, ok=False, create=True, uploads=uploads)
        self.prepare("patch-fail", ok=False, create=True, patch=True, uploads=18)

    def test_initial_stale_build(self):
        self.collect()
        self.prepare("stale", ok=True, uploads=0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
