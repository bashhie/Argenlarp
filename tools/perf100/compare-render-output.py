"""Compare aligned reference captures with explicit scene identity and tolerances.

PNG RGB/RGBA8 only. No resizing, registration, exposure correction or automatic
tolerance selection. A result covers the supplied pixels, never console parity.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics

from PIL import Image

MATCHED = ["scene", "camera", "simulation_state", "resolution", "render_settings",
           "temporal_frame", "temporal_warmup", "color_space"]


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def load_capture(metadata: Path) -> tuple[dict, Path, Image.Image]:
    data = json.loads(metadata.read_text(encoding="utf-8-sig"))
    for field in [*MATCHED, "platform", "image", "image_sha256", "source_evidence"]:
        if field not in data or data[field] is None:
            raise ValueError(f"Missing capture identity: {field}")
    image_path = (metadata.parent / data["image"]).resolve()
    if sha(image_path) != data["image_sha256"]:
        raise ValueError("Capture image differs from its retained identity")
    with Image.open(image_path) as opened:
        if opened.format != "PNG" or opened.mode not in {"RGB", "RGBA"}:
            raise ValueError("Use lossless RGB/RGBA8 PNG captures with declared transfer function")
        if opened.width * opened.height > 4096 * 4096:
            raise ValueError("Capture exceeds the bounded 16-megapixel comparison limit")
        image = opened.copy()
    if list(image.size) != data["resolution"]:
        raise ValueError("Capture resolution differs from its metadata")
    if data["color_space"] not in {"srgb", "linear-unorm8"}:
        raise ValueError("Unsupported capture color space; HDR/float outputs require a separate comparator")
    return data, image_path, image


def compare(reference: Path, candidate: Path, output: Path, absolute: float, rmse: float,
            mask: Path | None = None) -> dict:
    for value in [absolute, rmse]:
        if not math.isfinite(value) or value < 0 or value > 1:
            raise ValueError("Tolerances must be finite linear values between zero and one")
    left, left_path, a = load_capture(reference)
    right, right_path, b = load_capture(candidate)
    if left["platform"] not in {"Xbox", "PS5", "PC", "test-fixture"} or right["platform"] not in {"PC", "test-fixture"}:
        raise ValueError("Unsupported reference/candidate platform")
    for field in MATCHED:
        if left[field] != right[field]:
            raise ValueError(f"Capture conditions differ: {field}")
    if a.mode != b.mode:
        raise ValueError("Capture channel layouts differ")
    if output.exists():
        raise FileExistsError("Existing comparison evidence is preserved")
    included = None
    if mask:
        with Image.open(mask) as opened:
            if opened.format != "PNG" or opened.mode != "L" or opened.size != a.size:
                raise ValueError("Mask must be an aligned lossless grayscale PNG")
            included = opened.tobytes()
        if any(value not in {0, 255} for value in included):
            raise ValueError("Comparison mask must contain binary inclusion values")
    linear = [value / 255 for value in range(256)]
    if left["color_space"] == "srgb":
        linear = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in linear]
    differences, squares, total = [], 0.0, 0.0
    compared, exceeded, exact = 0, 0, 0
    heat = bytearray(a.width * a.height)
    left_pixels, right_pixels = a.load(), b.load()
    for index in range(a.width * a.height):
        if included is not None and included[index] == 0:
            continue
        xy = index % a.width, index // a.width
        pa, pb = left_pixels[xy], right_pixels[xy]
        errors = [abs(linear[x] - linear[y]) for x, y in zip(pa[:3], pb[:3])]
        if a.mode == "RGBA":
            errors.append(abs(pa[3] - pb[3]) / 255)
        maximum = max(errors)
        differences.append(maximum)
        total += sum(errors)
        squares += sum(value * value for value in errors)
        compared += 1
        exceeded += maximum > absolute
        exact += pa != pb
        heat[index] = min(255, math.ceil(maximum * 255))
    if not compared:
        raise ValueError("Comparison mask includes no pixels")
    differences.sort()
    channels = len(a.getbands())
    root_mean_square = math.sqrt(squares / (compared * channels))
    result = dict(status="TESTED", scope="Aligned supplied capture pixels only; no full shader or console parity claim",
        reference_platform=left["platform"], candidate_platform=right["platform"],
        reference_metadata_sha256=sha(reference), candidate_metadata_sha256=sha(candidate),
        reference_image_sha256=sha(left_path), candidate_image_sha256=sha(right_path),
        mask_sha256=sha(mask) if mask else None, pixels_compared=compared, pixels_excluded=a.width * a.height - compared,
        exact_pixels_different=exact, linear_tolerance=absolute, rmse_tolerance=rmse,
        pixels_exceeding_tolerance=exceeded, max_error=max(differences),
        p50_pixel_max_error=statistics.median(differences),
        p95_pixel_max_error=differences[math.ceil(compared * .95) - 1],
        p99_pixel_max_error=differences[math.ceil(compared * .99) - 1],
        mean_absolute_error=total / (compared * channels), rmse=root_mean_square,
        within_tolerance=exceeded == 0 and root_mean_square <= rmse,
        matched_conditions={field: left[field] for field in MATCHED},
        transfer="RGB decoded to linear; alpha compared as linear coverage")
    if sha(left_path) != left["image_sha256"] or sha(right_path) != right["image_sha256"]:
        raise ValueError("Capture changed during comparison")
    output.mkdir(parents=True, exist_ok=False)
    Image.frombytes("L", a.size, bytes(heat)).save(output / "absolute-error.png")
    result["heatmap_sha256"] = sha(output / "absolute-error.png")
    with (output / "comparison.json").open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["reference", "candidate", "output"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--mask", type=Path)
    parser.add_argument("--absolute-tolerance", type=float, required=True)
    parser.add_argument("--rmse-tolerance", type=float, required=True)
    args = parser.parse_args()
    result = compare(args.reference, args.candidate, args.output, args.absolute_tolerance, args.rmse_tolerance, args.mask)
    print(json.dumps(result))
    raise SystemExit(0 if result["within_tolerance"] else 1)
