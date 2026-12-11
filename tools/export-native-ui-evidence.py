"""Export lossless native DIB frames and GIFs; never compose interface mockups."""
from pathlib import Path
import argparse
import hashlib
import html
import json
from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    directory = args.directory.resolve()
    for frame in directory.glob("*.bmp"):
        Image.open(frame).convert("RGB").save(frame.with_suffix(".png"))
    animations = {
        "f9-entrance": ("f9-entrance-*.png", 17),
        "f10-toggle": ("f10-toggle-*.png", 17),
        "f10-dropdown": ("f10-dropdown-*.png", 17),
        "pipeline-active": ("pipeline-active-motion-*.png", 33),
        "pipeline-indeterminate": ("pipeline-indeterminate-motion-*.png", 33),
    }
    for name, (pattern, ms) in animations.items():
        frames = [Image.open(file).convert("RGB") for file in sorted(directory.glob(pattern))]
        if frames:
            durations = [ms] * len(frames)
            if not name.startswith("pipeline"):
                durations[-1] = 700
            frames[0].save(directory / (name + ".gif"), save_all=True,
                           append_images=frames[1:], duration=durations, loop=0)
    names = ["f9-open.png", "f9-diagnostics.png", "f9-idle.png", "f9-entrance.gif",
             "f10-open.png", "f10-selected.png", "f10-interaction.png",
             "f10-toggle.gif", "f10-dropdown.gif", "pipeline-idle.png",
             "pipeline-active.gif", "pipeline-indeterminate.gif", "pipeline-completed.png",
             "pipeline-failed.png"]
    body = """<!doctype html><meta charset="utf-8"><title>ArgenLARP native renderer evidence</title>
<style>body{background:#0e1217;color:#eaeee5;font:16px system-ui;margin:40px;max-width:1400px}figure{margin:30px 0;padding:20px;background:#171d24;border:1px solid #313d45;border-radius:14px}img{max-width:100%;height:auto}a{color:#c2e870}figcaption{margin:0 0 16px;color:#a0aeb2}</style>
<h1>ArgenLARP native renderer evidence</h1><p>These are exports from the actual product GDI painter and cached compositor, executed by tools/native-ui-preview.rs. Deterministic fixture data exercises every visual state. These exports are rendering-harness evidence; they do not certify gameplay telemetry or performance.</p>
<p>The compilation GIF uses the same progress-copy geometry as the runtime D3D12 present path. No HTML renderer, React, or browser is used in the product.</p>"""
    for name in names:
        body += f'<figure><figcaption>Native rendering harness · {html.escape(name)}</figcaption><a href="{name}"><img src="{name}" loading="lazy"></a></figure>'
    (directory / "index.html").write_text(body, encoding="utf-8")
    manifest = {"method": "Product GDI painter / cached native compositor with explicit fixture data",
                "verified_in_game": False, "files": {}}
    for name in names:
        file = directory / name
        manifest["files"][name] = {"sha256": hashlib.sha256(file.read_bytes()).hexdigest(),
                                  "bytes": file.stat().st_size}
    (directory / "evidence.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(directory / "index.html")


if __name__ == "__main__":
    main()
