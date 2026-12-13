"""Independent verifier for both V3 review archives and their exact build pair."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import zipfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def module(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + ".py"))
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


def verify_product_source(root, repository, commit):
    # Compare the extracted source against Git's candidate tree, independently
    # of the packager's file inventory and exclusion implementation.
    rows = subprocess.check_output(["git", "ls-tree", "-r", "-z", commit], cwd=repository).split(b"\0")
    expected = {}
    for row in rows:
        if not row:
            continue
        meta, encoded = row.split(b"\t", 1)
        name = encoded.decode()
        lower = name.lower()
        parts = set(lower.split("/"))
        if parts.intersection({".git", "target", "node_modules", "dist", "test-results", "artifacts", "__pycache__", ".env", ".npmrc", ".pypirc", "credentials", "launcher-config.json"}):
            continue
        if lower.startswith(("release/", "runtime/", "caches/", "game/", "evidence/")) or Path(lower).suffix in {
            ".exe", ".dll", ".pdb", ".zip", ".obj", ".lib", ".exp", ".dxil", ".pyc", ".log", ".dmp", ".sqlite", ".sqlite3", ".pem", ".key", ".rpf", ".xvd"}:
            continue
        mode, kind, oid = meta.decode().split()
        require(kind == "blob" and mode in {"100644", "100755"}, "Unexpected Git source entry")
        expected[name] = oid
    actual = {p.relative_to(root).as_posix(): p for p in root.rglob("*") if p.is_file()}
    require(set(expected) == set(actual), "Archived product source is incomplete/unexpected")
    names = list(expected)
    hashed = subprocess.check_output(["git", "hash-object", "--no-filters", "--stdin-paths"], cwd=root,
        input="".join(str(actual[name].resolve()) + "\n" for name in names).encode()).decode().splitlines()
    require(len(hashed) == len(names), "Incomplete source hash comparison")
    for name, oid in zip(names, hashed):
        if oid != expected[name]:
            # Git may normalize CRLF according to the candidate attributes.
            oid = subprocess.check_output(["git", "hash-object", "--path=" + name, "--stdin"], cwd=repository, input=actual[name].read_bytes()).decode().strip()
        require(oid == expected[name], "Archived product source differs from candidate: " + name)
    return len(expected)


def verify(archive, destination, developer, expected_commit=None, private_roots=()):
    spec = importlib.util.spec_from_file_location("pe", Path(__file__).with_name("verify-release.py"))
    pe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pe)
    privacy = module("release-privacy")
    drives = module("drive-paths")
    drive_fixtures = {}
    destination.mkdir(parents=True, exist_ok=False)
    with zipfile.ZipFile(archive) as z:
        infos = z.infolist()
        require(len(infos) == len({i.filename.casefold() for i in infos}), "Duplicate paths")
        require(z.testzip() is None, "ZIP CRC failure")
        payload = {}
        entries = {}
        for i in infos:
            # The developer archive intentionally includes the runtime's PDB.
            check = i.filename
            if developer and check in {"ArgenLARP/argenlarp.pdb", "ArgenLARP/argenlarp-launcher.pdb"}:
                check = check.removesuffix(".pdb") + ".symbols"
            pe.check_name(check)
            mode = stat.S_IFMT(i.external_attr >> 16)
            require(not i.is_dir() and mode in {0, stat.S_IFREG} and not i.flag_bits & 1, "Invalid member")
            require(i.filename.startswith("ArgenLARP/"), "Unexpected root")
            if not developer:
                require(not {p.casefold() for p in i.filename.split("/")}.intersection({"cache", "caches", "saves", "private-corpus"}), "Private runtime data")
            data = z.read(i)
            privacy.check_payload(i.filename.removeprefix("ArgenLARP/"), data, private_roots)
            classified = drives.check_payload(i.filename.removeprefix("ArgenLARP/"), data)
            if classified:
                drive_fixtures[i.filename] = classified
            payload[i.filename.removeprefix("ArgenLARP/")] = (len(data), sha(data))
            entries[i.filename] = dict(bytes=len(data), crc32=f"{i.CRC:08x}", sha256=sha(data))
        files = json.loads(z.read("ArgenLARP/FILE-MANIFEST.json"))
        expected = {n: dict(bytes=size, sha256=digest) for n, (size, digest) in payload.items() if n not in {"FILE-MANIFEST.json", "SHA256SUMS.txt"}}
        require(files == expected, "File manifest mismatch")
        sums = {}
        for line in z.read("ArgenLARP/SHA256SUMS.txt").decode().splitlines():
            digest, name = line.split("  ", 1)
            require(name not in sums and re.fullmatch("[a-f0-9]{64}", digest), "Invalid checksum row")
            sums[name] = digest
        require(sums == {n: h for n, (_, h) in payload.items() if n != "SHA256SUMS.txt"}, "SHA256SUMS mismatch")
        version = json.loads(z.read("ArgenLARP/VERSION-MANIFEST.json"))
        require(version["package_version"] == "3.0.0-rc.1", "Wrong V3 product")
        if expected_commit:
            require(version.get("product_commit") == expected_commit, "Wrong candidate commit")
        require(re.fullmatch("[a-f0-9]{40}", version.get("product_commit", "")), "Missing candidate commit")
        require(re.fullmatch("[a-f0-9]{40}", version.get("product_tree", "")), "Missing candidate tree")
        runtime = version["runtime"]
        require(runtime["runtime_commit"] == "ad61e45734ef790fe2de3f16e425eb566e48fc2d", "Wrong VODKA pin")
        require(runtime["cli_version"] == "argenlarp 3.0.0-rc.1+vodka.0.7.0", "Wrong runtime identity")
        require(payload["runtime/argenlarp.exe"][1] == runtime["runtime_sha256"], "Wrong runtime hash")
        require(payload["argenlarp-launcher.exe"][1] == version["launcher"]["launcher_sha256"], "Wrong launcher hash")
        require(version["release_ready"] is False, "Review archives must retain pending gameplay status")
        validation = json.loads(z.read("ArgenLARP/VALIDATION.json"))
        require(validation["gameplay"] == "NOT VERIFIED", "Unexpected gameplay certification")
        require(validation["runtime_sha256"] == runtime["runtime_sha256"] and
            validation["launcher_sha256"] == version["launcher"]["launcher_sha256"], "Validation pair differs")
        for entry in runtime["dependency_manifest"]:
            require(payload["runtime/" + entry["path"]] == (entry["bytes"], entry["sha256"]), "Dependency mismatch")
        required = {"runtime/D3D12/D3D12Core.dll", "runtime/SDL3.dll", "runtime/fsr/amd_fidelityfx_loader_dx12.dll",
            "runtime/fsr/amd_fidelityfx_upscaler_dx12.dll", "runtime/fsr/amd_fidelityfx_framegeneration_dx12.dll",
            "runtime/scripts/get-runtimes.ps1", "INSTALL-V3.md", "V3_KNOWN_LIMITATIONS.md", "licenses/Archivo-OFL.txt"}
        required.update({"README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "V3_BUILD_VALIDATION.md",
            "V3_PERFORMANCE_REPORT.md", "V3_PIPELINE_REPORT.md", "V3_RELEASE_NOTES.md", "V2_VS_V3_COMPARISON.md",
            "config/settings-defaults.ini", "config/profiles/native.ini", "config/profiles/dlss-quality.ini",
            "config/profiles/dlss-balanced.ini", "config/profiles/dlss-performance.ini", "runtime/runtime-manifest.json"})
        require(required <= payload.keys(), "Required files missing")
        require(json.loads(z.read("ArgenLARP/runtime/runtime-manifest.json")) == runtime, "Runtime manifests differ")
        require(not any(Path(n).name.lower() in {"larp.exe", "vodka.exe", "vodka-launcher.exe", "larp-launcher.exe"} for n in payload), "Foreign product executable")
        require(set(n.removeprefix("runtime/") for n in payload if n.startswith("runtime/")) ==
            {e["path"] for e in runtime["dependency_manifest"]} | {"runtime-manifest.json"}, "Unexpected runtime files")
        require(sum(n.endswith(".dxil") for n in payload if n.startswith("runtime/shader-replace/")) >= 108, "Missing replacement shaders")
        if developer:
            require({"source/product/launcher/src/main.ts", "source/product/launcher/src-tauri/src/main.rs",
                "source/product/launcher/package.json", "source/product/launcher/pnpm-lock.yaml",
                "source/product/tools/functional-release.py", "source/product/tools/verify-v3.py",
                "source/product/docs/f9-f10-release-validation-20261211.md", "source/runtime/Cargo.toml",
                "source/runtime/Cargo.lock", "source/runtime/rust-toolchain.toml", "reports/VALIDATION.json"} <= payload.keys(), "Missing developer inputs")
            require(not any(n.endswith(".pdb") for n in payload), "Private PDB metadata is not distributable")
            symbols = module("export-public-symbols")
            for name, image in [("argenlarp", "runtime/argenlarp.exe"), ("argenlarp-launcher", "argenlarp-launcher.exe")]:
                inventory = "reports/symbols/" + name + "-public-symbols.yaml"
                report = json.loads(z.read("ArgenLARP/" + inventory.removesuffix(".yaml") + ".json"))
                data = z.read("ArgenLARP/" + inventory)
                require(sha(data) == report["inventory_sha256"] and payload[image][1] == report["image_sha256"], "Public symbols hash mismatch")
                text = data.decode("utf-8")
                require(text.count("Kind:            S_PUB32") == report["symbols"] > 0, "Public symbol count mismatch")
                require(re.search(r"Guid:\s+'\{([^}]+)\}'", text)[1].upper() == report["guid"] and
                    int(re.search(r"Age:\s+(\d+)", text)[1]) == report["age"], "Symbol inventory identity mismatch")
            require("source/runtime/apps/larp/src/translate/prepare/roots.rs" in payload, "Missing candidate source")
            require("source/product/tools/v3-runtime.py" in payload, "Missing reproduction script")
            record = json.loads(z.read("ArgenLARP/source/product/argenlarp-integration/whiskey/provenance.json"))
            foundation = json.loads(z.read("ArgenLARP/source/product/argenlarp-integration/vodka07/provenance.json"))
            require(record["patch_sha256"] == runtime["renderer_patch_sha256"], "Archived renderer identity differs")
            for folder, name, port in [("vodka07", "runtime.patch", foundation), ("whiskey", "candidate.patch", record)]:
                require(sha(z.read(f"ArgenLARP/source/product/argenlarp-integration/{folder}/{name}").replace(b"\r\n", b"\n")) == port["patch_sha256"], "Archived patch identity differs")
            expected_source = dict(foundation["files"])
            expected_source.update({n: v["sha256"] for n, v in record["files"].items()})
            for name, digest in expected_source.items():
                require(sha(z.read("ArgenLARP/source/runtime/" + name).replace(b"\r\n", b"\n")) == digest, "Archived runtime source differs: " + name)
        else:
            top = {n for n in payload if "/" not in n}
            allowed = {"argenlarp-launcher.exe", "CORRESPONDING-SOURCE.txt", "FILE-MANIFEST.json", "SHA256SUMS.txt",
                "VALIDATION.json", "VERSION-MANIFEST.json", "LICENSE", "PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv"}
            allowed.update({"README.md", "RELEASE_NOTES.md", "CHANGELOG.md", "V2_COMPARISON.md", "F9_FUNCTIONALITY.md",
                "F10_GRAPHICS_CENTER.md", "RESOLUTION_FIX.md", "DLSS_INTEGRATION.md", "NVIDIA_PERFORMANCE_REPORT.md",
                "WHISKEY_INTEGRATION.md", "CACHE_PRESERVATION_REPORT.md", "BUILD_VALIDATION.md", "THIRD_PARTY_NOTICES.md",
                "V3_RELEASE_NOTES.md", "V2_VS_V3_COMPARISON.md", "V3_PERFORMANCE_REPORT.md", "V3_PIPELINE_REPORT.md",
                "V3_BUILD_VALIDATION.md", "V3_KNOWN_LIMITATIONS.md", "INSTALL-V3.md"})
            require(top == allowed, "Unexpected/missing Release top-level file")
            require({n.split("/")[0] for n in payload if "/" in n} == {"runtime", "config", "licenses"}, "Development-only release directory")
        z.extractall(destination)
    root = destination / "ArgenLARP"
    actual = {p.relative_to(root).as_posix(): (p.stat().st_size, sha(p.read_bytes())) for p in root.rglob("*") if p.is_file()}
    require(actual == payload, "Extraction differs")
    if developer:
        for name, image in [("argenlarp", "runtime/argenlarp.exe"), ("argenlarp-launcher", "argenlarp-launcher.exe")]:
            report = json.loads((root / ("reports/symbols/" + name + "-public-symbols.json")).read_text())
            require(symbols.codeview(root / image) == {k: report[k] for k in ["guid", "age"]}, "Public symbols differ from extracted PE")
    imports, unresolved = {}, set()
    bundled = {Path(n).name.lower() for n in payload if n.startswith("runtime/") or n == "argenlarp-launcher.exe"}
    system = Path(os.environ["WINDIR"]) / "System32"
    for name in payload:
        if name.endswith((".exe", ".dll")):
            imports[name] = pe.pe_imports(root / name)
            unresolved.update(n for n in imports[name] if n.lower() not in bundled and not n.lower().startswith(("api-ms-", "ext-ms-")) and not (system / n).is_file())
    require(not unresolved, "Unresolved host prerequisites: " + str(unresolved))
    env = {k: v for k, v in os.environ.items() if not k.startswith(("LARP_", "ARGENLARP_"))}
    env.update(LARP_CACHE_DIR=str(destination / "isolated cache"), LARP_DATA_DIR=str(destination / "isolated data"), NO_COLOR="1", LARP_LOG="off")
    for command in [["--version"], ["--help"], ["config"]]:
        result = subprocess.run([str(root / "runtime/argenlarp.exe"), *command], cwd=root / "runtime", env=env, capture_output=True, text=True, timeout=30)
        require(result.returncode == 0, "Extracted CLI failed")
        if command == ["--version"]:
            require(result.stdout.strip() == runtime["cli_version"], "Extracted CLI mismatch")
    return dict(status="VERIFIED", archive=archive.name, sha256=sha(archive.read_bytes()), bytes=archive.stat().st_size,
        members=len(payload), extraction=str(root), crc=True, manifests=True, pe_imports=imports, unresolved_imports=[],
        paths=True, extraction_hashes=True, private_path_scan=True, sensitive_scan=True,
        obsolete_drive_dependencies=False, classified_drive_fixtures=drive_fixtures,
        product_commit=version["product_commit"], product_tree=version["product_tree"], package_version=version["package_version"],
        entries=entries,
        runtime_sha256=runtime["runtime_sha256"], launcher_sha256=version["launcher"]["launcher_sha256"],
        gameplay="NOT VERIFIED", windows_prerequisites="Visual C++ x64 and WebView2 must be installed; available on validation host")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archives", type=Path)
    p.add_argument("extraction", type=Path)
    p.add_argument("--expected-commit", required=True)
    p.add_argument("--product-source", type=Path, required=True)
    p.add_argument("--runtime-source", type=Path, required=True)
    p.add_argument("--private-root", action="append", default=[])
    a = p.parse_args()
    paths = module("drive-paths")
    repository = Path(__file__).resolve().parents[1]
    for name, value in vars(a).items():
        if isinstance(value, Path):
            setattr(a, name, paths.resolve(value, repository))
    result = {}
    report = a.archives / "independent-archive-validation.json"
    require(not report.exists(), "Preserve previous verification report")
    try:
        for kind in ["Release", "Developer"]:
            row = verify(a.archives / f"ArgenLARP-V3-{kind}.zip", a.extraction / f"{kind} clean verification with spaces", kind == "Developer", a.expected_commit, a.private_root)
            entries = row.pop("entries")
            (a.archives / (kind.upper() + "-ENTRIES.json")).write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8")
            result[kind] = row
        sums = {}
        for line in (a.archives / "SHA256SUMS.txt").read_text().splitlines():
            digest, name = line.split("  ", 1)
            require(name not in sums and re.fullmatch("[a-f0-9]{64}", digest), "Invalid external checksum row")
            sums[name] = digest
        require(sums == {r["archive"]: r["sha256"] for r in result.values()}, "External SHA256SUMS mismatch")
        release = Path(result["Release"]["extraction"])
        developer = Path(result["Developer"]["extraction"])
        result["Developer"]["git_source_files"] = verify_product_source(developer / "source/product", a.product_source, a.expected_commit)
        version = json.loads((developer / "VERSION-MANIFEST.json").read_text())
        expected_tree = subprocess.check_output(["git", "rev-parse", a.expected_commit + "^{tree}"], cwd=a.product_source, text=True).strip()
        require(version["product_tree"] == expected_tree, "Wrong candidate tree")
        result["Developer"]["runtime_source_files"] = verify_product_source(developer / "source/runtime", a.runtime_source, version["runtime"]["source_tree"])
        compared = 0
        for path in release.rglob("*"):
            if path.is_file() and path.name not in {"FILE-MANIFEST.json", "SHA256SUMS.txt", "CORRESPONDING-SOURCE.txt"}:
                require(path.read_bytes() == (developer / path.relative_to(release)).read_bytes(), "Release/Developer payload differs: " + path.name)
                compared += 1
        result["pair"] = dict(status="VERIFIED", same_candidate=True, same_version=True, shared_files=compared, external_sha256=True)
    except Exception as error:
        result["overall"] = dict(status="BLOCKED", reason=str(error))
        report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        raise
    require(result["Release"]["runtime_sha256"] == result["Developer"]["runtime_sha256"], "Different runtime pair")
    require(result["Release"]["launcher_sha256"] == result["Developer"]["launcher_sha256"], "Different launcher pair")
    result["overall"] = dict(status="VERIFIED", gameplay="NOT VERIFIED")
    report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    summary = ["# Independent V3 archive verification", "", "Archive verification: VERIFIED. Gameplay: NOT VERIFIED.", ""]
    for kind in ["Release", "Developer"]:
        row = result[kind]
        summary += [f"- {row['archive']}: {row['bytes']} bytes, {row['members']} entries; CRC, paths, extraction, manifests, SHA-256 and privacy: VERIFIED.", f"  SHA-256: `{row['sha256']}`"]
    summary += ["", f"Candidate: `{a.expected_commit}`; external checksums and all common payload files agree."]
    (a.archives / "independent-archive-validation.md").write_text("\n".join(summary) + "\n", encoding="utf-8")
    print(json.dumps({k: {n: v for n, v in r.items() if n != "pe_imports"} for k, r in result.items()}, indent=2))


if __name__ == "__main__":
    main()
