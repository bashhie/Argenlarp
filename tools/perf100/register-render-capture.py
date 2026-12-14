"""Bind an unchanged runtime frame to exact binaries, manifest and scene evidence."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).parent))
from visual_images import inspect_image, sha


def source_identity(path: Path) -> dict:
    def git(*args):
        return subprocess.check_output(["git", "-C", str(path), *args], text=True).strip()
    if git("status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("Capture candidate source must be immutable and committed")
    return dict(commit=git("rev-parse", "HEAD"), tree=git("rev-parse", "HEAD^{tree}"))


def native_settings(path: Path) -> dict:
    section, values = "", {}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        line = line.strip()
        if not line or line.startswith((";", "#")):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip().lower()
        elif "=" in line and section == "picture":
            key, value = line.split("=", 1)
            values[key.strip().lower()] = value.split(";", 1)[0].split("#", 1)[0].strip()
    if values.get("frame_generation") != "off":
        raise ValueError("Native captures require explicitly disabled Frame Generation")
    return values


def register(image: Path, manifest_file: Path, launcher: Path, launcher_record: Path,
             runtime_source: Path, product_source: Path, settings: Path, session_file: Path,
             output: Path, evidence: dict) -> dict:
    if output.exists():
        raise FileExistsError("Existing capture identity is preserved")
    evidence_files = [manifest_file, launcher_record, settings, session_file]
    retained_hashes = {path: sha(path) for path in evidence_files}
    runtime_identity, product_identity = source_identity(runtime_source), source_identity(product_source)
    manifest = json.loads(manifest_file.read_text(encoding="utf-8-sig"))
    record = json.loads(launcher_record.read_text(encoding="utf-8-sig"))
    if manifest.get("runtime_executable") != "argenlarp.exe" or launcher.name != "argenlarp-launcher.exe":
        raise ValueError("Capture must use ArgenLARP product identities")
    runtime = manifest_file.parent / "argenlarp.exe"
    if (manifest.get("source_commit"), manifest.get("source_tree")) != (runtime_identity["commit"], runtime_identity["tree"]):
        raise ValueError("Runtime manifest differs from retained source")
    if sha(runtime) != manifest.get("runtime_sha256"):
        raise ValueError("Runtime executable differs from manifest")
    pins = dict(runtime_source_commit=runtime_identity["commit"], runtime_source_tree=runtime_identity["tree"],
        launcher_source_commit=product_identity["commit"], launcher_source_tree=product_identity["tree"],
        runtime_sha256=sha(runtime), runtime_manifest_sha256=sha(manifest_file), launcher_sha256=sha(launcher))
    if record.get("status") != "TESTED" or any(record.get(key) != value for key, value in pins.items()):
        raise ValueError("Launcher build record does not identify the exact candidate pair")
    session = json.loads(session_file.read_text(encoding="utf-8-sig"))
    for key in ["launcher_pid", "runtime_pid", "runtime_parent_pid", "observed_runtime_image", "launch_preview_sha256"]:
        if not session.get(key):
            raise ValueError("Missing observed launcher session evidence: " + key)
    if session["launcher_pid"] != session["runtime_parent_pid"]:
        raise ValueError("Observed runtime is not a direct child of ArgenLARP Launcher")
    if Path(session["observed_runtime_image"]).resolve() != runtime.resolve():
        raise ValueError("Observed runtime image differs from selected candidate")
    if not re.fullmatch(r"[0-9a-f]{64}", session["launch_preview_sha256"]):
        raise ValueError("Invalid launch preview identity")
    _, info = inspect_image(image)
    capture = json.loads(info["runtime_capture"]) if info["runtime_capture"] else None
    if capture:
        if capture.get("source_commit") != runtime_identity["commit"]:
            raise ValueError("Embedded frame source differs from candidate")
        if capture.get("sampling_step") != 1:
            raise ValueError("Acceptance capture must retain full rendered resolution")
    picture = native_settings(settings)
    for key in ["hardware", "os", "driver", "cache_state", "capture_method"]:
        if not evidence.get(key):
            raise ValueError("Missing capture context: " + key)
    if evidence.get("color_space") not in {"srgb", "linear-unorm8"}:
        raise ValueError("Establish presentation color space before registration")
    context = dict(scene=evidence.get("scene"), camera=evidence.get("camera"),
        simulation_state=evidence.get("simulation_state"), temporal_frame=evidence.get("temporal_frame"),
        temporal_warmup=evidence.get("temporal_warmup"))
    data = dict(schema_version=1, platform="PC", **context,
        image=str(image.resolve()), image_sha256=info["sha256"], resolution=info["dimensions"],
        color_space=evidence["color_space"], alpha_mode="straight", render_settings=picture,
        settings_sha256=sha(settings), source_evidence=str(session_file.resolve()),
        source_evidence_sha256=sha(session_file), candidate_identity=pins,
        launcher_session=session, capture_metadata=info, context=evidence,
        measurements=evidence.get("measurements", {}),
        status="TESTED", gameplay_status="BLOCKED",
        gameplay_reason="Frame provenance alone cannot establish interactive gameplay",
        comparison_ready=all(value is not None for value in context.values()),
        timestamp_utc=datetime.now(timezone.utc).isoformat())
    # Re-read identity-bearing files before publishing; capture source was frozen.
    if source_identity(runtime_source) != runtime_identity or source_identity(product_source) != product_identity:
        raise ValueError("Candidate source changed during capture registration")
    if (sha(image) != info["sha256"] or sha(runtime) != pins["runtime_sha256"] or sha(launcher) != pins["launcher_sha256"]
            or any(sha(path) != digest for path, digest in retained_hashes.items())):
        raise ValueError("Candidate bytes changed during capture registration")
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x", encoding="utf-8") as stream:
        json.dump(data, stream, indent=2, allow_nan=False)
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["image", "manifest", "launcher", "launcher-record", "runtime-source", "product-source", "settings", "session", "output", "context"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    result = register(args.image, args.manifest, args.launcher, args.launcher_record, args.runtime_source,
        args.product_source, args.settings, args.session, args.output, json.loads(args.context.read_text(encoding="utf-8-sig")))
    print(json.dumps(result, indent=2))
