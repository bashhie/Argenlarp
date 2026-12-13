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


def verify(archive, destination, developer):
    spec = importlib.util.spec_from_file_location("pe", Path(__file__).with_name("verify-release.py"))
    pe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pe)
    destination.mkdir(parents=True, exist_ok=False)
    with zipfile.ZipFile(archive) as z:
        infos = z.infolist()
        require(len(infos) == len({i.filename.casefold() for i in infos}), "Duplicate paths")
        require(z.testzip() is None, "ZIP CRC failure")
        payload = {}
        profile = str(Path.home())
        private_markers = [value.encode().lower() for value in
            [profile, profile.replace("\\", "/"), profile.replace("\\", "\\\\")]]
        for i in infos:
            # The developer archive intentionally includes the runtime's PDB.
            check = i.filename
            if developer and check in {"ArgenLARP/argenlarp.pdb", "ArgenLARP/argenlarp-launcher.pdb"}:
                check = check.removesuffix(".pdb") + ".symbols"
            pe.check_name(check)
            require(not i.is_dir() and not stat.S_ISLNK(i.external_attr >> 16) and not i.flag_bits & 1, "Invalid member")
            require(i.filename.startswith("ArgenLARP/"), "Unexpected root")
            if not developer:
                require(not {p.casefold() for p in i.filename.split("/")}.intersection({"cache", "caches", "saves", "private-corpus"}), "Private runtime data")
            data = z.read(i)
            # Symbols and PE images carry compiler paths; source/config/report
            # payloads must not distribute the builder's user profile.
            if Path(i.filename).suffix.lower() not in {".exe", ".dll", ".pdb"}:
                require(not any(marker in data.lower() for marker in private_markers), "Private builder path: " + i.filename)
            payload[i.filename.removeprefix("ArgenLARP/")] = (len(data), sha(data))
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
        require(required <= payload.keys(), "Required files missing")
        require(sum(n.endswith(".dxil") for n in payload if n.startswith("runtime/shader-replace/")) >= 108, "Missing replacement shaders")
        if developer:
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
        z.extractall(destination)
    root = destination / "ArgenLARP"
    actual = {p.relative_to(root).as_posix(): (p.stat().st_size, sha(p.read_bytes())) for p in root.rglob("*") if p.is_file()}
    require(actual == payload, "Extraction differs")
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
    return dict(status="TESTED", archive=archive.name, sha256=sha(archive.read_bytes()), bytes=archive.stat().st_size,
        members=len(payload), extraction=str(root), crc=True, manifests=True, pe_imports=imports, unresolved_imports=[],
        runtime_sha256=runtime["runtime_sha256"], launcher_sha256=version["launcher"]["launcher_sha256"],
        gameplay="NOT VERIFIED", windows_prerequisites="Visual C++ x64 and WebView2 must be installed; available on validation host")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archives", type=Path)
    p.add_argument("extraction", type=Path)
    a = p.parse_args()
    result = {kind: verify(a.archives / f"ArgenLARP-V3-{kind}.zip", a.extraction / f"{kind} clean verification with spaces", kind == "Developer") for kind in ["Release", "Developer"]}
    require(result["Release"]["runtime_sha256"] == result["Developer"]["runtime_sha256"], "Different runtime pair")
    require(result["Release"]["launcher_sha256"] == result["Developer"]["launcher_sha256"], "Different launcher pair")
    (a.archives / "independent-archive-validation.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: {n: v for n, v in r.items() if n != "pe_imports"} for k, r in result.items()}, indent=2))
