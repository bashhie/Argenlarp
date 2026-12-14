"""Strict offline image loading shared by reference ingestion and comparison."""
from __future__ import annotations

import hashlib
import io
from pathlib import Path
import warnings

import numpy as np
from PIL import Image, ImageCms

MAX_PIXELS = 4096 * 4096


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inspect_image(path: Path) -> tuple[Image.Image, dict]:
    before = sha(path)
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("error", Image.DecompressionBombWarning)
            with Image.open(path) as opened:
                if opened.width * opened.height > MAX_PIXELS:
                    raise ValueError("Image exceeds the bounded 16-megapixel limit")
                if opened.format not in {"PNG", "JPEG", "WEBP", "TIFF"}:
                    raise ValueError("Unsupported image format")
                if getattr(opened, "n_frames", 1) != 1:
                    raise ValueError("Select one explicitly identified frame of an animated image")
                if opened.mode not in {"RGB", "RGBA"}:
                    raise ValueError("Image must have explicit RGB or RGBA8 channels")
                opened.verify()
            with Image.open(path) as opened:
                opened.load()
                info = opened.info
                icc = info.get("icc_profile")
                profile = None
                if icc is not None:
                    profile = ImageCms.ImageCmsProfile(io.BytesIO(icc))
                orientation = opened.getexif().get(274, 1)
                record = dict(sha256=before, bytes=path.stat().st_size,
                    dimensions=list(opened.size), format=opened.format, mode=opened.mode,
                    channels=list(opened.getbands()), alpha="straight" if opened.mode == "RGBA" else "absent",
                    icc_sha256=hashlib.sha256(icc).hexdigest() if icc else None,
                    icc_description=ImageCms.getProfileDescription(profile).strip() if profile else None,
                    png_srgb_intent=info.get("srgb"), png_gamma=info.get("gamma"),
                    exif_orientation=orientation, runtime_capture=info.get("ArgenLARP-Capture"))
                image = opened.copy()
    except (OSError, SyntaxError, Image.DecompressionBombError, Image.DecompressionBombWarning) as error:
        raise ValueError(f"Invalid or corrupt image: {path.name}: {error}") from error
    if sha(path) != before:
        raise ValueError("Image changed during decoding")
    return image, record


def decode(image: Image.Image, color_space: str, metadata: dict) -> tuple[np.ndarray, dict]:
    if color_space not in {"srgb", "linear-unorm8"}:
        raise ValueError("Unknown color space: explicitly establish srgb or linear-unorm8")
    if metadata["exif_orientation"] != 1:
        raise ValueError("EXIF orientation requires a recorded derived alignment image")
    if metadata["icc_sha256"]:
        # Profiles are never implicitly ignored or converted. A conversion must
        # produce a separately catalogued derivative with its own provenance.
        raise ValueError("ICC-profiled input requires an explicit color-managed derivative")
    gamma = metadata["png_gamma"]
    if metadata["png_srgb_intent"] is not None and color_space != "srgb":
        raise ValueError("Declared color space conflicts with embedded sRGB metadata")
    if gamma is not None and abs(gamma - (0.45455 if color_space == "srgb" else 1.0)) > 0.0001:
        raise ValueError("Declared color space conflicts with embedded gamma")
    values = np.asarray(image, dtype=np.float64) / 255.0
    rgb = values[..., :3]
    if color_space == "srgb":
        rgb = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    return rgb, dict(operation="srgb-to-linear" if color_space == "srgb" else "identity", alpha="linear coverage")


def binary_mask(path: Path, size: tuple[int, int]) -> tuple[np.ndarray, str]:
    digest = sha(path)
    try:
        with Image.open(path) as opened:
            if opened.format != "PNG" or opened.mode != "L" or opened.size != size:
                raise ValueError("Mask must be an aligned lossless grayscale PNG")
            opened.load()
            values = np.asarray(opened).copy()
    except OSError as error:
        raise ValueError("Invalid or corrupt mask") from error
    if not np.isin(values, [0, 255]).all():
        raise ValueError("Comparison mask must contain binary inclusion values")
    if not values.any():
        raise ValueError("Comparison mask includes no pixels")
    if sha(path) != digest:
        raise ValueError("Mask changed during decoding")
    return values != 0, digest
