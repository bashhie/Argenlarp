"""Preserve image originals and append reviewable entries to a visual catalog."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).parent))
from visual_images import inspect_image, sha

TYPES = {"screenshot", "display-photograph", "processed-image", "video-frame", "browser-video-screenshot", "unknown"}


def identifier(value: str) -> str:
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,95}", value):
        raise ValueError("Use a stable lowercase alphanumeric reference ID")
    return value


def preserve_image(source: Path, storage: Path) -> tuple[Path, dict]:
    source, storage = source.resolve(), storage.resolve()
    image, info = inspect_image(source)
    del image
    storage.mkdir(parents=True, exist_ok=True)
    extension = {"PNG": ".png", "JPEG": ".jpg", "TIFF": ".tif", "WEBP": ".webp"}[info["format"]]
    original = storage / (info["sha256"] + extension)
    if original.exists():
        if sha(original) != info["sha256"]:
            raise ValueError("Preserved original was modified; keep evidence and investigate")
    else:
        with source.open("rb") as incoming, original.open("xb") as outgoing:
            shutil.copyfileobj(incoming, outgoing)
    if sha(source) != info["sha256"] or sha(original) != info["sha256"]:
        raise ValueError("Original changed during preservation")
    return original, info


def update_catalog(path: Path, storage: Path, entry: dict) -> dict:
    path, storage = path.resolve(), storage.resolve()
    path.parent.mkdir(parents=True, exist_ok=True)
    lock = path.with_suffix(path.suffix + ".lock")
    # Exclusive lock also prevents competing agents from losing each other's rows.
    handle = lock.open("x", encoding="utf-8")
    try:
            previous = path.read_bytes() if path.exists() else None
            catalog = json.loads(previous) if previous else dict(schema_version=1, references=[], sources=[])
            if catalog.get("schema_version") != 1:
                raise ValueError("Unsupported visual catalog schema")
            if any(row["id"] == entry["id"] for row in catalog["references"]):
                raise ValueError("Reference ID already exists; preserve it and use a distinct capture ID")
            catalog["references"].append(entry)
            history = storage / "catalog-history"
            history.mkdir(parents=True, exist_ok=True)
            if previous:
                import hashlib
                archive = history / (hashlib.sha256(previous).hexdigest() + ".json")
                if not archive.exists():
                    with archive.open("xb") as stream:
                        stream.write(previous)
            encoded = (json.dumps(catalog, indent=2, allow_nan=False) + "\n").encode()
            fd, temporary = tempfile.mkstemp(prefix=path.name + ".", dir=path.parent)
            try:
                with os.fdopen(fd, "wb") as stream:
                    stream.write(encoded)
                    stream.flush()
                    os.fsync(stream.fileno())
                if (path.read_bytes() if path.exists() else None) != previous:
                    raise ValueError("Catalog changed while registering a reference")
                os.replace(temporary, path)
            finally:
                if Path(temporary).exists():
                    Path(temporary).unlink()
    finally:
        handle.close()
        lock.unlink()
    return catalog


def register(source: Path, catalog: Path, storage: Path, reference_id: str, reference_type: str,
             details: dict) -> dict:
    identifier(reference_id)
    if reference_type not in TYPES:
        raise ValueError("Unknown reference type")
    if not isinstance(details, dict):
        raise ValueError("Reference details must be an object")
    original, info = preserve_image(source, storage / "originals/references")
    entry = dict(id=reference_id, filename=source.name, original=str(original),
        original_sha256=info["sha256"], dimensions=info["dimensions"], format=info["format"],
        color_metadata=info, reference_type=reference_type,
        scene_description=details.get("scene_description"), camera_view=details.get("camera_view"),
        relevant_visual_features=details.get("relevant_visual_features", []),
        comparison_masks=details.get("comparison_masks", []), alignment_requirements=details.get("alignment_requirements", []),
        known_uncertainties=details.get("known_uncertainties", []),
        source=details.get("source"), corresponding_runtime_capture=None,
        comparison_results=[], associated_source_fixes=[], validation_status="BLOCKED",
        reason="Equivalent runtime scene/camera capture has not been established",
        registered_utc=datetime.now(timezone.utc).isoformat())
    if reference_type == "display-photograph":
        entry["known_uncertainties"] = list(dict.fromkeys([*entry["known_uncertainties"],
            "monitor transfer and calibration", "camera exposure and white balance", "lens distortion",
            "display perspective", "reflections", "display scaling", "compression and photograph processing"]))
    update_catalog(catalog, storage, entry)
    return entry


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["image", "catalog", "storage", "details"]:
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--id", required=True)
    parser.add_argument("--type", required=True, choices=sorted(TYPES))
    args = parser.parse_args()
    result = register(args.image, args.catalog, args.storage, args.id, args.type,
        json.loads(args.details.read_text(encoding="utf-8-sig")))
    print(json.dumps(result, indent=2))
