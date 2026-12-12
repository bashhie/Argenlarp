"""Derive the immutable runtime build identity from verified integration inputs."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess


def integration_identity(product: Path) -> dict:
    directory = product / "argenlarp-integration/f10-integration"
    provenance_file = directory / "port-provenance.json"
    provenance = json.loads(provenance_file.read_text(encoding="utf-8-sig"))
    member = provenance["patch"]
    if not isinstance(member, str) or not member:
        raise ValueError("Integration patch must name a relative member of the provenance directory")
    relative = Path(member)
    if relative.is_absolute() or relative.drive or relative.root or ".." in relative.parts:
        raise ValueError("Integration patch must be a relative member of the provenance directory")
    patch = (directory / relative).resolve()
    if not patch.is_relative_to(directory.resolve()):
        raise ValueError("Integration patch must resolve to a relative member of the provenance directory")
    expected = provenance["patch_sha256"]
    actual = hashlib.sha256(patch.read_bytes()).hexdigest()
    if not isinstance(expected, str) or not re.fullmatch(r"[0-9a-f]{64}", expected) or actual != expected:
        raise ValueError("Integration patch does not match its retained provenance SHA-256")
    return dict(patch_sha256=actual, patch=str(patch), provenance=str(provenance_file),
                provenance_sha256=hashlib.sha256(provenance_file.read_bytes()).hexdigest())


def environment(product: Path, source: Path, target: Path, assets: Path, agility: Path, release: bool) -> tuple[dict, dict]:
    identity = integration_identity(product)
    commit = subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip()
    dirty = subprocess.check_output(["git", "-C", str(source), "status", "--porcelain=v1", "--untracked-files=all"], text=True)
    if dirty:
        raise ValueError("Commit the exact runtime snapshot before workspace validation")
    for file in [assets / "SDL3.dll", agility / "D3D12Core.dll"]:
        if not file.is_file():
            raise ValueError(f"Required preserved runtime asset is unavailable: {file}")
    values = dict(CARGO_TARGET_DIR=str(target), ARGENLARP_PATCH_SHA256=identity["patch_sha256"],
        ARGENLARP_PERFORMANCE_COMMIT=commit, VODKA_BUILD_ID="argenlarp-" + commit[:12],
        ARGENLARP_TEST_AGILITY=str(agility) + os.sep, PATH=str(assets) + os.pathsep + os.environ["PATH"])
    if release:
        values.update(RUSTFLAGS="-C target-cpu=x86-64-v3", CARGO_PROFILE_RELEASE_LTO="fat", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1")
    identity.update(source_commit=commit, source_tree=subprocess.check_output(
        ["git", "-C", str(source), "rev-parse", "HEAD^{tree}"], text=True).strip(),
        assets={str(file): hashlib.sha256(file.read_bytes()).hexdigest()
                for file in [assets / "SDL3.dll", agility / "D3D12Core.dll"]})
    return values, identity


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["source", "target", "assets", "agility", "output"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--release", action="store_true")
    args = parser.parse_args()
    product = Path(__file__).resolve().parents[2]
    values, identity = environment(product, args.source.resolve(), args.target.resolve(), args.assets.resolve(), args.agility.resolve(), args.release)
    for file, data in [(args.output, values), (args.output.with_suffix(".identity.json"), identity)]:
        with file.open("x", encoding="utf-8") as stream:
            json.dump(data, stream, indent=2)
            stream.write("\n")
    print(json.dumps(dict(status="TESTED", **identity)))
