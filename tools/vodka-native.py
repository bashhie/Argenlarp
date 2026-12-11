"""Pinned VODKA-derived argenlarp.exe provenance and portable packaging.

This pipeline never invokes or packages the root ArgenLARP runtime. Source and
binary ZIPs require the exact source-bound launcher/runtime pair. Unverified
gameplay requires an explicit option and remains recorded as BLOCKED.
All outputs must be outside the source tree.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import re
import shutil
import subprocess
import zipfile
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM = ROOT / "upstream/vodka"
COMMIT = "901ec6ca149c3440dbd732abfc98f64d00438ffe"
TAG = "v0.5.4"
URL = "https://github.com/skuza-oss/vodka.git"
OFFICIAL_ZIP = "390db9da2c6b7a8dfd61b92788b3648462d8c8716c157499d5423fb32dea4381"
OFFICIAL_EXE = "a1cdb4bcc922100ee138f37417f5cfd5a1d8b52086bb39308131bcde8b663f77"
EXECUTABLE = "argenlarp.exe"
CLI_VERSION = "argenlarp 0.5.4+argenlarp.f10"
INTEGRATION = ROOT / "argenlarp-integration/f10-integration"
FORBIDDEN = {"larp.exe", "vodka.exe", "vodka-launcher.exe", "larp-launcher.exe"}


def now():
    return datetime.now(timezone.utc).isoformat()


def sha(file: Path):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def git(*args):
    return subprocess.check_output(["git", "-C", str(UPSTREAM), *args]).decode("utf-8").strip()


def pristine():
    assert git("remote", "get-url", "origin").removesuffix(".git") == URL.removesuffix(".git")
    assert git("rev-parse", "HEAD") == COMMIT
    assert git("rev-parse", TAG + "^{}") == COMMIT
    assert not git("status", "--porcelain=v1", "--untracked-files=all"), "Upstream source changed"
    git("diff", "--exit-code")
    git("diff", "--cached", "--exit-code")
    return {"repository": URL, "tag": TAG, "commit": COMMIT, "state": "detached" if not git("branch", "--show-current") else git("branch", "--show-current"), "status": "clean", "license": "GPL-3.0-or-later", "verified_utc": now()}


def external(path: Path):
    path = path.resolve()
    assert not path.is_relative_to(ROOT), "Outputs must be outside the development source tree"
    return path


def write_json(path: Path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def derived(worktree: Path):
    pristine()
    worktree = worktree.resolve()
    assert worktree != UPSTREAM.resolve(), "Never patch the official checkout"
    run = lambda *args: subprocess.check_output(["git", "-C", str(worktree), *args]).decode("utf-8").strip()
    assert run("rev-parse", "HEAD") == COMMIT
    record = json.loads((INTEGRATION / "port-provenance.json").read_text(encoding="utf-8"))
    assert record["upstream_commit"] == COMMIT and record["runtime_executable"] == EXECUTABLE
    assert sha(INTEGRATION / record["patch"]) == record["patch_sha256"]
    expected = record["source_files"]
    # Verify every tracked upstream byte, plus the exact authorized additions.
    unchanged = []
    for entry in run("ls-tree", "-r", "HEAD").splitlines():
        metadata, name = entry.split("\t", 1)
        mode, kind, oid = metadata.split()
        assert kind == "blob", f"Unsupported source entry: {name}"
        file = worktree / name
        assert file.is_file() and not file.is_symlink(), f"Missing source input: {name}"
        if name in expected:
            assert hashlib.sha256(file.read_bytes().replace(b"\r\n", b"\n")).hexdigest() == expected[name], f"Integration input differs: {name}"
        else:
            unchanged.append((name, oid))
    actual = subprocess.check_output(["git", "-C", str(worktree), "hash-object", "--stdin-paths"], input=("\n".join(name for name, _ in unchanged) + "\n").encode()).decode().splitlines()
    assert len(actual) == len(unchanged)
    for (name, oid), digest in zip(unchanged, actual):
        assert digest == oid, f"Unauthorized upstream source edit: {name}"
    for name, digest in expected.items():
        assert hashlib.sha256((worktree / name).read_bytes().replace(b"\r\n", b"\n")).hexdigest() == digest, f"Integration input differs: {name}"
    additions = run("ls-files", "--others", "--exclude-standard").splitlines()
    assert set(additions) <= set(expected), f"Unexpected derived sources: {additions}"
    assert not run("diff", "--cached", "--name-only"), "Derived index must match the source pin"
    return record


def validate_runtime(runtime: Path):
    manifest = json.loads((runtime / "runtime-manifest.json").read_text(encoding="utf-8"))
    port = json.loads((INTEGRATION / "port-provenance.json").read_text(encoding="utf-8"))
    assert manifest["runtime_executable"] == EXECUTABLE and manifest["runtime_commit"] == COMMIT
    assert manifest["runtime_provider"] == "vodka" and manifest["runtime_version"] == "0.5.4"
    assert manifest["origin"] == "derived-source-build" and manifest["f10_integration"] is True
    assert manifest["integration_patch_sha256"] == port["patch_sha256"]
    assert manifest["cli_version"] == CLI_VERSION
    assert sha(runtime / EXECUTABLE) == manifest["runtime_sha256"]
    assert not any(p.name.lower() in FORBIDDEN for p in runtime.rglob("*")), "Foreign runtime in product layout"
    seen = set()
    for member in manifest["dependency_manifest"]:
        name = member["path"]
        assert not Path(name).is_absolute() and ".." not in Path(name).parts and ":" not in name and "\\" not in name
        assert name.lower() not in seen, "Duplicate runtime member"
        seen.add(name.lower())
        file = runtime / name
        assert file.resolve().is_relative_to(runtime.resolve())
        assert file.stat().st_size == member["bytes"] and sha(file) == member["sha256"], name
    assert {p.relative_to(runtime).as_posix().lower() for p in runtime.rglob("*") if p.is_file()} == seen | {"runtime-manifest.json"}
    return manifest


def stage(args):
    provenance = pristine()
    port = derived(args.worktree)
    payload = args.payload.resolve()
    output = external(args.output)
    assert not output.exists(), "Use a new staging folder; existing files are retained"
    exe = payload / EXECUTABLE
    data = exe.read_bytes()
    pe = int.from_bytes(data[60:64], "little")
    assert data[:2] == b"MZ" and data[pe:pe + 6] == b"PE\0\0\x64\x86"
    markers = sorted(set(x.decode() for x in re.findall(rb"VODKA-BUILD-ID:([0-9a-f]{12}-\d{14});", data)))
    assert len(markers) == 1 and markers[0].startswith(COMMIT[:12] + "-")
    assert b"ARGENLARP-INTEGRATION:" + port["patch_sha256"].encode() + b";" in data
    build_record = json.loads((payload / "argenlarp-runtime-build.json").read_text(encoding="utf-8-sig"))
    assert build_record["runtime_sha256"] == sha(exe) and build_record["patch_sha256"] == port["patch_sha256"]
    assert build_record["exit_code"] == 0 and build_record["f10_integration"] is True
    assert build_record["build_id"] == markers[0] and build_record["upstream_commit"] == COMMIT
    output.mkdir(parents=True)
    shutil.copy2(exe, output / EXECUTABLE)
    shutil.copy2(payload / "argenlarp-runtime-build.json", output / "argenlarp-runtime-build.json")
    shader_dir = args.worktree / "target/shader-replace"
    assert shader_dir.is_dir()
    shaders = list(shader_dir.iterdir())
    assert shaders and all(re.fullmatch(r"[0-9a-f]{16}\.(compute|pixel|vertex|mesh)\.(dxil|views|interface)", p.name) for p in shaders)
    shutil.copytree(shader_dir, output / "shader-replace")
    # Exact upstream-script output only, with its publisher license files.
    upstream_pins = {
        (name.lower(), digest.lower())
        for name, digest in re.findall(
            r"New-RuntimeFile '([^']+)' '([0-9a-fA-F]{64})'",
            (UPSTREAM / "scripts/get-runtimes.ps1").read_text(encoding="utf-8-sig"),
        )
    }
    # The portable baseline uses FSR. NVIDIA SDK components stay optional and
    # are installed on request under their publisher terms, not redistributed
    # merely because they were downloaded on the build machine.
    for name in ("D3D12", "fsr", "SDL3.dll", "sdl3-license.txt"):
        source = args.dependencies / name
        assert source.exists(), f"Verified dependency is missing: {name}"
        for member in source.rglob("*") if source.is_dir() else [source]:
            if member.is_file():
                assert (member.name.lower(), sha(member)) in upstream_pins, f"Dependency differs from pinned upstream manifest: {member.name}"
        if source.is_dir():
            shutil.copytree(source, output / name)
        else:
            shutil.copy2(source, output / name)
    for name in ("LICENSE", "README.md", "CHANGELOG.md"):
        shutil.copy2(UPSTREAM / name, output / ("VODKA-" + name))
    (output / "licenses").mkdir()
    for source, name in (("crates/larp-gpu/d3d12ma/LICENSE.txt", "D3D12MA-LICENSE.txt"), ("crates/larp-gpu/d3d12ma/NOTICES.txt", "D3D12MA-NOTICES.txt"), ("crates/larp-ultrawide/CREDITS.txt", "VI-Ultrawide-CREDITS.txt")):
        shutil.copy2(UPSTREAM / source, output / "licenses" / name)
    (output / "scripts").mkdir()
    shutil.copy2(UPSTREAM / "scripts/get-runtimes.ps1", output / "scripts/get-runtimes.ps1")
    entries = []
    for file in sorted(output.rglob("*")):
        if file.is_file():
            relative = file.relative_to(output).as_posix()
            entries.append({"path": relative, "bytes": file.stat().st_size, "sha256": sha(file), "required": True})
    manifest = {
        "integration": "ArgenLARP", "integration_version": "2.0.0-rc.1", "configuration_schema": 1,
        "runtime_provider": "vodka", "runtime_version": "0.5.4", "runtime_commit": COMMIT,
        "runtime_tag": TAG, "runtime_executable": EXECUTABLE, "package_path": "runtime/argenlarp.exe", "runtime_sha256": sha(output / EXECUTABLE),
        "cli_version": CLI_VERSION, "target_architecture": "x86_64-pc-windows-msvc",
        "origin": "derived-source-build", "build_id": markers[0], "upstream": provenance,
        "integration_patch_sha256": port["patch_sha256"], "f10_integration": True, "runtime_binary_is_pristine": False,
        "dependency_manifest": entries, "verification_timestamp": now(),
    }
    write_json(output / "runtime-manifest.json", manifest)
    validate_runtime(output)
    print(json.dumps({"runtime": str(output / EXECUTABLE), "sha256": manifest["runtime_sha256"], "build_id": markers[0]}, indent=2))


def validate_zip(file: Path):
    with zipfile.ZipFile(file) as archive:
        names = archive.namelist()
        assert len(names) == len(set(n.lower() for n in names)), "Duplicate ZIP entries"
        assert all(not Path(n).is_absolute() and ".." not in Path(n).parts and "\\" not in n and ":" not in n for n in names)
        assert archive.testzip() is None, "CRC failure"


def validate_gameplay(gate, runtime, launcher, manifest, allow_unverified=False):
    verified = gate.get("status") == "VERIFIED IN GAME"
    assert verified or (allow_unverified and gate.get("status") == "BLOCKED" and gate.get("reason")), "Gameplay validation must pass before packaging unless explicitly delivered as BLOCKED"
    assert gate["runtime_sha256"] == sha(runtime / EXECUTABLE) == manifest["runtime_sha256"]
    assert gate["launcher_sha256"] == sha(launcher)
    assert gate["integration_patch_sha256"] == manifest["integration_patch_sha256"]
    if verified:
        assert Path(gate["process_image_path"]).name.lower() == EXECUTABLE
        for name in ("process_image_verified", "gameplay", "movement", "camera", "f10", "f9", "settings_persistence", "normal_shutdown", "relaunch"):
            assert gate.get(name) is True, f"Gameplay gate incomplete: {name}"


def package(args):
    pristine()
    runtime = args.runtime.resolve()
    launcher = args.launcher.resolve()
    gate = json.loads(args.gameplay.read_text(encoding="utf-8"))
    manifest = json.loads((runtime / "runtime-manifest.json").read_text(encoding="utf-8"))
    assert gate.get("status") == "VERIFIED IN GAME" or getattr(args, "allow_unverified_gameplay", False), "Gameplay validation must pass before packaging"
    manifest = validate_runtime(runtime)
    assert launcher.name == "argenlarp-launcher.exe"
    validate_gameplay(gate, runtime, launcher, manifest, getattr(args, "allow_unverified_gameplay", False))
    build = json.loads((launcher.parent / "vodka-launcher-build.json").read_text(encoding="utf-8-sig"))
    assert build["exitCode"] == 0 and build["launcherSha256"].lower() == sha(launcher)
    assert build["runtimeSha256"].lower() == manifest["runtime_sha256"]
    assert build["runtimeManifestSha256"].lower() == sha(runtime / "runtime-manifest.json")
    for digest in (manifest["runtime_sha256"], build["runtimeManifestSha256"].lower()):
        assert digest.encode() in launcher.read_bytes(), "Launcher lacks its approved runtime identity"
    notes = (ROOT / "RELEASE_NOTES.md").read_text(encoding="utf-8")
    assert "ArgenLARP — Native UI Redesign & Runtime Integration" in notes
    if gate["status"] == "BLOCKED":
        assert "Gameplay validation: **BLOCKED**" in notes
    output = external(args.output)
    assert not output.exists(), "Use a new release folder"
    output.mkdir(parents=True)
    source = output / "ArgenLARP-Source.zip"
    release = output / "ArgenLARP-Release.zip"
    spec = importlib.util.spec_from_file_location("source_package", ROOT / "tools/package-release.py")
    sources = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(sources)
    with tempfile.TemporaryDirectory(prefix="argenlarp-source-", dir=output.parent) as temporary:
        tree, _ = sources.make_source(Path(temporary))
        source_manifest_path = tree / "SOURCE-MANIFEST.json"
        source_manifest = json.loads(source_manifest_path.read_text(encoding="utf-8"))
        source_manifest["releaseIdentity"] = {
            "runtimeSha256": manifest["runtime_sha256"], "launcherSha256": sha(launcher),
            "runtimeManifestSha256": sha(runtime / "runtime-manifest.json"),
            "integrationPatchSha256": manifest["integration_patch_sha256"],
            "runtimeBuildId": manifest["build_id"], "gameplayStatus": gate["status"],
            "sourceBranch": subprocess.check_output(["git", "branch", "--show-current"], cwd=ROOT, text=True).strip(),
            "sourceHasUncommittedChanges": bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT)),
        }
        write_json(source_manifest_path, source_manifest)
        source_manifest_bytes = source_manifest_path.read_bytes()
        with zipfile.ZipFile(source, "x", zipfile.ZIP_DEFLATED) as archive:
            for file in sorted(tree.rglob("*")):
                if file.is_file():
                    archive.write(file, "ARGENLARP-SOURCE/" + file.relative_to(tree).as_posix())
    with zipfile.ZipFile(release, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(launcher, "ArgenLARP/argenlarp-launcher.exe")
        for file in sorted(runtime.rglob("*")):
            if file.is_file():
                assert file.name.lower() not in FORBIDDEN
                archive.write(file, "ArgenLARP/runtime/" + file.relative_to(runtime).as_posix())
        archive.write(ROOT / "LICENSE", "ArgenLARP/licenses/ArgenLARP-GPL-3.0.txt")
        archive.writestr("ArgenLARP/docs/README.md", sources.sanitized_text(ROOT / "argenlarp-integration/README.md"))
        archive.writestr("ArgenLARP/README.md", "# ArgenLARP 2.0.0-rc.1\n\nExtract the entire archive to a writable folder and run `argenlarp-launcher.exe`. Keep `runtime/` beside it; the launcher discovers and verifies `runtime/argenlarp.exe` without a development checkout. Select your own supported game in Play. Game files are not included.\n\nPrerequisites: Windows x64, an x86-64-v3 CPU, Direct3D 12 GPU, Microsoft Visual C++ x64 runtime and Microsoft Edge WebView2 Runtime. Install the latter two from Microsoft if absent. Agility 1.620.2, SDL3 3.4.20, AMD FidelityFX 2.4.0 and replacement shaders are bundled. DLSS/Streamline are optional separate publisher downloads.\n\nDefault launcher preferences are embedded; a fresh launch creates preferences under LocalAppData/ArgenLARP. Runtime data and caches default to LocalAppData/ArgenLARP/VODKA/0.5.4. Choose separate folders in the launcher if desired. `config/settings-defaults.ini` documents the native defaults; the runtime creates title-specific settings and bindings on demand. Frame Generation should remain off for this candidate. Never copy a personal launcher-config.json into this package.\n\nF9 opens diagnostics. F10 opens settings; Apply persists the draft, Cancel discards it. Read RELEASE_NOTES.md and VALIDATION.json for the exact build/test scope and remaining gameplay limitations. Keep the accompanying ArgenLARP-Source.zip for corresponding source and build instructions.\n")
        archive.writestr("ArgenLARP/THIRD-PARTY-NOTICES.md", sources.sanitized_text(ROOT / "THIRD_PARTY_NOTICES.md"))
        archive.writestr("ArgenLARP/RELEASE_NOTES.md", notes)
        archive.writestr("ArgenLARP/SOURCE-MANIFEST.json", source_manifest_bytes)
        archive.writestr("ArgenLARP/VALIDATION.json", json.dumps(gate, indent=2) + "\n")
        archive.write(ROOT / "argenlarp-integration/settings-defaults.ini", "ArgenLARP/config/settings-defaults.ini")
        archive.write(ROOT / "launcher/ATTRIBUTION.md", "ArgenLARP/licenses/launcher-ATTRIBUTION.md")
        archive.write(ROOT / "launcher/src/fonts/OFL.txt", "ArgenLARP/licenses/Archivo-OFL.txt")
        archive.write(UPSTREAM / "crates/larp-gpu/src/nis/LICENSE.txt", "ArgenLARP/licenses/NIS-LICENSE.txt")
        for file in sorted((ROOT / "licenses").rglob("*")):
            if file.is_file() and file.suffix.lower() in {".md", ".txt"}:
                archive.writestr("ArgenLARP/licenses/" + file.relative_to(ROOT / "licenses").as_posix(), sources.sanitized_text(file))
        archive.writestr("ArgenLARP/VERSION.txt", "ArgenLARP 2.0.0-rc.1\nVODKA v0.5.4\n" + COMMIT + "\n")
        archive.writestr("ArgenLARP/CORRESPONDING-SOURCE.txt", "Complete corresponding source and build scripts: accompanying ArgenLARP-Source.zip.\nSource snapshot SHA-256: " + source_manifest["sourceSnapshotSha256"] + "\nVODKA upstream: " + URL + "\nExact revision: " + COMMIT + "\n")
    with zipfile.ZipFile(release) as archive:
        members = {name.removeprefix("ArgenLARP/"): hashlib.sha256(archive.read(name)).hexdigest() for name in archive.namelist()}
    with zipfile.ZipFile(release, "a", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("ArgenLARP/SHA256SUMS.txt", "".join(f"{digest}  {name}\n" for name, digest in sorted(members.items())))
    for file in (source, release):
        validate_zip(file)
    extraction = output / "Clean extraction with spaces"
    with zipfile.ZipFile(release) as archive:
        archive.extractall(extraction)
    assert sha(extraction / "ArgenLARP/runtime/argenlarp.exe") == manifest["runtime_sha256"]
    assert sha(extraction / "ArgenLARP/argenlarp-launcher.exe") == sha(launcher)
    hashes = {file.name: {"sha256": sha(file), "bytes": file.stat().st_size} for file in (source, release)}
    write_json(output / "archive-validation.json", {"status": "TESTED", "crc": True, "extraction": str(extraction), "archives": hashes, "extracted_package_gameplay": "BLOCKED until separately executed", "timestamp": now()})
    (output / "ARGENLARP-SHA256SUMS.txt").write_text("".join(f"{record['sha256']}  {name}\n" for name, record in hashes.items()), encoding="ascii")
    print(json.dumps(hashes, indent=2))


def main(default_command=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    stage_parser = sub.add_parser("stage-runtime")
    stage_parser.add_argument("--payload", type=Path, required=True)
    stage_parser.add_argument("--worktree", type=Path, required=True)
    stage_parser.add_argument("--dependencies", type=Path, required=True)
    stage_parser.add_argument("--output", type=Path, required=True)
    stage_parser.set_defaults(run=stage)
    verify_parser = sub.add_parser("verify-derived")
    verify_parser.add_argument("--worktree", type=Path, required=True)
    verify_parser.set_defaults(run=lambda args: print(json.dumps(derived(args.worktree), indent=2)))
    runtime_parser = sub.add_parser("verify-runtime")
    runtime_parser.add_argument("--runtime", type=Path, required=True)
    runtime_parser.set_defaults(run=lambda args: print(json.dumps(validate_runtime(args.runtime), indent=2)))
    package_parser = sub.add_parser("package")
    for name in ("runtime", "launcher", "gameplay", "output"):
        package_parser.add_argument("--" + name, type=Path, required=True)
    package_parser.add_argument("--allow-unverified-gameplay", action="store_true", help="Deliver a candidate with explicitly BLOCKED gameplay evidence; all binary/source identity checks remain required")
    package_parser.set_defaults(run=package)
    args = parser.parse_args(([default_command] + sys.argv[1:]) if default_command else None)
    args.run(args)


if __name__ == "__main__":
    main()
