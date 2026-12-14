"""Verify the complete candidate against the unchanged VODKA 0.7 source pin."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"


def git(root, *args, **kwargs):
    return subprocess.check_output(["git", "-c", "core.safecrlf=false", "-C", str(root), *args], **kwargs)


def digest(data): return hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()


def verify(reference, source):
    if reference.resolve() == source.resolve(): raise ValueError("Reference must remain separate")
    if git(reference,"rev-parse","HEAD").decode().strip()!=PIN or git(reference,"status","--porcelain"):
        raise ValueError("Reference must remain clean at the exact pin")
    if git(reference,"remote","get-url","origin").decode().strip().removesuffix(".git")!="https://github.com/skuza-oss/vodka":
        raise ValueError("Wrong reference remote")
    if git(source,"rev-parse","HEAD").decode().strip()!=PIN: raise ValueError("Source base changed")
    base=ROOT/"argenlarp-integration"
    foundation=json.loads((base/"vodka07/provenance.json").read_text())
    candidate=json.loads((base/"whiskey/provenance.json").read_text())
    for record,patch in [(foundation,"vodka07/runtime.patch"),(candidate,"whiskey/candidate.patch")]:
        if record["upstream_commit"]!=PIN or digest((base/patch).read_bytes())!=record["patch_sha256"]:
            raise ValueError("Source patch identity changed")
    if candidate["foundation_patch_sha256"]!=foundation["patch_sha256"]: raise ValueError("Foundation mismatch")
    expected=dict(foundation["files"])
    expected.update({n:v["sha256"] for n,v in candidate["files"].items()})
    changed=set(git(source,"diff","--name-only",PIN).decode().splitlines())
    added=set(git(source,"ls-files","--others","--exclude-standard").decode().splitlines())
    if (changed|added)-expected.keys(): raise ValueError(f"Unrecorded source inputs: {(changed|added)-expected.keys()}")
    for name,wanted in expected.items():
        p=source/name
        if not p.is_file() or p.is_symlink() or digest(p.read_bytes())!=wanted: raise ValueError(f"Source differs: {name}")
    originals=[]
    for row in git(reference,"ls-tree","-r",PIN).decode().splitlines():
        meta,name=row.split("\t");mode,kind,oid=meta.split()
        if kind!="blob": raise ValueError("Unexpected upstream submodule")
        p=source/name
        if not p.is_file() or p.is_symlink(): raise ValueError(f"Missing upstream input: {name}")
        if name not in expected: originals.append((name,oid))
    actual=git(source,"hash-object","--stdin-paths",input=("\n".join(n for n,_ in originals)+"\n").encode()).decode().splitlines()
    if len(actual)!=len(originals): raise ValueError("Incomplete full-tree hash check")
    for (name,wanted),got in zip(originals,actual):
        if wanted!=got: raise ValueError(f"Unauthorized upstream delta: {name}")
    return dict(status="TESTED",upstream_commit=PIN,foundation_patch_sha256=foundation["patch_sha256"],
        renderer_patch_sha256=candidate["patch_sha256"],authorized_files=len(expected),unchanged_upstream_files=len(originals))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference",type=Path,required=True);p.add_argument("--source",type=Path,required=True)
    args=p.parse_args();print(json.dumps(verify(args.reference,args.source),indent=2))
