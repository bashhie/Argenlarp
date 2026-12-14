"""Read-only final preservation checks. Outputs must be new; inputs are retained."""
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def rehash(manifest, root, output):
    expected = {r["path"]: r for line in manifest.open(encoding="utf-8-sig") if (r := json.loads(line))}
    actual = {}
    for directory, dirs, files in os.walk(root, followlinks=False):
        for name in dirs + files:
            p = Path(directory) / name
            if p.is_symlink() or p.lstat().st_file_attributes & 0x400:
                raise ValueError(f"Linked cache entry: {p}")
        for name in files:
            p = Path(directory) / name
            actual[p.relative_to(root).as_posix()] = p
    missing = sorted(expected.keys() - actual.keys())
    extra = sorted(actual.keys() - expected.keys())
    def check(name):
        p=actual[name]
        before=p.stat()
        digest=sha(p)
        after=p.stat()
        return dict(path=name,bytes=after.st_size,sha256=digest,
            stable=before.st_size==after.st_size and before.st_mtime_ns==after.st_mtime_ns,
            matched=digest==expected[name]["sha256"])
    with ThreadPoolExecutor(max_workers=4) as workers:
        rows=list(workers.map(check, sorted(expected.keys() & actual.keys())))
    mismatches=[r for r in rows if not r["matched"] or not r["stable"]]
    return dict(status="TESTED" if not(missing or extra or mismatches) else "BLOCKED",
        timestamp=datetime.now(timezone.utc).isoformat(),root=str(root),
        manifest_sha256=sha(manifest),file_count=len(actual),total_bytes=sum(p.stat().st_size for p in actual.values()),
        missing=missing,extra=extra,sha256_mismatches=mismatches,matched_files=len(rows)-len(mismatches),
        reused_files=None,rebuilt_files=None,invalidated_files=None,
        accounting_note="Byte preservation check; runtime cache-hit/rebuild counts require runtime telemetry.")


def recover(ledger, roots, output):
    report=json.loads(ledger.read_text(encoding="utf-8-sig"))
    missing=[r for r in report["files"] if not r.get("recovered")]
    by_name={Path(r["original"]).name for r in missing}
    wanted={r["expected_sha256"] for r in missing}
    found={}
    examined=0
    for root in roots:
        for directory, dirs, files in os.walk(root, followlinks=False):
            dirs[:]=[d for d in dirs if d not in {"node_modules",".git","cache","pipelines","shaders","shader-replace"} and not d.startswith("target")]
            for name in by_name & set(files):
                p=Path(directory)/name
                try:
                    digest=sha(p);examined+=1
                    if digest in wanted:found.setdefault(digest,p)
                except OSError:pass
    archive=output.parent/"recovered-originals"
    archive.mkdir(exist_ok=False)
    for i,row in enumerate(missing):
        if p:=found.get(row["expected_sha256"]):
            copy=archive/f"{i:03d}-{p.name}"
            shutil.copyfile(p,copy)
            if sha(copy)!=row["expected_sha256"]:raise ValueError("Recovery changed during copy")
            row.update(status="TESTED",recovered=str(copy),authoritative_copy=str(p))
    return dict(timestamp=datetime.now(timezone.utc).isoformat(),examined_candidates=examined,
        searched_roots=list(map(str,roots)),additional_recovered=sum(bool(r.get("recovered")) for r in missing),
        remaining=[r for r in missing if not r.get("recovered")],
        files=report["files"],historically_missing=report["historically_missing"],
        recovered=sum(bool(r.get("recovered")) for r in report["files"]),
        runtime_git_metadata=report["runtime_git_metadata"])


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("action",choices=["rehash","recover"])
    p.add_argument("--manifest",type=Path,required=True)
    p.add_argument("--root",type=Path,action="append",required=True)
    p.add_argument("--output",type=Path,required=True)
    a=p.parse_args()
    if a.output.exists():raise FileExistsError(a.output)
    result=rehash(a.manifest,a.root[0],a.output) if a.action=="rehash" else recover(a.manifest,a.root,a.output)
    with a.output.open("x",encoding="utf-8") as f:json.dump(result,f,indent=2);f.write("\n")
    print(json.dumps({k:v for k,v in result.items() if k not in {"files","remaining"}},indent=2))
