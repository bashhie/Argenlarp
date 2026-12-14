"""Copy the verified pair's inputs to NEW directories, without changing originals."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil

from preserve import sha


def tree(root: Path) -> list[dict]:
    return [{"path": file.relative_to(root).as_posix(), "bytes": file.stat().st_size,
             "sha256": sha(file)} for file in sorted(root.rglob("*")) if file.is_file()]


def copy_or_verify(source: Path, destination: Path, resume: bool) -> list[dict]:
    if destination.exists():
        if not resume:
            raise FileExistsError(f"Existing evidence is never overwritten: {destination}")
        expected = tree(source)
        actual = tree(destination)
        if actual != expected:
            raise ValueError(f"Existing partial copy differs; preserve it and choose a new run path: {destination}")
        return actual
    shutil.copytree(source, destination)
    actual = tree(destination)
    if actual != tree(source):
        raise IOError(f"Copied input failed its source-tree hash check: {destination}")
    return actual


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--resume", action="store_true", help="verify identical partial inputs and continue without replacement")
    parser.add_argument("--baseline-runtime", required=True, type=Path, help="Previously verified runtime directory")
    parser.add_argument("--cache-seed", required=True, type=Path, help="Read-only existing cache seed")
    parser.add_argument("--data-template", required=True, type=Path, help="Disposable approved settings/save template")
    parser.add_argument("--baseline-preview", required=True, type=Path, help="Existing matching launcher preview JSON")
    args = parser.parse_args()
    root = args.output.resolve()
    executable = args.baseline_runtime.resolve()
    source_cache = args.cache_seed.resolve()
    source_data = args.data_template.resolve()
    if sha(executable / "argenlarp.exe") != "fed42724945ca940f37fda22c734bb3d2c3ecdcdf91f785797d5258250e72bff":
        raise ValueError("Baseline binary differs from verified 40c02bb")
    if root.exists() and not args.resume:
        raise FileExistsError(f"Evidence directory exists; use a new path or --resume: {root}")
    root.mkdir(parents=True, exist_ok=True)
    runtime = copy_or_verify(executable, root / "baseline-runtime", args.resume)
    data = copy_or_verify(source_data, root / "data-template", args.resume)
    preview = json.loads(args.baseline_preview.resolve().read_text(encoding="utf-8-sig"))
    environment = dict(preview["environment"])
    environment["LARP_CACHE_DIR"] = str(root / "baseline-cache")
    environment["LARP_SHADER_REPLACE"] = str(root / "baseline-runtime/shader-replace")
    environment["LARP_FSR_PATH"] = str(root / "baseline-runtime/fsr")
    preview["environment"] = sorted(environment.items())
    preview_path = root / "baseline-preview.json"
    preview_bytes = (json.dumps(preview, indent=2) + "\n").encode("utf-8")
    if preview_path.exists():
        if not args.resume or preview_path.read_bytes() != preview_bytes:
            raise FileExistsError(f"Existing launch record differs; preserve it: {preview_path}")
    else:
        preview_path.write_bytes(preview_bytes)
    # Keep the immutable original cache as the seed; the run only writes to this
    # verified clone. A later candidate gets a separate clone of the same seed.
    cache = tree(source_cache)
    writable = copy_or_verify(source_cache, root / "baseline-cache", args.resume)
    evidence = root / "evidence"
    evidence.mkdir(exist_ok=True)
    manifest_path = evidence / "cache-seed.json"
    manifest = {"source": str(source_cache), "files": cache}
    manifest_bytes = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    if manifest_path.exists():
        if not args.resume or manifest_path.read_bytes() != manifest_bytes:
            raise FileExistsError(f"Existing cache seed differs; preserve it: {manifest_path}")
    else:
        manifest_path.write_bytes(manifest_bytes)
    inputs_path = evidence / "inputs.json"
    inputs = {"runtime": runtime, "data": data}
    if inputs_path.exists():
        if not args.resume or json.loads(inputs_path.read_text(encoding="utf-8")) != inputs:
            raise FileExistsError(f"Existing input manifest differs; preserve it: {inputs_path}")
    else:
        inputs_path.write_text(json.dumps(inputs, indent=2) + "\n", encoding="utf-8")
    result = {"runtime_sha256": sha(root / "baseline-runtime/argenlarp.exe"),
              "settings_sha256": sha(root / "data-template/7952987A/settings.ini"),
              "cache_files": len(cache), "cache_bytes": sum(f["bytes"] for f in cache),
              "source_cache_preserved": str(source_cache),
              "runtime_manifest_sha256": hashlib.sha256(json.dumps(runtime, sort_keys=True).encode()).hexdigest(),
              "data_manifest_sha256": hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest(),
              "cache_seed_manifest_sha256": hashlib.sha256(manifest_bytes).hexdigest(),
              "writable_cache_seed_matches": writable == cache}
    result_path = evidence / "baseline-staging.json"
    result_bytes = (json.dumps(result, indent=2) + "\n").encode("utf-8")
    if result_path.exists():
        if not args.resume or result_path.read_bytes() != result_bytes:
            raise FileExistsError(f"Existing result differs; preserve it: {result_path}")
    else:
        result_path.write_bytes(result_bytes)
    print(json.dumps(result))
