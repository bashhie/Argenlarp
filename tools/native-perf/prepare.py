"""Reproduce the experimental runtime in a NEW worktree without editing the reference.

The upstream pin, unchanged ArgenLARP integration, and ordered performance
patches remain separately reviewable commits. No build, cache or user-data
directory is removed, and no release package is produced.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PIN = "901ec6ca149c3440dbd732abfc98f64d00438ffe"
INTEGRATION = ROOT / "argenlarp-integration/f10-integration/argenlarp-runtime.patch"
SERIES = ROOT / "argenlarp-integration/performance/series.json"


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git(directory: Path, *arguments: str) -> str:
    return subprocess.check_output(["git", "-C", str(directory), *arguments], encoding="utf-8").strip()


def prepare(reference: Path, destination: Path, series_path: Path = SERIES) -> dict:
    reference, destination = reference.resolve(), destination.resolve()
    if destination.exists():
        raise ValueError("Destination already exists; previous work is never overwritten")
    if destination.is_relative_to(reference) or destination == reference:
        raise ValueError("Choose a worktree separate from the pristine reference")
    if git(reference, "rev-parse", "HEAD") != PIN:
        raise ValueError("Reference must be detached at the required VODKA v0.5.4 pin")
    before = git(reference, "status", "--porcelain=v1", "--untracked-files=all")
    if before:
        raise ValueError("Reference contains changes; preserve it and choose a clean reference")
    series_path = series_path.resolve()
    record = json.loads(series_path.read_text(encoding="utf-8"))
    if record["upstream_commit"] != PIN or sha(INTEGRATION) != record["base_integration_patch_sha256"]:
        raise ValueError("Base provenance differs from the reviewed performance series")
    patches = []
    for entry in record["patches"]:
        path = (series_path.parent / entry["file"]).resolve()
        if path.parent != series_path.parent or sha(path) != entry["sha256"]:
            raise ValueError("Performance patch path or digest differs")
        patches.append(path)
    # Preflight object availability before creating the destination. The pristine
    # reference's files and selected commit are never checked out or rewritten.
    git(reference, "cat-file", "-e", PIN + "^{commit}")
    git(reference, "worktree", "add", "--detach", str(destination), PIN)
    commits = []
    for label, patch in [("baseline: reproduce pinned ArgenLARP F10 integration", INTEGRATION),
                         *[(p.stem.split("-", 1)[1].replace("-", " "), p) for p in patches]]:
        git(destination, "apply", "--check", str(patch))
        git(destination, "apply", "--index", str(patch))
        git(destination, "commit", "-m", label)
        commits.append({"patch": patch.name, "sha256": sha(patch), "commit": git(destination, "rev-parse", "HEAD")})
    if git(destination, "status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("Reproduced runtime has unexpected source changes")
    tree = git(destination, "rev-parse", "HEAD^{tree}")
    if tree != record["source_tree"]:
        raise ValueError("Reproduced source tree differs from the reviewed experiment")
    if git(reference, "rev-parse", "HEAD") != PIN or git(reference, "status", "--porcelain=v1", "--untracked-files=all") != before:
        raise ValueError("Reference changed during reproduction; investigate before building")
    return {"schema": "argenlarp-performance-reproduction@1", "worktree": str(destination),
            "upstream_commit": PIN, "source_tree": tree, "commits": commits, "status": "TESTED",
            "gameplay_status": "BLOCKED pending validation"}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--record", type=Path, required=True)
    parser.add_argument("--series", type=Path, default=SERIES)
    args = parser.parse_args()
    if args.record.exists():
        raise ValueError("Reproduction record exists; previous evidence is retained")
    result = prepare(args.reference, args.destination, args.series)
    with args.record.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps(result, indent=2))
