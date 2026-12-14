"""Stage and independently verify an ArgenLARP runtime/launcher candidate pair.

The archive contains only the committed product source, exact committed runtime
source, the launcher, and hash-bound runtime files. It never reads game, save,
settings, shader-cache, or pipeline-cache data.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import struct
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[2]
UPSTREAM = "88d765f726927340520885a15d95ec960cc3e2ce"
PRODUCT_VERSION = "2.0.0-rc.1"
RUNTIME_CLI = "argenlarp 0.6.0+argenlarp.perf-dev"
RUNTIME = "argenlarp.exe"
LAUNCHER = "argenlarp-launcher.exe"
FORBIDDEN = {"larp.exe", "vodka.exe", "vodka-launcher.exe", "larp-launcher.exe"}
RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1, 10)), *(f"LPT{i}" for i in range(1, 10))}


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def git(root: Path, *args: str) -> str:
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()


def new_output(path: Path) -> Path:
    result = path.resolve()
    if result == ROOT or result.is_relative_to(ROOT):
        raise ValueError("Release artifacts must be written outside the source checkout")
    if result.exists():
        raise FileExistsError(f"Existing release evidence is preserved: {result}")
    return result


def members(root: Path) -> dict[str, dict]:
    return {path.relative_to(root).as_posix(): {"bytes": path.stat().st_size, "sha256": sha(path)}
            for path in sorted(root.rglob("*")) if path.is_file()}


def validate_pe(path: Path) -> None:
    raw = path.read_bytes()
    if len(raw) < 0x40 or raw[:2] != b"MZ":
        raise ValueError(f"Not a Windows executable: {path}")
    offset = struct.unpack_from("<I", raw, 0x3c)[0]
    if offset + 26 > len(raw) or raw[offset:offset + 4] != b"PE\0\0":
        raise ValueError(f"Malformed PE header: {path}")
    machine = struct.unpack_from("<H", raw, offset + 4)[0]
    optional = struct.unpack_from("<H", raw, offset + 24)[0]
    if machine != 0x8664 or optional != 0x20b:
        raise ValueError(f"Expected an x64 PE32+ executable: {path}")


def pin_runtime(directory: Path) -> tuple[dict, dict]:
    manifest_path = directory / "runtime-manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8-sig"))
    required = {"configuration_schema": 1, "runtime_provider": "vodka", "runtime_version": "0.6.0",
        "runtime_commit": UPSTREAM, "runtime_tag": "v0.6.0", "runtime_executable": RUNTIME,
        "cli_version": RUNTIME_CLI, "target_architecture": "x86_64-pc-windows-msvc",
        "origin": "derived-source-build", "f10_integration": True, "runtime_binary_is_pristine": False}
    for key, expected in required.items():
        if manifest.get(key) != expected:
            raise ValueError(f"Runtime manifest has the wrong {key}: {manifest.get(key)!r}")
    for key in ["source_commit", "source_tree"]:
        if not re.fullmatch(r"[a-f0-9]{40}", manifest.get(key, "")):
            raise ValueError(f"Runtime manifest has an invalid {key}")
    for key in ["runtime_sha256", "integration_patch_sha256"]:
        if not re.fullmatch(r"[a-f0-9]{64}", manifest.get(key, "")):
            raise ValueError(f"Runtime manifest has an invalid {key}")
    if not (directory / RUNTIME).is_file() or sha(directory / RUNTIME) != manifest["runtime_sha256"]:
        raise ValueError("Runtime executable does not match its manifest")
    validate_pe(directory / RUNTIME)
    blob = (directory / RUNTIME).read_bytes()
    markers = [f"ARGENLARP-INTEGRATION:{manifest['integration_patch_sha256']};",
        f"ARGENLARP-PERFORMANCE:{manifest['source_commit']};",
        f"VODKA-BUILD-ID:{manifest['build_id']};"]
    if any(value.encode() not in blob for value in markers):
        raise ValueError("Runtime executable is missing a manifest-bound build marker")
    files = members(directory)
    declared = {}
    for entry in manifest.get("dependency_manifest", []):
        relative = PurePosixPath(entry["path"])
        if relative.is_absolute() or ".." in relative.parts or "\\" in entry["path"]:
            raise ValueError("Runtime manifest contains an unsafe member path")
        name = relative.as_posix()
        if name in declared or name not in files or files[name] != {"bytes": entry["bytes"], "sha256": entry["sha256"]}:
            raise ValueError(f"Runtime dependency differs from the manifest: {name}")
        declared[name] = files[name]
    if set(files) != set(declared) | {"runtime-manifest.json"}:
        raise ValueError("Runtime tree contains files outside its exact dependency manifest")
    if len([name for name in files if name.endswith(".dxil")]) < 100:
        raise ValueError("Compiled runtime replacement set is incomplete")
    return manifest, files


def pin_launcher(runtime: dict, launcher: Path, build_record: Path) -> dict:
    validate_pe(launcher)
    record = json.loads(build_record.read_text(encoding="utf-8-sig"))
    expected = {"status": "TESTED", "launcher": LAUNCHER,
        "runtime_source_commit": runtime["source_commit"], "runtime_source_tree": runtime["source_tree"],
        "runtime_sha256": runtime["runtime_sha256"]}
    for key, value in expected.items():
        if record.get(key) != value:
            raise ValueError(f"Launcher build record differs from the candidate pair: {key}")
    if record.get("launcher_sha256") != sha(launcher):
        raise ValueError("Launcher executable differs from its build record")
    if record.get("runtime_manifest_sha256") != runtime["_manifest_sha256"]:
        raise ValueError("Launcher was not bound to the exact runtime manifest")
    if record.get("launcher_source_commit") != git(ROOT, "rev-parse", "HEAD"):
        raise ValueError("Launcher was built from another product source commit")
    if record.get("launcher_source_tree") != git(ROOT, "rev-parse", "HEAD^{tree}"):
        raise ValueError("Launcher was built from another product source tree")
    return record


def add_zip(archive: zipfile.ZipFile, name: str, data: bytes) -> None:
    normalized = PurePosixPath(name)
    if normalized.is_absolute() or ".." in normalized.parts or "\\" in name:
        raise ValueError(f"Unsafe release member: {name}")
    info = zipfile.ZipInfo(name, date_time=(2026, 12, 12, 0, 0, 0))
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3
    info.external_attr = (stat.S_IFREG | 0o644) << 16
    archive.writestr(info, data)


def runtime_inventory(runtime: Path, pinned: dict) -> dict[str, dict]:
    result = {}
    for name, entry in pinned.items():
        path = runtime / PurePosixPath(name)
        if Path(name).name.lower() in FORBIDDEN:
            raise ValueError(f"Foreign executable in candidate runtime: {name}")
        result[name] = {**entry, "path": path}
    result["runtime-manifest.json"] = {"path": runtime / "runtime-manifest.json",
        "bytes": (runtime / "runtime-manifest.json").stat().st_size, "sha256": sha(runtime / "runtime-manifest.json")}
    return result


def stage_source_manifest(source_module, stage: Path) -> tuple[Path, dict]:
    folder, hashes = source_module.make_source(stage)
    # make_source's second return value is the flat file inventory, whereas
    # SOURCE-MANIFEST.json carries the provenance and nested inventory.
    manifest = json.loads((folder / "SOURCE-MANIFEST.json").read_text(encoding="utf-8"))
    if manifest.get("files") != hashes:
        raise ValueError("Source staging inventory differs from its provenance manifest")
    return folder, manifest


def verify_archive(archive_path: Path, destination: Path, root_name: str, expected: dict[str, str]) -> dict:
    destination.mkdir(parents=True, exist_ok=False)
    with zipfile.ZipFile(archive_path) as archive:
        infos = archive.infolist()
        names = [info.filename for info in infos]
        if not names or len(names) != len(set(name.casefold() for name in names)):
            raise ValueError("Release archive has empty or ambiguous member names")
        if archive.testzip() is not None:
            raise ValueError("Release archive CRC verification failed")
        for info in infos:
            name = info.filename
            parts = name.split("/")
            if parts[0] != root_name or any(p in {"", ".", ".."} for p in parts):
                raise ValueError(f"Invalid release archive path: {name}")
            if any(re.search(r'[<>:"|?*\x00-\x1f]', p) or p != p.rstrip(" .") or p.split(".")[0].upper() in RESERVED for p in parts):
                raise ValueError(f"Path is invalid on Windows: {name}")
            if info.is_dir() or info.flag_bits & 1 or stat.S_ISLNK(info.external_attr >> 16):
                raise ValueError(f"Unexpected directory, encrypted or linked entry: {name}")
            data = archive.read(info)
            if len(data) != info.file_size:
                raise ValueError(f"Archive length mismatch: {name}")
            relative = name[len(root_name) + 1:]
            expected_hash = expected.get(relative)
            if expected_hash is None or hashlib.sha256(data).hexdigest() != expected_hash:
                raise ValueError(f"Archive inventory or hash mismatch: {name}")
        if {name[len(root_name) + 1:] for name in names} != set(expected):
            raise ValueError("Archive is missing or adding unmanifested members")
        archive.extractall(destination)
    extracted = destination / root_name
    for name, digest in expected.items():
        if sha(extracted / PurePosixPath(name)) != digest:
            raise ValueError(f"Extracted member hash mismatch: {name}")
    return {"status": "TESTED", "archive_sha256": sha(archive_path), "archive_bytes": archive_path.stat().st_size,
        "members": len(expected), "extraction": str(extracted), "paths_with_spaces": "candidate output path must include spaces" in str(extracted).lower()}


def package(runtime: Path, launcher: Path, launcher_record: Path, validation: Path,
            runtime_source: Path, output: Path) -> dict:
    output = new_output(output)
    runtime, launcher, launcher_record, validation, runtime_source = [p.resolve() for p in
        (runtime, launcher, launcher_record, validation, runtime_source)]
    if git(ROOT, "status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("Commit exact product source before packaging")
    if git(runtime_source, "status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("Commit exact runtime source before packaging")
    runtime_commit = git(runtime_source, "rev-parse", "HEAD")
    runtime_tree = git(runtime_source, "rev-parse", "HEAD^{tree}")
    product_commit, product_tree = git(ROOT, "rev-parse", "HEAD"), git(ROOT, "rev-parse", "HEAD^{tree}")
    gate = json.loads(validation.read_text(encoding="utf-8-sig"))
    if gate.get("gameplay") != "BLOCKED" or not gate.get("reason"):
        raise ValueError("Candidate delivery requires the exact blocked gameplay reason; never infer gameplay verification")
    manifest, dependencies = pin_runtime(runtime)
    if manifest["source_commit"] != runtime_commit or manifest["source_tree"] != runtime_tree:
        raise ValueError("Runtime source checkout does not match the executable manifest")
    manifest["_manifest_sha256"] = sha(runtime / "runtime-manifest.json")
    launcher_identity = pin_launcher(manifest, launcher, launcher_record)
    source_tool = ROOT / "tools/package-release.py"
    spec = importlib.util.spec_from_file_location("argenlarp_source_package", source_tool)
    source_module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(source_module)
    runtime_files = subprocess.check_output(["git", "-C", str(runtime_source), "ls-files", "-z"]).split(b"\0")
    runtime_hashes = {}
    for encoded in runtime_files:
        if not encoded:
            continue
        relative = encoded.decode("utf-8")
        file = runtime_source / relative
        if not file.is_file() or file.is_symlink():
            raise ValueError(f"Runtime source checkout contains a missing or linked member: {relative}")
        runtime_hashes[relative] = sha(file)
    if not runtime_hashes:
        raise ValueError("Runtime source checkout is empty")
    product_paths = source_module.source_paths()
    root_user = Path.home().as_posix().encode().lower()
    source_hashes, release_files = {}, {}
    output.mkdir(parents=True)
    source_zip = output / "ArgenLARP-Source.zip"
    release_zip = output / "ArgenLARP-Engineering-Release.zip"
    source_stage = output / "source-stage"
    source_stage.mkdir()
    source_folder, initial = stage_source_manifest(source_module, source_stage)
    initial["runtimeSource"] = dict(source_commit=runtime_commit, source_tree=runtime_tree,
        file_count=len(runtime_hashes), files=runtime_hashes,
        snapshot_sha256=hashlib.sha256(json.dumps(runtime_hashes, sort_keys=True).encode()).hexdigest())
    runtime_names = set()
    for relative, digest in runtime_hashes.items():
        source_name = "argenlarp-runtime-source/" + relative
        runtime_names.add(source_name)
        destination = source_folder / source_name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(runtime_source / relative, destination)
        if sha(destination) != digest:
            raise ValueError(f"Copied runtime source differs: {relative}")
    initial["releaseIdentity"] = dict(product="ArgenLARP", product_version=PRODUCT_VERSION,
        product_source_commit=product_commit, product_source_tree=product_tree,
        runtime_cli_version=manifest["cli_version"], runtime_source_commit=runtime_commit,
        runtime_source_tree=runtime_tree, runtime_sha256=manifest["runtime_sha256"],
        launcher_sha256=sha(launcher), runtime_manifest_sha256=manifest["_manifest_sha256"],
        integration_patch_sha256=manifest["integration_patch_sha256"], gameplay="BLOCKED",
        source_has_uncommitted_changes=False)
    initial["files"] = {name: sha(source_folder / name)
        for name in sorted(set(initial["files"]) | runtime_names)}
    initial["fileSizes"] = {name: (source_folder / name).stat().st_size for name in initial["files"]}
    initial["sourceSnapshotSha256"] = hashlib.sha256(json.dumps(initial["files"], sort_keys=True).encode()).hexdigest()
    source_module.write_json(source_folder / "SOURCE-MANIFEST.json", initial)
    release_notes = (ROOT / "RELEASE_NOTES.md").read_text(encoding="utf-8")
    if "Gameplay validation: **BLOCKED**" not in release_notes or runtime_commit[:7] not in release_notes:
        raise ValueError("Release notes do not identify this exact blocked candidate")
    readme = source_module.sanitized_text(ROOT / "argenlarp-integration/README.md")
    release_files["argenlarp-launcher.exe"] = {"path": launcher, "bytes": launcher.stat().st_size, "sha256": sha(launcher)}
    for name, entry in runtime_inventory(runtime, dependencies).items():
        if Path(name).name.lower() in FORBIDDEN:
            raise ValueError(f"Foreign executable in release: {name}")
        release_files[f"runtime/{name}"] = entry
    text_members = {
        "README.md": ("# ArgenLARP engineering candidate\n\nRun `argenlarp-launcher.exe`. The launcher validates the adjacent runtime manifest and starts the game. This package does not contain game, save, settings, shader-cache or pipeline-cache data.\n", False),
        "RELEASE_NOTES.md": (release_notes, False),
        "VALIDATION.json": (json.dumps(gate, indent=2) + "\n", False),
        "SOURCE-MANIFEST.json": (json.dumps(initial, indent=2) + "\n", False),
        "licenses/ArgenLARP-GPL-3.0.txt": ((ROOT / "LICENSE").read_text(encoding="utf-8"), False),
        "licenses/launcher-ATTRIBUTION.md": (source_module.sanitized_text(ROOT / "launcher/ATTRIBUTION.md"), False),
        "licenses/Archivo-OFL.txt": ((ROOT / "launcher/src/fonts/OFL.txt").read_text(encoding="utf-8"), False),
        "docs/README.md": (readme, False),
        "config/settings-defaults.ini": ((ROOT / "argenlarp-integration/settings-defaults.ini").read_text(encoding="utf-8"), False),
        "licenses/THIRD-PARTY-NOTICES.md": (source_module.sanitized_text(ROOT / "THIRD_PARTY_NOTICES.md"), False),
    }
    for relative, (text, _) in text_members.items():
        data = text.encode("utf-8")
        if root_user and root_user in data.lower():
            raise ValueError(f"Package text contains the builder's local profile: {relative}")
        release_files[relative] = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "data": data}
    if any(Path(name).name.lower() in FORBIDDEN for name in release_files):
        raise ValueError("A foreign executable would replace ArgenLARP product identity")
    source_inventory = {p.relative_to(source_folder).as_posix(): sha(p)
        for p in sorted(source_folder.rglob("*")) if p.is_file() and p.name != "SOURCE-MANIFEST.json"}
    if source_inventory != initial["files"]:
        raise ValueError("Source manifest does not match every product and runtime source file")
    with zipfile.ZipFile(source_zip, "x", zipfile.ZIP_DEFLATED) as archive:
        for relative, digest in sorted(source_inventory.items()):
            data = (source_folder / relative).read_bytes()
            if hashlib.sha256(data).hexdigest() != digest or root_user and root_user in data.lower():
                raise ValueError(f"Source member changed or contains the builder profile: {relative}")
            add_zip(archive, "ARGENLARP-SOURCE/" + relative, data)
        add_zip(archive, "ARGENLARP-SOURCE/SOURCE-MANIFEST.json", (source_folder / "SOURCE-MANIFEST.json").read_bytes())
    with zipfile.ZipFile(release_zip, "x", zipfile.ZIP_DEFLATED) as archive:
        for relative, item in sorted(release_files.items()):
            data = item["data"] if "data" in item else item["path"].read_bytes()
            if len(data) != item["bytes"] or hashlib.sha256(data).hexdigest() != item["sha256"]:
                raise ValueError(f"Release member changed while packaging: {relative}")
            if relative != "runtime/argenlarp.exe" and root_user and root_user in data.lower():
                raise ValueError(f"Release member contains the builder's profile: {relative}")
            add_zip(archive, "ArgenLARP/" + relative, data)
        hash_list = "".join(f"{item['sha256']}  {name}\n" for name, item in sorted(release_files.items()))
        add_zip(archive, "ArgenLARP/SHA256SUMS.txt", hash_list.encode("ascii"))
    release_hashes = {name: item["sha256"] for name, item in release_files.items()}
    source_hashes = {name: sha(source_folder / name) for name in source_inventory}
    source_hashes["SOURCE-MANIFEST.json"] = sha(source_folder / "SOURCE-MANIFEST.json")
    source_expected = {"ARGENLARP-SOURCE/" + name: digest for name, digest in source_hashes.items()}
    release_expected = {"ArgenLARP/" + name: digest for name, digest in release_hashes.items()}
    release_expected["ArgenLARP/SHA256SUMS.txt"] = hashlib.sha256(hash_list.encode()).hexdigest()
    source_check = verify_archive(source_zip, output / "source extraction with spaces", "ARGENLARP-SOURCE", source_hashes)
    release_check = verify_archive(release_zip, output / "release extraction with spaces", "ArgenLARP",
        {name.removeprefix("ArgenLARP/"): digest for name, digest in release_expected.items()})
    extracted_runtime = output / "release extraction with spaces/ArgenLARP/runtime"
    extracted_manifest = json.loads((extracted_runtime / "runtime-manifest.json").read_text(encoding="utf-8"))
    if sha(extracted_runtime / RUNTIME) != extracted_manifest["runtime_sha256"]:
        raise ValueError("Extracted release binary differs from runtime manifest")
    if (extracted_runtime / RUNTIME).read_bytes()[:2] != b"MZ":
        raise ValueError("Extracted release runtime is not a PE image")
    result = dict(status="TESTED", product="ArgenLARP", gameplay="BLOCKED",
        gameplay_reason=gate["reason"], product_source_commit=product_commit, product_source_tree=product_tree,
        runtime_source_commit=runtime_commit, runtime_source_tree=runtime_tree,
        launcher_source_commit=launcher_identity["launcher_source_commit"],
        runtime_cli_version=manifest["cli_version"], runtime_sha256=manifest["runtime_sha256"],
        launcher_sha256=sha(launcher), runtime_manifest_sha256=manifest["_manifest_sha256"],
        integration_patch_sha256=manifest["integration_patch_sha256"], frame_generation="off",
        build_configuration=launcher_identity.get("target"), source_files=len(source_hashes),
        runtime_files=len(dependencies), replacement_dxil=sum(name.endswith(".dxil") for name in dependencies),
        release_files=len(release_files), archives={"source": dict(file="ArgenLARP-Source.zip", sha256=sha(source_zip),
            bytes=source_zip.stat().st_size, **source_check), "release": dict(file="ArgenLARP-Engineering-Release.zip",
            sha256=sha(release_zip), bytes=release_zip.stat().st_size, **release_check)},
        scope="Exact source-bound ArgenLARP launcher/runtime pair. Not a gameplay-verified or performance-certified release.")
    (output / "package-validation.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    sums = f"{sha(source_zip)}  ArgenLARP-Source.zip\n{sha(release_zip)}  ArgenLARP-Engineering-Release.zip\n"
    (output / "ARGENLARP-SHA256SUMS.txt").write_text(sums, encoding="ascii")
    print(json.dumps(result, indent=2))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["runtime", "launcher", "launcher-record", "validation", "runtime-source", "output"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    package(args.runtime, args.launcher, args.launcher_record, args.validation, args.runtime_source, args.output)
