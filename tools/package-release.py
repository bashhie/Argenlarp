"""Source inventory helpers and entry point for the VODKA-derived ArgenLARP release.

Binary packaging is centralized in vodka-native.py and requires the exact
argenlarp.exe/F10 build, manifest and launcher. Gameplay status is recorded
separately; an unverified candidate requires an explicit packaging option.
"""
from __future__ import annotations

import hashlib
import importlib.util
import json
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = "2.0.0-rc.1"
UPSTREAM_COMMIT = "901ec6ca149c3440dbd732abfc98f64d00438ffe"
UPSTREAM_TAG = "v0.5.4"


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def relative_safe(path: str) -> bool:
    normalized = path.replace("\\", "/").lower()
    parts = normalized.split("/")
    if any(part in {".git", "target", "node_modules", "dist", "test-results", "artifacts", "__pycache__"} for part in parts):
        return False
    if normalized.startswith(("release/", "runtime/", "caches/", "game/", "evidence/")):
        return False
    if normalized.endswith((".exe", ".dll", ".pdb", ".zip", ".obj", ".lib", ".exp", ".dxil", ".pyc")):
        return False
    if any(part in {".env", ".npmrc", ".pypirc", "credentials", "launcher-config.json"} for part in parts):
        return False
    return not normalized.endswith((".log", ".dmp", ".sqlite", ".sqlite3", ".pem", ".key", ".rpf", ".xvd"))


def source_paths() -> list[Path]:
    result = set()
    listing = subprocess.check_output(["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"], cwd=ROOT)
    for encoded in listing.split(b"\0"):
        if encoded:
            relative = encoded.decode("utf-8")
            file = ROOT / relative
            if relative_safe(relative) and file.is_file() and not file.is_symlink():
                result.add(file)
    reference = ROOT / "upstream/vodka"
    # Current release source is supplied by functional-release.py's exact
    # candidate snapshot. Keep V2 source enumeration usable without requiring
    # an obsolete subcheckout or substituting a different source under its name.
    if not reference.is_dir():
        return sorted(result, key=lambda p: p.relative_to(ROOT).as_posix().lower())
    remote = subprocess.check_output(["git", "remote", "get-url", "origin"], cwd=reference, text=True).strip().removesuffix(".git")
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=reference, text=True).strip()
    tag = subprocess.check_output(["git", "describe", "--tags", "--exact-match", "HEAD"], cwd=reference, text=True).strip()
    dirty = subprocess.check_output(["git", "status", "--porcelain=v1", "--untracked-files=all"], cwd=reference, text=True).strip()
    if remote != "https://github.com/skuza-oss/vodka" or commit != UPSTREAM_COMMIT or tag != UPSTREAM_TAG or dirty:
        raise RuntimeError("the pristine reference must match pinned VODKA v0.5.4")
    for encoded in subprocess.check_output(["git", "ls-files", "-z"], cwd=reference).split(b"\0"):
        if encoded:
            file = reference / encoded.decode("utf-8")
            if file.is_file() and not file.is_symlink() and relative_safe(file.relative_to(ROOT).as_posix()):
                result.add(file)
    return sorted(result, key=lambda p: p.relative_to(ROOT).as_posix().lower())


def sanitized_text(source: Path) -> str:
    text = source.read_text(encoding="utf-8").replace(str(ROOT), "<source-checkout>")
    return re.sub(r"[A-Z]:[\\/]Users[\\/][^\s`'\"\\/]+(?:[\\/][^\s`'\"]*)?", "<local-evidence-path>", text, flags=re.IGNORECASE)


def copy_source_file(source: Path, destination: Path) -> None:
    destination.parent.mkdir(parents=True, exist_ok=True)
    # Preserve executable patch/source inputs byte-for-byte. Only product prose
    # is sanitized; upstream source and patch provenance remain reproducible.
    relative = source.relative_to(ROOT).as_posix()
    if source.suffix.lower() in {".md", ".txt"} and not relative.startswith("upstream/"):
        destination.write_text(sanitized_text(source), encoding="utf-8", newline="\n")
    else:
        shutil.copy2(source, destination)


def make_source(stage: Path):
    folder = stage / "ARGENLARP-SOURCE"
    folder.mkdir()
    manifest = {}
    for source in source_paths():
        relative = source.relative_to(ROOT)
        target = folder / relative
        copy_source_file(source, target)
        manifest[relative.as_posix()] = sha256(target)
    note = folder / "upstream/vodka/ARGENLARP-UPSTREAM-PROVENANCE.txt"
    note.write_text(f"Pristine VODKA source snapshot\nRepository: https://github.com/skuza-oss/vodka.git\nTag: {UPSTREAM_TAG}\nCommit: {UPSTREAM_COMMIT}\nApply argenlarp-integration/f10-integration/argenlarp-runtime.patch in a separate checkout to build runtime/argenlarp.exe.\n", encoding="utf-8")
    manifest[note.relative_to(folder).as_posix()] = sha256(note)
    provenance = {
        "product": "ArgenLARP", "version": VERSION, "upstreamTag": UPSTREAM_TAG, "upstreamCommit": UPSTREAM_COMMIT,
        "sourceCommit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "files": manifest, "fileSizes": {name: (folder / name).stat().st_size for name in manifest},
        "sourceSnapshotSha256": hashlib.sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest(),
        "runtimeExecutable": "runtime/argenlarp.exe", "launcherExecutable": "argenlarp-launcher.exe",
    }
    (folder / "SOURCE-MANIFEST.json").write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8")
    return folder, manifest


def main():
    spec = importlib.util.spec_from_file_location("vodka_native", Path(__file__).with_name("vodka-native.py"))
    native = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(native)
    native.main(default_command="package")


if __name__ == "__main__":
    main()
