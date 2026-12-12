"""Seal existing baseline copies with content hashes; never replace partial work."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

from preserve import sha


def verify_seed(seed: Path, arm: Path) -> dict:
    def members(root):
        return {p.relative_to(root).as_posix(): p for p in root.rglob("*") if p.is_file()}
    original, clone = members(seed), members(arm)
    if original.keys() != clone.keys():
        raise ValueError(f"Cache inventories differ; preserve both: missing={len(original.keys()-clone.keys())}, extra={len(clone.keys()-original.keys())}")

    def verify(relative):
        source, target = original[relative], clone[relative]
        before = [(p.stat().st_size, p.stat().st_mtime_ns) for p in [source, target]]
        if before[0][0] != before[1][0]:
            raise ValueError(f"Cache lengths differ; preserve both: {relative}")
        expected, actual = sha(source), sha(target)
        after = [(p.stat().st_size, p.stat().st_mtime_ns) for p in [source, target]]
        if before != after or expected != actual:
            raise ValueError(f"Cache bytes differ or changed during verification: {relative}")
        return dict(path=relative, bytes=before[0][0], sha256=actual)

    # Bound I/O concurrency; this is evidence collection outside runtime hot paths.
    with ThreadPoolExecutor(max_workers=2) as workers:
        files = list(workers.map(verify, sorted(original)))
    return dict(seed=str(seed), arm=str(arm), verification="SHA-256 of every source and clone file; stable size and mtime during hash", files=files)


def inventory(root: Path) -> list[dict]:
    return [dict(path=p.relative_to(root).as_posix(), bytes=p.stat().st_size, sha256=sha(p))
            for p in sorted(root.rglob("*")) if p.is_file()]


def seal(args):
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    cache = verify_seed(args.cache_seed.resolve(), args.cache_arm.resolve())
    (output / "cache-seed.json").write_text(json.dumps(cache, indent=2) + "\n", encoding="utf-8")
    runtime = args.runtime.resolve()
    manifest = json.loads((runtime / "runtime-manifest.json").read_text(encoding="utf-8-sig"))
    if manifest["source_commit"] != "40c02bbe6260a382b8d540baf938f7ae5977de45":
        raise ValueError("Reference runtime is not the historical verified source revision")
    if sha(runtime / "argenlarp.exe") != manifest["runtime_sha256"]:
        raise ValueError("Reference executable differs from its source manifest")
    for member in manifest["dependency_manifest"]:
        if sha(runtime / member["path"]) != member["sha256"]:
            raise ValueError("Reference dependency differs: " + member["path"])
    shutil.copytree(runtime, output / "runtime")
    shutil.copytree(args.data.resolve(), output / "data-template")
    shutil.copy2(args.launcher.resolve(), output / "argenlarp-launcher.exe")
    runtime_files, data = inventory(output / "runtime"), inventory(output / "data-template")
    if runtime_files != inventory(runtime) or data != inventory(args.data.resolve()):
        raise ValueError("Reference copy failed its content hash comparison")
    settings = output / "data-template/7952987A/settings.ini"
    if "frame_generation = off" not in settings.read_text(encoding="utf-8-sig"):
        raise ValueError("Native baseline must explicitly disable Frame Generation")
    hardware = subprocess.check_output(["nvidia-smi", "--query-gpu=name,driver_version,memory.total", "--format=csv,noheader"], text=True).strip()
    result = dict(status="TESTED", runtime_commit=manifest["source_commit"], runtime_tree=manifest["source_tree"],
        launcher_commit="067a2e069a9fe11f62e6126341dc0e1a1715ee7d", launcher_sha256=sha(output / "argenlarp-launcher.exe"),
        runtime_sha256=sha(output / "runtime/argenlarp.exe"), runtime_files=runtime_files, data=data,
        settings_sha256=sha(settings), cache_seed_manifest_sha256=sha(output / "cache-seed.json"),
        cache_files=len(cache["files"]), cache_bytes=sum(f["bytes"] for f in cache["files"]),
        gpu=hardware, source_cache=str(args.cache_seed.resolve()), writable_cache=str(args.cache_arm.resolve()),
        profile="series-s-kbm", output_resolution="1920x1080", frame_generation="off",
        workload_status="BLOCKED", workload_reason="Matched fixed scene, launcher plan and native captures remain required",
        build_configuration=dict(profile="release", target="x86_64-pc-windows-msvc", target_cpu="x86-64-v3", lto="fat", codegen_units=1))
    (output / "inputs.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k:v for k,v in result.items() if k not in {"runtime_files", "data"}}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["output", "cache-seed", "cache-arm", "runtime", "launcher", "data"]:
        parser.add_argument("--" + name, required=True, type=Path)
    seal(parser.parse_args())
