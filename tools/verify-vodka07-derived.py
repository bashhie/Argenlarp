"""Verify a VODKA 0.7.0-derived tree against the pinned clean reference."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"
REMOTE = "https://github.com/skuza-oss/vodka"


def git(root: Path, *args: str) -> str:
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()


def sha(data: bytes) -> str:
    return hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()


def verify(reference: Path, derived: Path, provenance_path: Path, patch_path: Path) -> dict:
    reference, derived = reference.resolve(), derived.resolve()
    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    if provenance["upstream_commit"] != PIN or provenance["upstream_version"] != "0.7.0":
        raise ValueError("Provenance is not pinned to VODKA v0.7.0")
    if git(reference, "remote", "get-url", "origin").removesuffix(".git") != REMOTE:
        raise ValueError("Reference remote is not the official VODKA repository")
    if git(reference, "rev-parse", "HEAD") != PIN or git(reference, "status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("Official reference must be clean at the release pin")
    if sha(patch_path.read_bytes()) != provenance["patch_sha256"]:
        raise ValueError("Integration patch does not match its provenance hash")
    if git(derived, "rev-parse", "HEAD") != PIN:
        raise ValueError("Derived worktree HEAD differs from the pinned source")

    authorized = set(provenance["files"])
    changed = set(git(derived, "diff", "--name-only").splitlines())
    added = set(git(derived, "ls-files", "--others", "--exclude-standard").splitlines())
    if changed - authorized or added - authorized:
        raise ValueError(f"Unauthorized derived paths: {(changed | added) - authorized}")

    tracked = git(reference, "ls-tree", "-r", "--name-only", PIN).splitlines()
    unchanged = []
    for member in tracked:
        path = derived / member
        if not path.is_file() or path.is_symlink():
            raise ValueError(f"Missing or linked upstream source: {member}")
        expected = provenance["files"].get(member)
        if expected is None:
            same = subprocess.run(
                ["git", "-C", str(derived), "diff", "--quiet", PIN, "--", member], check=False
            )
            if same.returncode != 0:
                raise ValueError(f"Unmodified upstream source differs: {member}")
            unchanged.append(member)
        elif sha(path.read_bytes()) != expected:
            raise ValueError(f"Authorized source differs from provenance: {member}")

    for member, expected in provenance["files"].items():
        path = derived / member
        if not path.is_file() or path.is_symlink() or sha(path.read_bytes()) != expected:
            raise ValueError(f"Missing or mismatched authorized source: {member}")
    return {
        "status": "TESTED",
        "upstream_tag": "v0.7.0",
        "upstream_commit": PIN,
        "patch_sha256": provenance["patch_sha256"],
        "authorized_sources": len(authorized),
        "unchanged_upstream_sources": len(unchanged),
        "modified_sources": len(changed),
        "added_sources": len(added),
        "worktree": str(derived),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--worktree", type=Path, required=True)
    parser.add_argument("--provenance", type=Path, required=True)
    parser.add_argument("--patch", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(verify(args.reference, args.worktree, args.provenance, args.patch), indent=2))
