"""Compile every Whiskey HLSL to disposable DXIL; never stage it for gameplay.

DXC validation proves compiler/container acceptance, not compatibility with
ArgenLARP's root signature or image equivalence. Includes and all sidecars are
hashed in the report. The four promoted-interface shaders remain quarantined.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate(source: Path, dxc: Path, output: Path):
    shader_dir = source / "shaders/replace"
    paths=sorted(shader_dir.glob("*.hlsl"))
    if not paths: raise ValueError(f"No replacement shader sources at {shader_dir}; refuse an empty validation")
    output.mkdir(parents=True, exist_ok=False)
    def compile_shader(path):
        stage = path.stem.split(".")[-1]
        profile = {"compute":"cs_6_6", "vertex":"vs_6_6", "pixel":"ps_6_6", "mesh":"ms_6_6"}[stage]
        dest = output / path.with_suffix(".dxil").name
        args = [str(dxc), "-nologo", "-T", profile, "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", str(path), "-Fo", str(dest)]
        started = time.perf_counter()
        result = subprocess.run(args, capture_output=True, text=True)
        sidecars = {ext: sha(path.with_suffix("." + ext)) for ext in ["views","interface","cbvs","srvs","tsrvs","tuavs"] if path.with_suffix("." + ext).is_file()}
        dump = subprocess.run([str(dxc), "-dumpbin", str(dest)], capture_output=True, text=True) if result.returncode == 0 else None
        if dump:
            (output / (path.stem + ".disassembly.txt")).write_text(dump.stdout, encoding="utf-8")
        return dict(source=path.name, source_sha256=sha(path), profile=profile, entry="main", flags=args[1:10],
            status="TESTED" if result.returncode == 0 else "BLOCKED", exit_code=result.returncode,
            wall_seconds=time.perf_counter()-started, dxil_bytes=dest.stat().st_size if dest.is_file() else None,
            dxil_sha256=sha(dest) if dest.is_file() else None, sidecars=sidecars,
            wave_size=re.findall(r"\[WaveSize\(([^)]+)\)\]", path.read_text(encoding="utf-8-sig")),
            dump_exit_code=dump.returncode if dump else None, error=result.stderr,
            root_interface="BLOCKED" if any(ext in sidecars for ext in ["cbvs","srvs","tsrvs","tuavs"]) else "NOT TESTED",
            gameplay="NOT TESTED", performance="NOT TESTED", visual_quality="NOT TESTED")
    with ThreadPoolExecutor(max_workers=2) as pool:
        rows = list(pool.map(compile_shader, paths))
    report = dict(status="TESTED" if all(r["exit_code"] == 0 for r in rows) else "BLOCKED",
        compiler=str(dxc), compiler_sha256=sha(dxc), compiler_version=subprocess.check_output([str(dxc),"--version"],text=True).strip(),
        total=len(rows), compiled=sum(r["exit_code"] == 0 for r in rows),
        includes={p.name:sha(p) for p in shader_dir.glob("*.hlsli")}, shaders=rows,
        scope="DXC compilation and built-in validation only; no shader has been activated")
    (output / "validation.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(json.dumps({k:v for k,v in report.items() if k not in ["shaders","includes"]}))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for field in ["source","dxc","output"]: p.add_argument("--"+field,type=Path,required=True)
    validate(**vars(p.parse_args()))
