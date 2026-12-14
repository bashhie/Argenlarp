"""Inspect the actual downloaded V2 payload; no old binary is executed."""
import hashlib
import json
from pathlib import Path
import sys
import zipfile

root = Path(sys.argv[1])
archive = root / "ArgenLARP-Release.zip"
with archive.open("rb") as f:
    digest = hashlib.file_digest(f, "sha256").hexdigest()
expected = "ae9ff74b935619637d764e576d5abea072f1c46b22864614fb1e2f1ce67a2739"
if digest != expected:
    raise ValueError("V2 published archive digest mismatch")
record = dict(tag="Argenlarp-V2", commit="ea4650395b471528b5674fb7929a863f2606a100", archive_sha256=digest)
with zipfile.ZipFile(archive) as z:
    if z.testzip():
        raise ValueError("V2 CRC failure")
    names = z.namelist()
    for name in names:
        if name.endswith(("runtime-manifest.json", "VERSION-MANIFEST.json", "SOURCE-MANIFEST.json")):
            record[name] = json.loads(z.read(name))
        if name.endswith(("/argenlarp.exe", "/argenlarp-launcher.exe")):
            data = z.read(name)
            record[name] = dict(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
    record["required_dependency_files"] = [n for n in names if n.endswith(".dll")]
    record["member_count"] = len(names)
(root / "inspection.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
print(json.dumps({k: v for k, v in record.items() if not isinstance(v, (dict, list))}, indent=2))
