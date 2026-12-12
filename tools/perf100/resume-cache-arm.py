"""Resume a disposable cache copy additively, verifying every source and copy.

Existing mismatching files are preserved in a separate evidence directory before
replacement, only with --preserve-incomplete. The immutable seed is read only.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import shutil
import sys
import threading

sys.path.insert(0, str(Path(__file__).parent))
from preserve import sha


def inventory(root: Path) -> dict[str, Path]:
    if root.is_symlink() or root.is_junction():
        raise ValueError("Cache roots must not be links")
    result = {}
    for path in root.rglob("*"):
        if path.is_symlink() or path.is_junction():
            raise ValueError("Cache copies must not retain linked paths")
        if path.is_file():
            result[path.relative_to(root).as_posix()] = path
    return result


def resume(seed: Path, arm: Path, evidence: Path, preserve_incomplete: bool = False) -> dict:
    seed, arm, evidence = [path.resolve() for path in (seed, arm, evidence)]
    for a, b in [(seed, arm), (seed, evidence), (arm, evidence)]:
        if a == b or a.is_relative_to(b) or b.is_relative_to(a):
            raise ValueError("Cache seed, disposable copy, and evidence must not overlap")
    if not seed.is_dir():
        raise NotADirectoryError(seed)
    if evidence.exists():
        raise FileExistsError("Existing cache verification evidence is preserved")
    originals = inventory(seed)
    if not originals:
        raise ValueError("Cache seed is empty")
    arm.mkdir(parents=True, exist_ok=True)
    existing = inventory(arm)
    if existing.keys() - originals.keys():
        raise ValueError("Disposable arm contains additional files; preserve it and select an unused arm")
    evidence.mkdir(parents=True)
    lock = threading.Lock()
    counts = dict(verified=0, copied=0, preserved_incomplete=0)
    def copy_one(relative: str) -> dict:
        source, destination = originals[relative], arm / relative
        before = (source.stat().st_size, source.stat().st_mtime_ns)
        expected = sha(source)
        action = "verified-existing"
        previous = None
        if destination.exists() and (destination.stat().st_size != before[0] or sha(destination) != expected):
            if not preserve_incomplete:
                raise ValueError("Existing copied cache bytes differ; preserve before resuming: " + relative)
            previous = dict(bytes=destination.stat().st_size, sha256=sha(destination))
            retained = evidence / "incomplete" / relative
            retained.parent.mkdir(parents=True, exist_ok=True)
            os.rename(destination, retained)
            previous["preserved_at"] = str(retained)
            with lock:
                counts["preserved_incomplete"] += 1
        if not destination.exists():
            destination.parent.mkdir(parents=True, exist_ok=True)
            with source.open("rb") as incoming, destination.open("xb") as outgoing:
                shutil.copyfileobj(incoming, outgoing, length=1024 * 1024)
            shutil.copystat(source, destination)
            action = "copied-missing"
            with lock:
                counts["copied"] += 1
        if before != (source.stat().st_size, source.stat().st_mtime_ns) or destination.stat().st_size != before[0] or sha(destination) != expected:
            raise ValueError("Cache seed or disposable copy changed during verification: " + relative)
        with lock:
            counts["verified"] += 1
            if counts["verified"] % 10000 == 0:
                print(json.dumps(dict(progress=counts.copy(), total=len(originals))), flush=True)
        return dict(path=relative, bytes=before[0], sha256=expected, action=action, previous=previous)
    files = []
    with (evidence / "files.jsonl").open("x", encoding="utf-8") as stream:
        with ThreadPoolExecutor(max_workers=4) as workers:
            paths = sorted(originals)
            for start in range(0, len(paths), 128):
                for row in workers.map(copy_one, paths[start:start + 128]):
                    stream.write(json.dumps(row) + "\n")
                    files.append(row)
                stream.flush()
    if inventory(seed).keys() != originals.keys() or inventory(arm).keys() != originals.keys():
        raise ValueError("Cache inventory changed during complete verification")
    result = dict(status="TESTED", seed=str(seed), arm=str(arm), files=len(files),
        bytes=sum(row["bytes"] for row in files), **counts,
        verification="Every seed file and disposable copy matched SHA-256; original seed opened read-only",
        files_manifest_sha256=sha(evidence / "files.jsonl"), finished_utc=datetime.now(timezone.utc).isoformat())
    with (evidence / "result.json").open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["seed", "arm", "evidence"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--preserve-incomplete", action="store_true")
    args = parser.parse_args()
    print(json.dumps(resume(args.seed, args.arm, args.evidence, args.preserve_incomplete), indent=2))
