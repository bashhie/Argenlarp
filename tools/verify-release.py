"""Independent dual-ZIP verifier. Does not import the packaging implementation.

Reopens every member, validates Windows paths, CRC and manifest hashes, extracts
to new directories containing spaces, then checks the extracted bytes and PE
dependencies. No game installation, user configuration or cache is modified.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import struct
import subprocess
import zipfile

UPSTREAM = "901ec6ca149c3440dbd732abfc98f64d00438ffe"
VERSION = "2.0.0-rc.1"
PINS = {
    "runtime/D3D12/D3D12Core.dll": "70a6d47d335b4a15180544c01a35b84474522a369dc582d85fe057313a3aeaa0",
    "runtime/SDL3.dll": "66844f10251cc1c10619ed5d8e4e3224f564900ee6d69ba87d63de782addae40",
    "runtime/fsr/amd_fidelityfx_loader_dx12.dll": "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb",
    "runtime/fsr/amd_fidelityfx_upscaler_dx12.dll": "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",
    "runtime/fsr/amd_fidelityfx_framegeneration_dx12.dll": "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6",
}
RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{n}" for n in range(1, 10)), *(f"LPT{n}" for n in range(1, 10))}


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(condition: bool, message: str) -> None:
    if not condition:
        raise RuntimeError(message)


def check_name(name: str) -> None:
    parts = name.split("/")
    require(bool(name) and not name.startswith(("/", "\\")) and "\\" not in name, f"absolute/noncanonical ZIP path: {name}")
    for part in parts:
        require(part not in {"", ".", ".."}, f"traversal/empty ZIP path: {name}")
        require(not re.search(r'[<>:"|?*\x00-\x1f]', part), f"invalid Windows ZIP path: {name}")
        require(part == part.rstrip(" ."), f"ambiguous Windows ZIP path: {name}")
        require(part.split(".")[0].upper() not in RESERVED, f"reserved Windows ZIP path: {name}")
    lower = {part.lower() for part in parts}
    require(not lower.intersection({".git", "target", "node_modules", "webview"}), f"private/build directory in ZIP: {name}")
    require(parts[-1].lower() not in {".env", ".npmrc", ".pypirc", "credentials", "launcher-config.json"}, f"private configuration in ZIP: {name}")
    require(PurePosixPath(name).suffix.lower() not in {".zip", ".7z", ".rar", ".nupkg", ".pdb", ".log", ".dmp", ".rpf", ".xvd", ".sqlite", ".sqlite3", ".pem", ".key"}, f"forbidden data/nested archive in ZIP: {name}")


def pe_imports(path: Path) -> list[str]:
    data = path.read_bytes()
    require(data[:2] == b"MZ", f"not a PE image: {path.name}")
    header = struct.unpack_from("<I", data, 60)[0]
    require(data[header:header + 4] == b"PE\0\0", f"invalid PE signature: {path.name}")
    machine, sections = struct.unpack_from("<HH", data, header + 4)
    require(machine == 0x8664, f"not an x64 image: {path.name}")
    optional_size = struct.unpack_from("<H", data, header + 20)[0]
    optional = header + 24
    require(struct.unpack_from("<H", data, optional)[0] == 0x20B, f"not PE32+: {path.name}")
    table = optional + optional_size
    mappings = []
    for index in range(sections):
        virtual_size, address, raw_size, raw = struct.unpack_from("<IIII", data, table + index * 40 + 8)
        mappings.append((address, max(virtual_size, raw_size), raw))
    def offset(rva: int) -> int:
        for address, size, raw in mappings:
            if address <= rva < address + size:
                return raw + rva - address
        raise RuntimeError(f"unmapped import RVA in {path.name}")
    imports = []
    rva, size = struct.unpack_from("<II", data, optional + 112 + 8)
    if rva and size:
        cursor = offset(rva)
        while any(data[cursor:cursor + 20]):
            name_rva = struct.unpack_from("<I", data, cursor + 12)[0]
            start = offset(name_rva)
            imports.append(data[start:data.index(0, start)].decode("ascii"))
            cursor += 20
    return sorted(set(imports), key=str.lower)


def verify(archive: Path, extraction: Path, source: bool, expected_binaries: dict) -> dict:
    require(archive.is_file() and archive.stat().st_size > 0, f"archive missing/empty: {archive}")
    extraction.mkdir(parents=True, exist_ok=False)
    inventory = {}
    private_profile = str(Path.home())
    private_markers = [private_profile.encode(), private_profile.replace("\\", "/").encode(), private_profile.replace("\\", "\\\\").encode(), private_profile.encode("utf-16le")]
    with zipfile.ZipFile(archive) as opened:
        infos = opened.infolist()
        names = [item.filename for item in infos]
        require(len(names) == len(set(name.casefold() for name in names)), "duplicate ZIP paths")
        require(bool(names), "empty ZIP central directory")
        for item in infos:
            check_name(item.filename)
            if not source:
                require(not {part.lower() for part in item.filename.split("/")}.intersection({"cache", "caches", "saves"}), f"user data directory in release ZIP: {item.filename}")
            require(not item.is_dir() and not item.flag_bits & 1, f"unexpected directory/encrypted member: {item.filename}")
            require(not stat.S_ISLNK(item.external_attr >> 16), f"symlink member: {item.filename}")
        roots = {name.split("/")[0] for name in names}
        require(len(roots) == 1, "ZIP has multiple package roots")
        root = roots.pop()
        expected_root = "ARGENLARP-SOURCE" if source else "ArgenLARP"
        require(root == expected_root, "unexpected ZIP root layout")
        require(opened.testzip() is None, "ZIP CRC failure")
        for item in infos:
            data = opened.read(item)  # Full decompression and CRC, independently of extraction.
            require(len(data) == item.file_size, f"member size mismatch: {item.filename}")
            if PurePosixPath(item.filename).suffix.lower() not in {".exe", ".dll", ".patch", ".json"}:
                require(not any(marker in data for marker in private_markers), f"builder's private path in payload: {item.filename}")
            relative = item.filename[len(root) + 1:]
            require(bool(relative), "package root used as a file")
            if source:
                require(Path(relative).suffix.lower() not in {".exe", ".dll", ".obj", ".lib", ".exp", ".dxil"}, f"compiled output in source ZIP: {relative}")
            inventory[relative] = {"bytes": item.file_size, "crc32": f"{item.CRC:08x}", "sha256": hashlib.sha256(data).hexdigest()}
        if source:
            manifest = json.loads(opened.read(root + "/SOURCE-MANIFEST.json"))
            hashes = manifest["files"]
            require(manifest["upstreamCommit"] == UPSTREAM and manifest["upstreamTag"] == "v0.5.4", "source upstream provenance mismatch")
            require(manifest["version"] == VERSION, "source version mismatch")
            sizes = manifest["fileSizes"]
            require(all(inventory[name]["bytes"] == size for name, size in sizes.items()), "source size manifest mismatch")
            require(hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest() == manifest["sourceSnapshotSha256"], "source snapshot identity mismatch")
            exclude = {"SOURCE-MANIFEST.json"}
            required = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "launcher/package.json", "launcher/pnpm-lock.yaml", "launcher/src/main.ts", "launcher/src/fonts/archivo-latin.woff2", "launcher/src-tauri/Cargo.toml", "launcher/src-tauri/Cargo.lock", "launcher/src-tauri/src/main.rs", "launcher/tests/vodka-native.mjs", "tools/package-release.py", "tools/vodka-native.py", "tools/verify-release.py", "tools/prepare-vodka-f10.py", "tools/build-argenlarp-runtime.ps1", "tools/build-vodka-launcher.ps1", "argenlarp-integration/f10-integration/argenlarp-runtime.patch", "argenlarp-integration/f10-integration/port-provenance.json", "upstream/vodka/LICENSE", "upstream/vodka/ARGENLARP-UPSTREAM-PROVENANCE.txt"}
            required.update({"BUILD_FROM_SOURCE.md", "RELEASE_NOTES.md", "argenlarp-integration/f10-integration/appearance.rs", "argenlarp-integration/f10-integration/bridge.rs"})
        else:
            manifest = json.loads(opened.read(root + "/runtime/runtime-manifest.json"))
            require(manifest["integration_version"] == VERSION and manifest["runtime_commit"] == UPSTREAM, "release identity mismatch")
            require(manifest["runtime_executable"] == "argenlarp.exe" and manifest["origin"] == "derived-source-build" and manifest["f10_integration"] is True, "derived runtime identity mismatch")
            require(not any(Path(name).name.lower() in {"larp.exe", "vodka.exe", "vodka-launcher.exe", "larp-launcher.exe"} for name in inventory), "foreign executable in product archive")
            runtime_bytes = opened.read(root + "/runtime/argenlarp.exe")
            require(hashlib.sha256(runtime_bytes).hexdigest() == manifest["runtime_sha256"], "runtime digest mismatch")
            require(("ARGENLARP-INTEGRATION:" + manifest["integration_patch_sha256"] + ";").encode() in runtime_bytes, "missing compiled F10 integration identity")
            require(("VODKA-BUILD-ID:" + manifest["build_id"] + ";").encode() in runtime_bytes and manifest["build_id"].startswith(UPSTREAM[:12] + "-"), "missing pinned VODKA build identity")
            hashes = {}
            for line in opened.read(root + "/SHA256SUMS.txt").decode().splitlines():
                value, name = line.split("  ", 1)
                require(name not in hashes and re.fullmatch(r"[a-f0-9]{64}", value) is not None, "invalid/duplicate manifest digest")
                hashes[name] = value
            exclude = {"SHA256SUMS.txt"}
            required = {"runtime/argenlarp.exe", "argenlarp-launcher.exe", "README.md", "RELEASE_NOTES.md", "VALIDATION.json", "SOURCE-MANIFEST.json", "config/settings-defaults.ini", "THIRD-PARTY-NOTICES.md", "runtime/runtime-manifest.json", "runtime/argenlarp-runtime-build.json", "runtime/VODKA-LICENSE", "runtime/licenses/D3D12MA-LICENSE.txt", "runtime/licenses/D3D12MA-NOTICES.txt", "runtime/licenses/VI-Ultrawide-CREDITS.txt", "runtime/sdl3-license.txt", "runtime/fsr/LICENSE.md", "runtime/D3D12/LICENSE.txt", "runtime/D3D12/LICENSE-CODE.txt", "docs/README.md", *PINS}
            require(sum(name.endswith(".dxil") for name in inventory) >= 100, "replacement shaders missing")
            for member in manifest["dependency_manifest"]:
                name = "runtime/" + member["path"]
                require(name in inventory and inventory[name]["bytes"] == member["bytes"] and inventory[name]["sha256"] == member["sha256"], f"runtime manifest mismatch: {name}")
            for name, expected in {**PINS, **expected_binaries}.items():
                require(inventory[name]["sha256"] == expected, f"artifact/dependency digest mismatch: {name}")
        require(required.issubset(inventory), f"required entries missing: {sorted(required - inventory.keys())}")
        require(set(hashes) == set(inventory) - exclude, "manifest does not cover the exact payload")
        for name, expected in hashes.items():
            require(inventory[name]["sha256"] == expected, f"manifest content mismatch: {name}")
        opened.extractall(extraction)
    extracted = extraction / root
    extracted_names = {p.relative_to(extracted).as_posix() for p in extracted.rglob("*") if p.is_file()}
    require(extracted_names == set(inventory), "extracted tree differs from central directory")
    for name, record in inventory.items():
        require(digest(extracted / name) == record["sha256"], f"extracted file digest mismatch: {name}")
    checks = []
    if source:
        for manifest_path in ["upstream/vodka/Cargo.toml", "launcher/src-tauri/Cargo.toml"]:
            command = ["cargo", "metadata", "--manifest-path", manifest_path, "--no-deps", "--locked", "--offline", "--format-version", "1"]
            result = subprocess.run(command, cwd=extracted, capture_output=True, text=True, timeout=60)
            require(result.returncode == 0, f"extracted source metadata failed: {result.stderr}")
            metadata = json.loads(result.stdout)
            require(bool(metadata["packages"]), "extracted metadata has no packages")
            checks.append({"command": command, "exitCode": result.returncode, "packages": len(metadata["packages"])})
        # Reproduce the runtime from the archived source itself. An explicit
        # repository boundary is essential: git apply can silently skip all
        # paths when a snapshot inherits an unrelated parent repository.
        replay = extraction / "derived source verification"
        shutil.copytree(extracted / "upstream/vodka", replay)
        commands = [
            ["git", "init", "--quiet", str(replay)],
            ["git", "-C", str(replay), "apply", "--check", str(extracted / "argenlarp-integration/f10-integration/argenlarp-runtime.patch")],
            ["git", "-C", str(replay), "apply", str(extracted / "argenlarp-integration/f10-integration/argenlarp-runtime.patch")],
        ]
        for command in commands:
            result = subprocess.run(command, capture_output=True, text=True, timeout=60)
            require(result.returncode == 0, f"archived runtime patch failed: {result.stderr}")
        port = json.loads((extracted / "argenlarp-integration/f10-integration/port-provenance.json").read_text(encoding="utf-8"))
        for name, expected in port["source_files"].items():
            require(hashlib.sha256((replay / name).read_bytes().replace(b"\r\n", b"\n")).hexdigest() == expected, f"archived integration source mismatch: {name}")
        unchanged = 0
        reference = extracted / "upstream/vodka"
        for file in reference.rglob("*"):
            if file.is_file() and file.relative_to(reference).as_posix() not in port["source_files"]:
                require(file.read_bytes() == (replay / file.relative_to(reference)).read_bytes(), "patch modified an unauthorized archived source")
                unchanged += 1
        result = subprocess.run(["cargo", "metadata", "--manifest-path", str(replay / "Cargo.toml"), "--no-deps", "--locked", "--offline", "--format-version", "1"], capture_output=True, text=True, timeout=60)
        require(result.returncode == 0, f"derived archive metadata failed: {result.stderr}")
        metadata = json.loads(result.stdout)
        bins = [target["name"] for package in metadata["packages"] if package["name"] == "larp" for target in package["targets"] if "bin" in target["kind"]]
        require(bins == ["argenlarp"], "archived derived runtime has the wrong binary target")
        checks.append({"runtimePatchApplied": True, "integrationSourceFilesMatched": len(port["source_files"]), "unchangedReferenceFilesMatched": unchanged, "runtimeBinaryTargets": bins, "fullBuildRepeated": False})
    else:
        imports = {}
        for name in inventory:
            if Path(name).suffix.lower() in {".exe", ".dll"}:
                imports[name] = pe_imports(extracted / name)
        # Imports are resolved from the package or the existing Windows system;
        # API set contracts are supplied by Windows, never copied into the ZIP.
        bundled = {Path(name).name.lower() for name in inventory}
        system = Path(os.environ.get("WINDIR", "C:/Windows")) / "System32"
        missing = {name for names in imports.values() for name in names if name.lower() not in bundled and not name.lower().startswith(("api-ms-", "ext-ms-")) and not (system / name).is_file()}
        require(not missing, f"unresolved PE prerequisites on validation host: {sorted(missing)}")
        checks.append({"peImports": imports, "unresolvedHostImports": sorted(missing), "systemPrerequisites": ["Windows x64", "Microsoft Visual C++ x64", "Microsoft WebView2"]})
        env = {key: value for key, value in os.environ.items() if not key.startswith(("LARP_", "ARGENLARP_"))}
        env.update({"NO_COLOR": "1", "LARP_LOG": "off", "LARP_DATA_DIR": str(extraction / "isolated runtime data"), "LARP_CACHE_DIR": str(extraction / "isolated runtime cache")})
        for args in [["--version"], ["--help"], ["config"]]:
            result = subprocess.run([str(extracted / "runtime/argenlarp.exe"), *args], cwd=extracted / "runtime", env=env, capture_output=True, text=True, timeout=20)
            require(result.returncode == 0, f"extracted runtime command failed: {args}: {result.stderr}")
            if args == ["--version"]:
                require(result.stdout.strip() == "argenlarp 0.5.4+argenlarp.f10", "extracted runtime version mismatch")
            checks.append({"command": ["runtime/argenlarp.exe", *args], "exitCode": result.returncode, "stdout": result.stdout if args == ["--version"] else "captured successfully"})
    return {"status": "TESTED", "path": str(archive), "bytes": archive.stat().st_size, "sha256": digest(archive), "files": len(inventory), "crcValid": True, "allMembersDecompressed": True, "manifestHashesValid": True, "pathsValid": True, "privateDataScanPassed": True, "extraction": str(extracted), "extractionHashesValid": True, "checks": checks, "entries": inventory}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path, required=True)
    parser.add_argument("--extraction", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--launcher", type=Path, required=True)
    args = parser.parse_args()
    require(not args.extraction.exists(), "use a new extraction directory; existing files are preserved")
    results = {}
    for label, filename in [("source", "ArgenLARP-Source.zip"), ("release", "ArgenLARP-Release.zip")]:
        result = verify((args.archives / filename).resolve(), args.extraction.resolve() / (label + " extraction with spaces"), label == "source", {"runtime/argenlarp.exe": digest(args.runtime), "argenlarp-launcher.exe": digest(args.launcher)})
        entries = result.pop("entries")
        (args.archives / (label.upper() + "-ENTRIES.json")).write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8")
        results[label] = result
    source_root = Path(results["source"]["extraction"])
    release_root = Path(results["release"]["extraction"])
    require((source_root / "SOURCE-MANIFEST.json").read_bytes() == (release_root / "SOURCE-MANIFEST.json").read_bytes(), "archives do not describe the same source snapshot")
    source_manifest = json.loads((source_root / "SOURCE-MANIFEST.json").read_text(encoding="utf-8"))
    identity = source_manifest["releaseIdentity"]
    require(identity["runtimeSha256"] == digest(args.runtime) and identity["launcherSha256"] == digest(args.launcher), "source and product binary pairing differs")
    require(identity["runtimeManifestSha256"] == digest(release_root / "runtime/runtime-manifest.json"), "source and runtime manifest pairing differs")
    require(identity["integrationPatchSha256"] == digest(source_root / "argenlarp-integration/f10-integration/argenlarp-runtime.patch"), "source and integration patch pairing differs")
    require((source_root / "RELEASE_NOTES.md").read_bytes() == (release_root / "RELEASE_NOTES.md").read_bytes(), "release notes differ between archives")
    results["sameSourceRevisionAndProductVersion"] = True
    (args.archives / "independent-archive-validation.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
