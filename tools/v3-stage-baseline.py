"""Copy only the manifest-verified engineering runtime to an isolated benchmark arm."""
import hashlib
import json
from pathlib import Path
import shutil
import sys

source, output = map(Path, sys.argv[1:])
manifest = json.loads((source / "runtime-manifest.json").read_text())
output.mkdir(exist_ok=False)
for entry in manifest["dependency_manifest"]:
    path = source / entry["path"]
    with path.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    if digest != entry["sha256"] or path.stat().st_size != entry["bytes"]:
        raise ValueError("Baseline dependency changed: " + entry["path"])
    dest = output / entry["path"]
    dest.parent.mkdir(exist_ok=True, parents=True)
    shutil.copy2(path, dest)
shutil.copy2(source / "runtime-manifest.json", output / "runtime-manifest.json")
print(json.dumps(dict(status="TESTED", runtime_sha256=manifest["runtime_sha256"], files=len(manifest["dependency_manifest"])), indent=2))
