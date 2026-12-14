"""Stage the pinned 0.7 candidate and package the same Release pair twice.

No game, saves, profile, cache or arbitrary runtime files enter the packages.
NVIDIA redistributables stay in their publisher's on-demand installer; local
validation can use the separately verified component directory.
"""
from __future__ import annotations
import argparse
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import shutil
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"
VERSION = "3.0.0-rc.1"
RUNTIME_VERSION = "3.0.0-rc.1+vodka.0.7.0"


def sha(p):
    with p.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()


def write(p, data):
    p.write_text(json.dumps(data,indent=2)+"\n",encoding="utf-8")


def inventory(root):
    return {p.relative_to(root).as_posix():dict(bytes=p.stat().st_size,sha256=sha(p))
        for p in sorted(root.rglob("*")) if p.is_file()}


def git(root,*args):
    return subprocess.check_output(["git","-C",str(root),*args],text=True).strip()


def checked_member(root, name):
    if not name or "\\" in name or ":" in name or name.startswith("/") or any(s in {"", ".", ".."} for s in name.split("/")):
        raise ValueError("Unsafe manifest member")
    p=root/name
    if not p.is_file() or p.is_symlink() or not p.resolve().is_relative_to(root.resolve()):
        raise ValueError("Missing, linked or escaping manifest member")
    return p


def validate_pair(validation, manifest, build, allow_unverified=False):
    for key, expected in [("runtime_sha256",manifest["runtime_sha256"]),
                          ("launcher_sha256",build["launcher_sha256"]),
                          ("renderer_patch_sha256",manifest["renderer_patch_sha256"])]:
        if validation.get(key)!=expected: raise ValueError(f"Validation identity mismatch: {key}")
    if validation.get("status")!="VERIFIED IN GAME" and not allow_unverified:
        raise ValueError("Incomplete gameplay requires explicit --allow-unverified-candidate; validation remains incomplete")
    if validation.get("status")=="VERIFIED IN GAME":
        rows=validation.get("requirements",[])
        if {r.get("number") for r in rows}!=set(range(1,26)):
            raise ValueError("Complete 25-row gameplay evidence is required")
        if any(r.get("status") in {"BLOCKED","PARTIALLY IMPLEMENTED","NOT IMPLEMENTED"} for r in rows):
            raise ValueError("Incomplete requirements cannot certify a verified release")


def module(path):
    spec=importlib.util.spec_from_file_location(path.stem,path)
    m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m


def stage(args):
    if args.output.exists(): raise FileExistsError(args.output)
    if args.source.resolve()==args.reference.resolve(): raise ValueError("Reference is read-only")
    if git(args.reference,"rev-parse","HEAD")!=PIN or git(args.reference,"status","--porcelain"):
        raise ValueError("Official reference changed")
    module(ROOT/"tools/verify-functional-source.py").verify(args.reference,args.source)
    foundation=json.loads((ROOT/"argenlarp-integration/vodka07/provenance.json").read_text())
    renderer=json.loads((ROOT/"argenlarp-integration/whiskey/provenance.json").read_text())
    for record,patch in [(foundation,"vodka07/runtime.patch"),(renderer,"whiskey/candidate.patch")]:
        if sha(ROOT/"argenlarp-integration"/patch)!=record["patch_sha256"]: raise ValueError("Patch hash mismatch")
    # An isolated index writes an exact source identity without moving HEAD.
    identity=module(ROOT/"tools/whiskey/candidate.py").snapshot(args.source)
    blob=args.exe.read_bytes()
    for marker in [f"ARGENLARP-INTEGRATION:{foundation['patch_sha256']};",f"ARGENLARP-RENDERER:{renderer['patch_sha256']};"]:
        if marker.encode() not in blob: raise ValueError("Build identity mismatch")
    cli=subprocess.check_output([str(args.exe),"--version"],text=True).strip()
    if cli!="argenlarp "+RUNTIME_VERSION: raise ValueError(cli)
    matches=re.findall(rb"VODKA-BUILD-ID:([A-Za-z0-9._-]+);",blob)
    build_id=next((s.decode() for s in matches if s.startswith(b"ad61e45734ef-")),None)
    if not build_id: raise ValueError("Missing build ID")
    args.output.mkdir(parents=True)
    shutil.copy2(args.exe,args.output/"argenlarp.exe")
    shaders=args.source/"target/shader-replace"
    if len(list(shaders.glob("*.dxil")))<100: raise ValueError("Replacement compilation is incomplete")
    shutil.copytree(shaders,args.output/"shader-replace")
    pins={(name.lower(),digest.lower()) for name,digest in re.findall(r"New-RuntimeFile '([^']+)' '([0-9a-fA-F]{64})'",(args.reference/"scripts/get-runtimes.ps1").read_text(encoding="utf-8-sig"))}
    for name in ["D3D12","fsr","SDL3.dll","sdl3-license.txt"]:
        source=args.dependencies/name
        for p in source.rglob("*") if source.is_dir() else [source]:
            if p.is_file() and (p.name.lower(),sha(p)) not in pins: raise ValueError(f"Unpinned dependency: {p}")
        if source.is_dir(): shutil.copytree(source,args.output/name)
        else: shutil.copy2(source,args.output/name)
    licenses=args.output/"licenses";licenses.mkdir()
    for src,name in [("LICENSE","VODKA-GPL-3.0.txt"),("crates/larp-gpu/d3d12ma/LICENSE.txt","D3D12MA-LICENSE.txt"),("crates/larp-gpu/d3d12ma/NOTICES.txt","D3D12MA-NOTICES.txt"),("crates/larp-ultrawide/CREDITS.txt","VI-Ultrawide-CREDITS.txt")]:
        shutil.copy2(args.reference/src,licenses/name)
    scripts=args.output/"scripts";scripts.mkdir()
    shutil.copy2(args.reference/"scripts/get-runtimes.ps1",scripts/"get-runtimes.ps1")
    shutil.copy2(ROOT/"licenses/D3D12-Agility-distributable-files.txt",args.output/"D3D12/distributable-files.txt")
    entries=[dict(path=n,required=True,**v) for n,v in inventory(args.output).items()]
    manifest=dict(configuration_schema=1,runtime_provider="vodka",runtime_version="0.7.0",runtime_commit=PIN,
        runtime_tag="v0.7.0",runtime_executable="argenlarp.exe",runtime_sha256=sha(args.exe),cli_version=cli,
        target_architecture="x86_64-pc-windows-msvc",origin="derived-source-build",build_id=build_id,
        integration_patch_sha256=foundation["patch_sha256"],renderer_patch_sha256=renderer["patch_sha256"],
        f10_integration=True,runtime_binary_is_pristine=False,verification_timestamp=datetime.now(timezone.utc).isoformat(),
        dependency_manifest=entries,**identity)
    write(args.output/"runtime-manifest.json",manifest)
    print(json.dumps(manifest,indent=2))


def package(args):
    if args.output.exists(): raise FileExistsError(args.output)
    manifest=json.loads((args.runtime/"runtime-manifest.json").read_text())
    if manifest["runtime_commit"]!=PIN or sha(args.runtime/"argenlarp.exe")!=manifest["runtime_sha256"]:
        raise ValueError("Runtime identity mismatch")
    for m in manifest["dependency_manifest"]:
        if inventory_member(checked_member(args.runtime,m["path"]))!={k:m[k] for k in ("bytes","sha256")}:
            raise ValueError(m["path"])
    if set(inventory(args.runtime))!={m["path"] for m in manifest["dependency_manifest"]}|{"runtime-manifest.json"}:
        raise ValueError("Runtime contains unmanifested files")
    build=json.loads(args.launcher_record.read_text(encoding="utf-8-sig"))
    for k,value in [("runtime_sha256",manifest["runtime_sha256"]),("runtime_manifest_sha256",sha(args.runtime/"runtime-manifest.json")),("launcher_sha256",sha(args.launcher)),("runtime_source_tree",manifest["source_tree"]),("runtime_source_commit",manifest["source_commit"])]:
        if build[k]!=value: raise ValueError(f"Pair mismatch: {k}")
    # The original signed-off build record remains outside the package; its
    # output location is not part of the public binary identity.
    build.pop("target",None)
    validation=json.loads(args.validation.read_text(encoding="utf-8-sig"))
    validate_pair(validation,manifest,build,args.allow_unverified_candidate)
    if git(ROOT,"status","--porcelain","--untracked-files=all"):
        raise ValueError("Commit release inputs before packaging")
    product_commit=git(ROOT,"rev-parse","HEAD")
    product_tree=git(ROOT,"rev-parse","HEAD^{tree}")
    args.output.mkdir(parents=True)
    results={}
    source_filter=module(ROOT/"tools/package-release.py").relative_safe
    privacy=module(ROOT/"tools/release-privacy.py")
    drives=module(ROOT/"tools/drive-paths.py")
    for kind in ["Release","Developer"]:
        directory=args.output/kind;directory.mkdir()
        shutil.copy2(args.launcher,directory/"argenlarp-launcher.exe")
        shutil.copytree(args.runtime,directory/"runtime")
        for name in ["README.md","RELEASE_NOTES.md","CHANGELOG.md","V2_COMPARISON.md","F9_FUNCTIONALITY.md","F10_GRAPHICS_CENTER.md","RESOLUTION_FIX.md","DLSS_INTEGRATION.md","NVIDIA_PERFORMANCE_REPORT.md","WHISKEY_INTEGRATION.md","CACHE_PRESERVATION_REPORT.md","BUILD_VALIDATION.md","THIRD_PARTY_NOTICES.md","LICENSE","V3_RELEASE_NOTES.md","V2_VS_V3_COMPARISON.md","V3_PERFORMANCE_REPORT.md","V3_PIPELINE_REPORT.md","V3_BUILD_VALIDATION.md","V3_KNOWN_LIMITATIONS.md","INSTALL-V3.md","PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv"]:
            source=ROOT/name
            if not source.is_file(): raise ValueError(f"Required release document missing: {name}")
            text=source.read_text(encoding="utf-8")
            privacy.check_payload(name,text.encode(),[str(ROOT.parent)])
            (directory/name).write_text(text,encoding="utf-8")
        config=directory/"config";config.mkdir()
        shutil.copytree(ROOT/"licenses",directory/"licenses")
        shutil.copy2(ROOT/"launcher/src/fonts/OFL.txt",directory/"licenses/Archivo-OFL.txt")
        shutil.copy2(ROOT/"argenlarp-integration/settings-defaults.ini",config/"settings-defaults.ini")
        profiles=config/"profiles";profiles.mkdir()
        for name,upscaler,mode in [("native","off","native"),("dlss-quality","dlss","quality"),("dlss-balanced","dlss","balanced"),("dlss-performance","dlss","performance")]:
            (profiles/(name+".ini")).write_text(f"; Sample settings: choose supported hardware in F10. No output override.\n[picture]\nupscaler = {upscaler}\nupscaler_mode = {mode}\nframe_generation = off\n",encoding="utf-8")
        write(directory/"VALIDATION.json",validation)
        write(directory/"VERSION-MANIFEST.json",dict(product="ArgenLARP",package_version=VERSION,
            runtime_cli_version=RUNTIME_VERSION,release_ready=validation.get("status")=="VERIFIED IN GAME",
            product_commit=product_commit,product_tree=product_tree,
            runtime=manifest,launcher=build,validation=validation))
        if kind=="Developer":
            source=directory/"source";source.mkdir()
            # Product sources are committed review inputs; runtime sources are
            # identified by the isolated snapshot sealed into the build record.
            for root,prefix in [(ROOT,"product"),(args.source,"runtime")]:
                paths=git(root,"ls-files","--cached","--others","--exclude-standard").splitlines()
                for name in paths:
                    p=root/name
                    if not source_filter(name) or not p.is_file(): continue
                    data=p.read_bytes()
                    privacy.check_payload("source/"+prefix+"/"+name,data,[str(ROOT.parent)])
                    dest=source/prefix/name;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(data)
            if args.symbols: shutil.copy2(args.symbols,directory/"argenlarp.pdb")
            if args.launcher_symbols: shutil.copy2(args.launcher_symbols,directory/"argenlarp-launcher.pdb")
            if args.reports:
                # Only explicitly prepared public reports. Never copy the build
                # folder: it also contains private corpus, logs and game paths.
                shutil.copytree(args.reports,directory/"reports")
        if kind=="Release":
            (directory/"CORRESPONDING-SOURCE.txt").write_text("Corresponding source, build scripts and symbols are in ArgenLARP-V3-Developer.zip, distributed alongside this archive. Preserve both archives when redistributing. Product repository: https://github.com/bashhie/Argenlarp\n",encoding="utf-8")
        files=inventory(directory)
        for name in files:
            privacy.check_payload(name,(directory/name).read_bytes(),[str(ROOT.parent)])
            drives.check_payload(name,(directory/name).read_bytes())
        write(directory/"FILE-MANIFEST.json",files)
        files=inventory(directory)
        (directory/"SHA256SUMS.txt").write_text("".join(f"{v['sha256']}  {n}\n" for n,v in sorted(files.items())),encoding="utf-8")
        expected=inventory(directory)
        archive=args.output/f"ArgenLARP-V3-{kind}.zip"
        with zipfile.ZipFile(archive,"x",zipfile.ZIP_DEFLATED,compresslevel=6) as z:
            for name in expected: z.write(directory/name,"ArgenLARP/"+name)
        extraction=args.output/(kind+" clean extraction with spaces");extraction.mkdir()
        with zipfile.ZipFile(archive) as z:
            if z.testzip(): raise ValueError("ZIP CRC failed")
            z.extractall(extraction)
        if inventory(extraction/"ArgenLARP")!=expected: raise ValueError("Extracted manifest differs")
        results[kind]=dict(file=archive.name,sha256=sha(archive),bytes=archive.stat().st_size,members=len(expected),extraction=str(extraction/"ArgenLARP"),status="TESTED")
    write(args.output/"package-validation.json",results)
    (args.output/"SHA256SUMS.txt").write_text("".join(f"{r['sha256']}  {r['file']}\n" for r in results.values()),encoding="utf-8")
    print(json.dumps(results,indent=2))


def inventory_member(p): return dict(bytes=p.stat().st_size,sha256=sha(p))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest="command",required=True)
    s=sub.add_parser("stage")
    for name in ["source","reference","exe","dependencies","output"]: s.add_argument("--"+name,type=Path,required=True)
    s=sub.add_parser("package")
    for name in ["runtime","source","launcher","launcher-record","validation","output"]: s.add_argument("--"+name,type=Path,required=True)
    s.add_argument("--symbols",type=Path)
    s.add_argument("--launcher-symbols",type=Path)
    s.add_argument("--reports",type=Path)
    s.add_argument("--allow-unverified-candidate",action="store_true",help="Deliver review artifacts with incomplete gameplay stated explicitly")
    args=p.parse_args()
    paths=module(ROOT/"tools/drive-paths.py")
    for name,value in vars(args).items():
        if isinstance(value,Path): setattr(args,name,paths.resolve(value,ROOT))
    (stage if args.command=="stage" else package)(args)
