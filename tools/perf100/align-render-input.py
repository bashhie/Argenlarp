"""Create explicit comparison derivatives; never search for a favorable warp.

Supported operations are crop, resize with an explicit resampler, and a supplied
output-to-input projective matrix. A validity mask excludes unavailable pixels.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from visual_images import MAX_PIXELS, binary_mask, inspect_image, sha

RESAMPLERS = {"nearest": Image.Resampling.NEAREST, "bilinear": Image.Resampling.BILINEAR,
              "bicubic": Image.Resampling.BICUBIC, "lanczos": Image.Resampling.LANCZOS}


def size(value):
    if not isinstance(value, list) or len(value) != 2 or any(type(v) is not int or v <= 0 for v in value):
        raise ValueError("Output size must contain two positive integers")
    if value[0] * value[1] > MAX_PIXELS:
        raise ValueError("Output exceeds the bounded pixel limit")
    return tuple(value)


def align(metadata: Path, recipe: Path, output: Path) -> dict:
    if output.exists():
        raise FileExistsError("Existing alignment evidence is preserved")
    metadata_hash, recipe_hash = sha(metadata), sha(recipe)
    data = json.loads(metadata.read_text(encoding="utf-8-sig"))
    path = (metadata.parent / data["image"]).resolve()
    image, info = inspect_image(path)
    if info["sha256"] != data["image_sha256"] or info["dimensions"] != data["resolution"]:
        raise ValueError("Capture image differs from its retained identity")
    if info["icc_sha256"] or info["exif_orientation"] != 1:
        raise ValueError("Resolve color profile and orientation in an explicit color-managed derivative first")
    plan = json.loads(recipe.read_text(encoding="utf-8-sig"))
    if not isinstance(plan.get("justification"), str) or not plan["justification"].strip():
        raise ValueError("Alignment requires a written geometric justification")
    operations = plan.get("operations")
    if not isinstance(operations, list) or not operations:
        raise ValueError("Alignment requires explicit operations")
    valid = np.ones((image.height, image.width), dtype=bool)
    mask_path = (recipe.parent / plan["mask"]).resolve() if plan.get("mask") else None
    mask_hash = None
    if mask_path:
        valid, mask_hash = binary_mask(mask_path, image.size)
    coverage = Image.fromarray((valid * 255).astype("uint8"))
    recorded = []
    for operation in operations:
        before = list(image.size)
        kind = operation.get("kind")
        if kind == "crop":
            box = operation.get("box")
            if not isinstance(box, list) or len(box) != 4 or any(type(v) is not int for v in box):
                raise ValueError("Crop must contain four integer coordinates")
            x0, y0, x1, y1 = box
            if not (0 <= x0 < x1 <= image.width and 0 <= y0 < y1 <= image.height):
                raise ValueError("Crop lies outside original; partial captures cannot be padded")
            image, coverage = image.crop(box), coverage.crop(box)
        elif kind == "resize":
            destination = size(operation.get("size"))
            if operation.get("resampler") not in RESAMPLERS:
                raise ValueError("Resize requires an explicit resampler")
            image = image.resize(destination, RESAMPLERS[operation["resampler"]])
            # Conservative support: if any contributing pixel was excluded, its
            # derivative stays excluded. Never fill an unknown area as matching black.
            coverage = coverage.resize(destination, Image.Resampling.BILINEAR)
        elif kind == "perspective":
            destination = size(operation.get("size"))
            coefficients = operation.get("output_to_input")
            if not isinstance(coefficients, list) or len(coefficients) != 8:
                raise ValueError("Perspective requires eight explicit output-to-input coefficients")
            try:
                values = np.array(coefficients, dtype=float)
            except (TypeError, ValueError) as error:
                raise ValueError("Perspective coefficients must be finite numbers") from error
            if not np.isfinite(values).all():
                raise ValueError("Perspective coefficients must be finite numbers")
            matrix = np.append(values, 1).reshape(3, 3)
            if abs(np.linalg.det(matrix)) < 1e-12:
                raise ValueError("Perspective matrix is singular")
            corners = np.array([[0, 0, 1], [destination[0], 0, 1], [0, destination[1], 1], [*destination, 1]])
            denominators = corners @ matrix[2]
            if denominators.min() <= 1e-8 <= denominators.max() or np.min(np.abs(denominators)) <= 1e-8:
                raise ValueError("Perspective crosses an undefined projection plane")
            resampler = operation.get("resampler")
            if resampler not in {"nearest", "bilinear", "bicubic"}:
                raise ValueError("Perspective requires nearest, bilinear or bicubic resampling")
            image = image.transform(destination, Image.Transform.PERSPECTIVE, values, RESAMPLERS[resampler])
            coverage = coverage.transform(destination, Image.Transform.PERSPECTIVE, values, Image.Resampling.BILINEAR, fillcolor=0)
        else:
            raise ValueError("Unsupported alignment operation; automatic photometric matching is excluded")
        # Keep validity strictly binary after each transformation.
        coverage = coverage.point(lambda value: 255 if value == 255 else 0)
        recorded.append(dict(**operation, input_dimensions=before, output_dimensions=list(image.size)))
    included = np.asarray(coverage) != 0
    if not included.any():
        raise ValueError("Alignment leaves no valid comparison pixels")
    if any(sha(p) != digest for p, digest in [(metadata, metadata_hash), (recipe, recipe_hash), (path, info["sha256"])]) or mask_path and sha(mask_path) != mask_hash:
        raise ValueError("Alignment input changed during processing")
    output.mkdir(parents=True, exist_ok=False)
    image.save(output / "aligned.png")
    coverage.save(output / "valid-mask.png")
    alignment = dict(tool_version="1.0.0", original_image_sha256=info["sha256"],
        source_metadata_sha256=metadata_hash, recipe_sha256=recipe_hash, input_mask_sha256=mask_hash,
        justification=plan["justification"], operations=recorded, valid_pixels=int(included.sum()),
        excluded_pixels=int(included.size - included.sum()), timestamp_utc=datetime.now(timezone.utc).isoformat(),
        derived_image_sha256=sha(output / "aligned.png"), valid_mask_sha256=sha(output / "valid-mask.png"),
        scope="Explicit geometric comparison derivative; no scene equivalence or color correction inferred")
    data.update(image="aligned.png", image_sha256=alignment["derived_image_sha256"], resolution=list(image.size),
        alignment=[*data.get("alignment", []), alignment], comparison_mask="valid-mask.png")
    for name, payload in [("aligned.json", data), ("alignment.json", alignment)]:
        with (output / name).open("x", encoding="utf-8") as stream:
            json.dump(payload, stream, indent=2, allow_nan=False)
    return alignment


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["metadata", "recipe", "output"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(align(args.metadata, args.recipe, args.output), indent=2))
