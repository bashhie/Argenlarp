"""Collect notices from the locked Windows x64 normal dependency graph."""
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
packages = {}
for manifest, name in [("Cargo.toml", "larp"), ("launcher/src-tauri/Cargo.toml", "argenlarp-launcher")]:
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--manifest-path", manifest, "--format-version", "1", "--locked", "--offline", "--filter-platform", "x86_64-pc-windows-msvc"],
        cwd=ROOT, encoding="utf-8",
    ))
    by_id = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    todo = [p["id"] for p in metadata["packages"] if p["name"] == name]
    seen = set()
    while todo:
        identity = todo.pop()
        if identity in seen:
            continue
        seen.add(identity)
        for dependency in nodes[identity]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                todo.append(dependency["pkg"])
    for identity in seen:
        package = by_id[identity]
        if package["source"]:
            packages[identity] = package

lines = ["# Rust dependency notices", "", "Windows x64 normal dependencies from both Cargo lockfiles. Notice text only; no development tools or additional runtime DLLs are included.", ""]
missing = []
for package in sorted(packages.values(), key=lambda p: (p["name"], p["version"])):
    directory = Path(package["manifest_path"]).parent
    files = [p for p in directory.iterdir() if p.is_file() and re.match(r"(?i)^(license|licence|copying|notice|copyright)([-_.]|$)", p.name)]
    for subfolder in ["licenses", "LICENSES", "c_src/mimalloc"]:
        candidate = directory / subfolder
        if candidate.is_dir():
            files.extend(p for p in candidate.rglob("*") if p.is_file() and re.match(r"(?i)^(license|licence|copying|notice|copyright)([-_.]|$)", p.name))
    lines.extend([f"## {package['name']} {package['version']}", "", f"License: {package['license']}", f"Upstream: {package['repository'] or 'See Cargo.lock registry reference'}", ""])
    if not files:
        fallback = ROOT / "licenses/upstream" / f"{package['name']}-{package['version']}.txt"
        if fallback.is_file():
            lines.extend(["Notice recovered from the recorded upstream revision:", "", fallback.read_text(encoding="utf-8"), ""])
        else:
            missing.append(f"{package['name']} {package['version']}")
    for file in sorted(set(files)):
        lines.extend([f"Notice: {file.relative_to(directory).as_posix()}", "", file.read_text(encoding="utf-8"), ""])
(ROOT / "licenses/RUST-DEPENDENCIES.md").write_text("\n".join(lines), encoding="utf-8", newline="\n")

frontend = ["# Frontend dependency notices", ""]
for name in ["@tauri-apps/api", "@tauri-apps/plugin-dialog"]:
    directory = ROOT / "launcher/node_modules" / name
    package = json.loads((directory / "package.json").read_text(encoding="utf-8"))
    frontend.extend([f"## {name} {package['version']}", "", f"License: {package['license']}", ""])
    notices = [p for p in directory.iterdir() if p.is_file() and re.match(r"(?i)^(license|notice|copyright)([-_.]|$)", p.name)]
    if not notices:
        missing.append(name)
    for file in sorted(notices):
        frontend.extend([f"Notice: {file.name}", "", file.read_text(encoding="utf-8"), ""])
(ROOT / "licenses/FRONTEND-DEPENDENCIES.md").write_text("\n".join(frontend), encoding="utf-8", newline="\n")
print(json.dumps({"rustDependencies": len(packages), "frontendDependencies": 2, "missingNotices": missing}, indent=2))
if missing:
    raise SystemExit("Inspect missing upstream notices before delivery")
