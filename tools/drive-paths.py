"""Scan public payloads for obsolete drive dependencies, including UTF-16/escaped paths."""
import re
import os
from pathlib import Path


def resolve(path, repository):
    path = Path(path)
    if not path.is_absolute():
        path = repository / path
    path = Path(os.path.abspath(path))
    if os.name == "nt" and path.drive.upper() not in {"C:", "D:"}:
        raise ValueError("Windows workflows require physical C: or D: paths")
    return path


def check_payload(name, data):
    normalized = data.replace(b"\0", b"").replace(b"\\", b"/")
    matches = list(re.finditer(rb"(?i)(?<![a-z0-9])[rs]:/+", normalized))
    if not matches:
        return []
    # Regression fixtures deliberately demonstrate rejected input. Historical
    # records remain outside release payloads; no document or PE exemption.
    fixture = name.startswith("source/product/tools/tests/")
    if not fixture:
        raise ValueError("Unsupported drive dependency: " + name)
    return [dict(classification="Example or test fixture", occurrences=len(matches))]
