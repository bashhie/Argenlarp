"""Compare identified captures offline; preserve originals and every transformation.

Tolerances are explicit linear-light values. Auxiliary metrics never change the
pixel acceptance result. Unknown scene/camera state is diagnostic-only.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import math
from pathlib import Path
import sys

import numpy as np
from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).parent))
from visual_images import binary_mask, decode, inspect_image, sha

VERSION = "2.0.0"
MATCHED = ["scene", "camera", "simulation_state", "resolution", "render_settings",
           "temporal_frame", "temporal_warmup", "color_space"]


def load_capture(metadata: Path) -> tuple[dict, Path, Image.Image, dict]:
    data = json.loads(metadata.read_text(encoding="utf-8-sig"))
    for field in [*MATCHED, "platform", "image", "image_sha256", "source_evidence"]:
        if field not in data:
            raise ValueError(f"Missing capture identity: {field}")
    if not isinstance(data["image"], str) or not data["image"]:
        raise ValueError("Missing capture image path")
    image_path = (metadata.parent / data["image"]).resolve()
    if sha(image_path) != data["image_sha256"]:
        raise ValueError("Capture image differs from its retained identity")
    image, info = inspect_image(image_path)
    if list(image.size) != data["resolution"]:
        raise ValueError("Capture resolution differs from its metadata; partial captures are invalid")
    if not data["source_evidence"]:
        raise ValueError("Capture source evidence must be identified")
    return data, image_path, image, info


def metrics(a: np.ndarray, b: np.ndarray, included: np.ndarray) -> tuple[dict, np.ndarray]:
    error = np.abs(a - b)
    picked = error[included]
    maximum = picked.max(axis=1)
    rmse = float(np.sqrt(np.mean(picked ** 2)))
    la = a @ np.array([0.2126, 0.7152, 0.0722])
    lb = b @ np.array([0.2126, 0.7152, 0.0722])
    # Chroma is reported separately as the two linear RGB minus luminance axes.
    ca = np.stack((a[..., 0] - la, a[..., 2] - la), axis=-1)
    cb = np.stack((b[..., 0] - lb, b[..., 2] - lb), axis=-1)
    edges = []
    for axis in [0, 1]:
        pair = np.take(included, range(included.shape[axis] - 1), axis=axis) & np.take(
            included, range(1, included.shape[axis]), axis=axis)
        if pair.any():
            edges.append(np.abs(np.diff(la, axis=axis) - np.diff(lb, axis=axis))[pair])
    histograms = []
    for channel in range(3):
        ah = np.histogram(a[..., channel][included], bins=64, range=(0, 1))[0] / included.sum()
        bh = np.histogram(b[..., channel][included], bins=64, range=(0, 1))[0] / included.sum()
        histograms.append(float(np.abs(ah - bh).sum() / 2))
    structural = block_ssim(la, lb, included)
    result = dict(mean_absolute_error=float(picked.mean()), rmse=rmse, max_error=float(maximum.max()),
        psnr_db=20 * math.log10(1 / rmse) if rmse else None, psnr_infinite=rmse == 0,
        per_channel_mae=[float(v) for v in picked.mean(axis=0)],
        per_channel_rmse=[float(v) for v in np.sqrt((picked ** 2).mean(axis=0))],
        luminance_mae=float(np.abs(la - lb)[included].mean()),
        luminance_rmse=float(np.sqrt(((la - lb)[included] ** 2).mean())),
        chroma_mae=float(np.abs(ca - cb)[included].mean()),
        edge_mae=float(np.concatenate(edges).mean()) if edges else None,
        histogram_total_variation_rgb=histograms, ssim=structural,
        ssim_method="linear luminance, non-overlapping 8x8 blocks, population covariance; full valid blocks only",
        p50_pixel_max_error=float(np.median(maximum)),
        p95_pixel_max_error=float(np.quantile(maximum, .95, method="inverted_cdf")),
        p99_pixel_max_error=float(np.quantile(maximum, .99, method="inverted_cdf")),
        multiscale_ssim=None, multiscale_ssim_status="NOT IMPLEMENTED")
    return result, maximum


def block_ssim(a: np.ndarray, b: np.ndarray, mask: np.ndarray) -> float | None:
    scores = []
    for y in range(0, a.shape[0] - 7, 8):
        for x in range(0, a.shape[1] - 7, 8):
            region = np.s_[y:y + 8, x:x + 8]
            if not mask[region].all():
                continue
            left, right = a[region], b[region]
            ma, mb = left.mean(), right.mean()
            va, vb = left.var(), right.var()
            cov = ((left - ma) * (right - mb)).mean()
            scores.append(float(((2 * ma * mb + .01 ** 2) * (2 * cov + .03 ** 2)) /
                ((ma ** 2 + mb ** 2 + .01 ** 2) * (va + vb + .03 ** 2))))
    return float(np.mean(scores)) if scores else None


def compare(reference: Path, candidate: Path, output: Path, absolute: float, rmse: float,
            mask: Path | None = None, *, regions: Path | None = None, diagnostic: bool = False,
            command: list[str] | None = None) -> dict:
    for value in [absolute, rmse]:
        if not math.isfinite(value) or not 0 <= value <= 1:
            raise ValueError("Tolerances must be finite linear values between zero and one")
    if output.exists():
        raise FileExistsError("Existing comparison evidence is preserved")
    metadata_hashes = [sha(reference), sha(candidate)]
    left, left_path, a, ai = load_capture(reference)
    right, right_path, b, bi = load_capture(candidate)
    if left["platform"] not in {"Xbox", "PS5", "PC", "test-fixture", "unknown"} or right["platform"] not in {"PC", "test-fixture"}:
        raise ValueError("Unsupported reference/candidate platform")
    uncertain = []
    for field in MATCHED:
        if field == "color_space":
            continue  # Each explicitly declared transfer is decoded independently.
        if left[field] is None or right[field] is None:
            uncertain.append(field)
        elif left[field] != right[field]:
            raise ValueError(f"Capture conditions differ: {field}")
    if uncertain and not diagnostic:
        raise ValueError("Unknown capture conditions require --diagnostic: " + ", ".join(uncertain))
    if a.size != b.size or a.mode != b.mode:
        raise ValueError("Capture dimensions or channel layouts differ; use explicit alignment derivatives")
    if a.mode == "RGBA" and (left.get("alpha_mode", "straight") != "straight" or right.get("alpha_mode", "straight") != "straight"):
        raise ValueError("Premultiplied alpha requires a recorded conversion; it is never guessed")
    al, at = decode(a, left["color_space"], ai)
    bl, bt = decode(b, right["color_space"], bi)
    included, mask_hash = binary_mask(mask, a.size) if mask else (np.ones((a.height, a.width), dtype=bool), None)
    derived_masks = []
    for metadata, capture in [(reference, left), (candidate, right)]:
        if capture.get("comparison_mask"):
            required = (metadata.parent / capture["comparison_mask"]).resolve()
            valid, digest = binary_mask(required, a.size)
            if capture.get("alignment") and capture["alignment"][-1].get("valid_mask_sha256") != digest:
                raise ValueError("Alignment validity mask differs from recorded provenance")
            included &= valid
            derived_masks.append((required, digest))
    if not included.any():
        raise ValueError("Combined comparison masks include no pixels")
    result, maximum = metrics(al, bl, included)
    count = int(included.sum())
    alpha_error = None
    if a.mode == "RGBA":
        alpha_error = np.abs(np.asarray(a)[..., 3].astype(float) - np.asarray(b)[..., 3].astype(float)) / 255
        maximum = np.maximum(maximum, alpha_error[included])
        # Keep the established RGB+alpha aggregate contract as well as RGB metrics.
        result["rgb_mean_absolute_error"], result["rgb_rmse"] = result["mean_absolute_error"], result["rmse"]
        error = np.concatenate((np.abs(al - bl)[included], alpha_error[included, None]), axis=1)
        result["mean_absolute_error"] = float(error.mean())
        result["rmse"] = float(np.sqrt((error ** 2).mean()))
        result["alpha_mae"] = float(alpha_error[included].mean())
        result["alpha_max_error"] = float(alpha_error[included].max())
        result["max_error"] = float(maximum.max())
        result["rgb_psnr_db"], result["rgb_psnr_infinite"] = result["psnr_db"], result["psnr_infinite"]
        result["psnr_db"] = 20 * math.log10(1 / result["rmse"]) if result["rmse"] else None
        result["psnr_infinite"] = result["rmse"] == 0
    exceeded = int((maximum > absolute).sum())
    exact = np.any(np.asarray(a) != np.asarray(b), axis=-1)
    result.update(status="TESTED", tool_version=VERSION, timestamp_utc=datetime.now(timezone.utc).isoformat(),
        command=command or ["python", str(Path(__file__).resolve()), "--reference", str(reference.resolve()),
            "--candidate", str(candidate.resolve()), "--output", str(output.resolve()),
            "--absolute-tolerance", str(absolute), "--rmse-tolerance", str(rmse),
            *(["--mask", str(mask.resolve())] if mask else []),
            *(["--regions", str(regions.resolve())] if regions else []), *(["--diagnostic"] if diagnostic else [])],
        tool_sha256=sha(Path(__file__)), image_loader_sha256=sha(Path(__file__).with_name("visual_images.py")),
        scope="Aligned supplied capture pixels only; no full shader or console parity claim",
        reference_platform=left["platform"], candidate_platform=right["platform"],
        reference_metadata_sha256=metadata_hashes[0], candidate_metadata_sha256=metadata_hashes[1],
        reference_image_sha256=ai["sha256"], candidate_image_sha256=bi["sha256"],
        input_metadata={"reference": ai, "candidate": bi},
        source_candidate=right.get("candidate_identity"),
        alignment={"reference": left.get("alignment", []), "candidate": right.get("alignment", [])},
        color_transforms={"reference": at, "candidate": bt}, mask_sha256=mask_hash,
        pixels_compared=count, pixels_excluded=a.width * a.height - count,
        exact_pixels_different=int(exact[included].sum()), linear_tolerance=absolute, rmse_tolerance=rmse,
        pixels_exceeding_tolerance=exceeded, within_tolerance=not uncertain and exceeded == 0 and result["rmse"] <= rmse,
        comparison_valid_for_acceptance=not uncertain and not diagnostic,
        uncertainties=uncertain, diagnostic_only=diagnostic,
        matched_conditions={field: left[field] for field in MATCHED},
        transfer="RGB decoded to linear; alpha compared as linear coverage", regions={})
    if diagnostic:
        result["within_tolerance"] = False
    regions_hash = sha(regions) if regions else None
    for entry in json.loads(regions.read_text(encoding="utf-8")) if regions else []:
        name, box = entry["id"], entry["box"]
        if not isinstance(name, str) or not name or name in result["regions"]:
            raise ValueError("Region IDs must be unique nonempty strings")
        if len(box) != 4 or any(type(v) is not int for v in box):
            raise ValueError("Region box must contain four integer coordinates")
        x0, y0, x1, y1 = box
        if not (0 <= x0 < x1 <= a.width and 0 <= y0 < y1 <= a.height):
            raise ValueError("Region lies outside capture")
        selection = np.zeros_like(included)
        selection[y0:y1, x0:x1] = included[y0:y1, x0:x1]
        if not selection.any():
            raise ValueError("Region contains no included pixels")
        region_metrics, _ = metrics(al, bl, selection)
        result["regions"][name] = dict(box=box, pixels_compared=int(selection.sum()), **region_metrics)
    checks = [(reference, metadata_hashes[0]), (candidate, metadata_hashes[1]),
        (left_path, ai["sha256"]), (right_path, bi["sha256"])]
    checks += [(mask, mask_hash)] if mask else []
    checks += derived_masks
    checks += [(regions, regions_hash)] if regions else []
    if any(sha(path) != digest for path, digest in checks):
        raise ValueError("Input changed during comparison")
    result["regions_sha256"] = regions_hash
    result["required_alignment_masks"] = [{"path": str(path), "sha256": digest} for path, digest in derived_masks]
    output.mkdir(parents=True, exist_ok=False)
    heat = np.zeros(included.shape)
    heat[included] = maximum
    heat_rgb = np.stack((np.clip(heat * 3, 0, 1), np.clip(heat * 3 - 1, 0, 1), np.clip(heat * 3 - 2, 0, 1)), axis=-1)
    Image.fromarray(np.ceil(heat * 255).astype("uint8")).save(output / "absolute-error.png")
    Image.fromarray(np.round(heat_rgb * 255).astype("uint8")).save(output / "heatmap.png")
    side = Image.new(a.mode, (a.width * 2, a.height))
    side.paste(a, (0, 0))
    side.paste(b, (a.width, 0))
    side.save(output / "side-by-side.png")
    Image.blend(a, b, .5).save(output / "overlay.png")
    ImageChops.difference(a, b).save(output / "difference.png")
    for index, (name, entry) in enumerate(result["regions"].items()):
        ar, br = a.crop(entry["box"]), b.crop(entry["box"])
        region_side = Image.new(a.mode, (ar.width * 2, ar.height))
        region_side.paste(ar, (0, 0))
        region_side.paste(br, (ar.width, 0))
        file = f"region-{index:03d}.png"
        region_side.save(output / file)
        entry["artifact"] = file
    result["artifacts"] = {path.name: sha(path) for path in sorted(output.glob("*.png"))}
    result["heatmap_sha256"] = result["artifacts"]["absolute-error.png"]
    with (output / "comparison.json").open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2, allow_nan=False)
        stream.write("\n")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["reference", "candidate", "output"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--mask", type=Path)
    parser.add_argument("--regions", type=Path)
    parser.add_argument("--diagnostic", action="store_true")
    parser.add_argument("--absolute-tolerance", type=float, required=True)
    parser.add_argument("--rmse-tolerance", type=float, required=True)
    args = parser.parse_args()
    result = compare(args.reference, args.candidate, args.output, args.absolute_tolerance, args.rmse_tolerance,
        args.mask, regions=args.regions, diagnostic=args.diagnostic, command=[sys.executable, *sys.argv])
    print(json.dumps(result, allow_nan=False))
    raise SystemExit(0 if result["within_tolerance"] else 1)
