"""Inventory pinned release inputs without importing binaries or trusting claims.

Every archive member is hashed. The extracted Whiskey snapshot must match the
verified source ZIP byte for byte. Comparisons normalize CRLF only for text;
raw hashes always identify the exact input. Inventories are not shader or GPU
correctness certification.
"""
from __future__ import annotations

import argparse
import collections
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess
import zipfile

PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"
AEXIS = "3f886ef1a119fc8a43355193062f97bbbef96618"
ARCHIVE = "80a87ff5ef1868e1f154db9069e0e837df700b088ac5d5aa3314fd1fdd717dcf"
TEXT = {".rs", ".c", ".cpp", ".h", ".hpp", ".hlsl", ".hlsli", ".toml", ".json", ".md", ".txt", ".ps1", ".py", ".ts", ".css", ".mjs", ".lock", ".views", ".interface", ".cbvs", ".srvs", ".tsrvs", ".tuavs", ".sh"}
SIDECARS = ("views", "interface", "cbvs", "srvs", "tsrvs", "tuavs")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def normalized(path: str, data: bytes) -> bytes:
    return data.replace(b"\r\n", b"\n") if Path(path).suffix.lower() in TEXT else data


def mapped(path: str) -> str:
    return path.replace("apps/victory/", "apps/larp/").replace("crates/victory-formats/", "crates/larp-formats/")


def category(path: str) -> str:
    if "/d3d12ma/" in path or path.startswith("third-party/") or "/vendor/" in path:
        return "vendored dependency"
    if path.startswith("shaders/"):
        return "shader source/interface" if Path(path).suffix.lower() in TEXT else "shader binary/data"
    if path.startswith("launcher/"):
        return "launcher"
    if "/larp-shader/" in path:
        return "shader compiler"
    if "/larp-gpu/" in path:
        return "GPU runtime"
    if path.startswith(("scripts/", ".github/")):
        return "build/release/tooling"
    return "runtime/support"


def method(path: str, relation: str) -> str:
    if relation == "VODKA identical":
        return "reuse pinned VODKA; no import"
    if path.startswith("launcher/"):
        return "review functionality; retain ArgenLARP launcher and publisher identity"
    if Path(path).suffix.lower() in {".exe", ".dll", ".pdb", ".zip", ".dxil", ".der"}:
        return "do not import binary; build from reviewed source or retain explicit trust gate"
    return "review isolated delta against derived VODKA; validate before activation"


def tree(root: Path) -> dict[str, bytes]:
    return {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*")
            if p.is_file() and not any(x in {".git", "target", "node_modules", "__pycache__"} for x in p.relative_to(root).parts)}


def write_csv(path: Path, rows: list[dict]) -> None:
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)


def archive_identity(archive: Path, extracted: dict[str, bytes]) -> dict:
    actual = digest(archive.read_bytes())
    if actual != ARCHIVE:
        raise ValueError("Whiskey v0.1.1 archive digest does not match the preserved published digest")
    files = {}
    with zipfile.ZipFile(archive) as zipped:
        for info in zipped.infolist():
            if info.is_dir():
                continue
            name = info.filename.split("/", 1)[1]
            if name in files or name.startswith("/") or ".." in Path(name).parts:
                raise ValueError(f"Ambiguous archive path: {info.filename}")
            files[name] = zipped.read(info)
    if files != extracted:
        differences = sorted(k for k in files.keys() | extracted.keys() if files.get(k) != extracted.get(k))
        raise ValueError(f"Whiskey extraction differs from verified ZIP: {differences}")
    return dict(status="TESTED", archive_sha256=actual, files=len(files), archive_bytes=archive.stat().st_size)


def inventory(whiskey: Path, vodka: Path, aexis: Path, archive: Path, output: Path) -> dict:
    output.mkdir(parents=True, exist_ok=True)
    w, v, a = tree(whiskey), tree(vodka), tree(aexis)
    identity = archive_identity(archive, w)
    rows, totals = [], {}
    for project, files, version, commit in [
        ("Whiskey", w, "0.1.1", "archive snapshot; engine Git commit unavailable"),
        ("Aexis", a, "0.1-alpha", AEXIS),
    ]:
        counts = collections.Counter()
        for path, data in sorted(files.items()):
            target = mapped(path)
            same = lambda other: other is not None and normalized(target, other) == normalized(target, data)
            relation = "VODKA identical" if same(v.get(target)) else "Whiskey identical" if project == "Aexis" and same(w.get(target)) else f"{project} delta"
            counts[relation] += 1
            rows.append(dict(project=project, version=version, source_commit=commit,
                source_path=path, argenlarp_runtime_path=target, source_sha256=digest(data),
                bytes=len(data), lines=data.count(b"\n") if b"\0" not in data else "",
                category=category(target), relation=relation,
                corresponding_vodka_sha256=digest(v[target]) if target in v else "",
                license="GPL-3.0-or-later project declaration; vendored notices remain applicable",
                porting_method=method(target, relation),
                validation_status="TESTED", validation_scope="identity/comparison only; no semantic or hardware certification"))
        totals[project] = dict(counts)
    write_csv(output / "WHISKEY_FEATURE_INVENTORY.csv", [r for r in rows if r["project"] == "Whiskey"])
    write_csv(output / "AEXIS_PROVENANCE.csv", [r for r in rows if r["project"] == "Aexis"])
    shaders = []
    for path, data in sorted(w.items()):
        match = re.fullmatch(r"shaders/replace/([0-9a-f]{16})\.(compute|pixel|vertex|mesh)\.hlsl", path)
        if not match:
            continue
        key, stage = match.groups()
        text = data.decode("utf-8-sig")
        stem = path.removesuffix("hlsl")
        resources = re.findall(r"([^;{}\n]+?)\s*:\s*register\(\s*([btus]\d+)\s*(?:,\s*(space\d+))?\s*\)", text)
        sidecars = {ext: digest(w[stem + ext]) for ext in SIDECARS if stem + ext in w}
        groups = re.search(r"\[numthreads\(([^)]+)\)\]", text)
        waves = re.findall(r"\[WaveSize\(([^)]+)\)\]", text)
        entry = re.search(r"\b(?:void|\w+)\s+(main)\s*\(", text)
        includes = re.findall(r'#include\s+"([^"]+)"', text)
        bindings = lambda prefix: "; ".join(f"{decl.strip()} : {reg} {space or 'space0'}" for decl, reg, space in resources if reg.startswith(prefix))
        shaders.append(dict(shader_hash=key, filename=path, stage=stage,
            entry_point=entry.group(1) if entry else "not resolved from direct source",
            original_shader=path if path in v else "not in VODKA 0.7 source", replacement_shader=path,
            source_sha256=digest(data), source_version="Whiskey v0.1.1", source_commit="archive snapshot; unavailable",
            shader_model={"compute":"cs_6_6", "pixel":"ps_6_6", "vertex":"vs_6_6", "mesh":"ms_6_6"}[stage],
            dxil_sha256="NOT TESTED; compile evidence recorded separately", interface_metadata=json.dumps(sidecars, sort_keys=True),
            cbv_requirements=bindings("b"), srv_requirements=bindings("t"), uav_requirements=bindings("u"),
            texture_requirements="; ".join(decl.strip() for decl, _, _ in resources if "Texture" in decl),
            sampler_requirements=bindings("s"), thread_group_dimensions=groups.group(1) if groups else "stage has no numthreads declaration",
            wave_requirements="; ".join(waves) or "no explicit WaveSize in direct source",
            gpu_architecture_assumptions="SM 6.6; resource/wave features require adapter and complete-interface validation",
            expected_visual_behavior="; ".join(line.lstrip("/ ") for line in text.splitlines()[:3]),
            includes="; ".join(includes), sidecars="; ".join(sidecars),
            differs_from_vodka=path not in v or normalized(path, data) != normalized(path, v[path]),
            known_limitations="Static declaration inventory excludes bindings in includes; no scene, temporal or GPU timing validation",
            validation_status="TESTED", validation_scope="source/sidecar identity only"))
    write_csv(output / "WHISKEY_SHADER_INVENTORY.csv", shaders)
    report = dict(whiskey=identity, comparisons=totals, shader_sources=len(shaders),
        changed_shader_sources=sum(r["differs_from_vodka"] for r in shaders),
        pinned_vodka_commit=PIN, pinned_aexis_commit=AEXIS,
        license_sha256={p: digest(t["LICENSE"]) for p,t in [("Whiskey",w),("VODKA",v),("Aexis",a)]},
        aexis_total_text_lines=sum(d.count(b"\n") for p,d in a.items() if Path(p).suffix in TEXT),
        largest_aexis_files=sorted([dict(path=p, bytes=len(d), lines=d.count(b"\n")) for p,d in a.items()], key=lambda r:r["lines"], reverse=True)[:20])
    (output / "SOURCE_INVENTORY.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ["whiskey", "vodka", "aexis", "archive", "output"]:
        parser.add_argument("--" + field, type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(inventory(**vars(args)), indent=2))
