"""Export exact public symbol names/addresses without private PDB build metadata."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import struct
import subprocess
import uuid


def codeview(image):
    data = image.read_bytes()
    header = struct.unpack_from("<I", data, 60)[0]
    optional = header + 24
    count = struct.unpack_from("<H", data, header + 6)[0]
    sections = optional + struct.unpack_from("<H", data, header + 20)[0]
    rva, size = struct.unpack_from("<II", data, optional + 112 + 6 * 8)
    def offset(address):
        for index in range(count):
            length, start, raw_size, raw = struct.unpack_from("<IIII", data, sections + index * 40 + 8)
            if start <= address < start + max(length, raw_size):
                return raw + address - start
        raise ValueError("Unmapped PE debug directory")
    for cursor in range(offset(rva), offset(rva) + size, 28):
        kind, length, _, raw = struct.unpack_from("<IIII", data, cursor + 12)
        if kind == 2 and data[raw:raw + 4] == b"RSDS":
            return dict(guid=str(uuid.UUID(bytes_le=data[raw + 4:raw + 20])).upper(),
                age=struct.unpack_from("<I", data, raw + 20)[0])
    raise ValueError("Missing PE CodeView identity")


def export(tool, image, symbols, output):
    if output.exists():
        raise FileExistsError(output)
    command = [str(tool), "pdb2yaml", "--no-file-headers", "--pdb-stream", "--publics-stream", str(symbols)]
    data = subprocess.check_output(command)
    text = data.decode("utf-8")
    identity = codeview(image)
    if re.search(r"Guid:\s+'\{([^}]+)\}'", text)[1].upper() != identity["guid"]:
        raise ValueError("PDB and executable GUID differ")
    if int(re.search(r"Age:\s+(\d+)", text)[1]) != identity["age"]:
        raise ValueError("PDB and executable age differ")
    count = text.count("Kind:            S_PUB32")
    if not count:
        raise ValueError("Public symbol inventory is empty")
    spec = importlib.util.spec_from_file_location("privacy", Path(__file__).with_name("release-privacy.py"))
    privacy = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(privacy)
    privacy.check_payload(output.name, data)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(data)
    digest = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
    report = dict(status="VERIFIED", scope="Public symbol inventory; full private PDB preserved outside distribution",
        image=image.name, image_sha256=digest(image), original_pdb_sha256=digest(symbols),
        inventory=output.name, inventory_sha256=digest(output), symbols=count, **identity)
    output.with_suffix(".json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ["tool", "image", "symbols", "output"]:
        p.add_argument("--" + name, type=Path, required=True)
    a = p.parse_args()
    print(json.dumps(export(a.tool, a.image, a.symbols, a.output), indent=2))
