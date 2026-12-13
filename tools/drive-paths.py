"""Scan public payloads for obsolete drive dependencies, including UTF-16/escaped paths."""
import re
import os
from pathlib import Path


def resolve(path, repository):
    path = Path(path)
    if os.name == "nt" and (path.drive or path.root) and not path.is_absolute():
        raise ValueError("Drive-relative and root-relative paths are ambiguous")
    if not path.is_absolute():
        path = repository / path
    path = Path(os.path.abspath(path))
    if os.name == "nt" and path.drive.upper() not in {"C:", "D:"}:
        raise ValueError("Windows workflows require physical C: or D: paths")
    return path


def check_payload(name, data):
    normalized = data.replace(b"\0", b"").replace(b"\\", b"/")
    raw_matches = list(re.finditer(rb"(?i)(?<![a-z0-9])[rs]:/+", normalized))
    if not raw_matches:
        return []
    # Compressed shader bytes can coincidentally contain these three bytes.
    # A dependency needs a printable path suffix; retain non-path hits as
    # explicitly classified evidence instead of exempting any DLL by name.
    binary = data.startswith(b"MZ")
    matches = []
    for match in raw_matches:
        suffix = normalized[match.end():match.end() + 256].decode("utf-8", errors="replace")
        printable = ""
        for char in suffix:
            if not char.isprintable() or char == "\ufffd": break
            printable += char
        if not binary or (len(printable) >= 3 and not printable[0].isspace()
                and printable[0] not in "\"'[]{};=:?<>|"):
            matches.append(match)
    irrelevant = len(raw_matches) - len(matches)
    if not matches:
        return [dict(classification="Irrelevant occurrence", occurrences=irrelevant,
            reason="PE byte/string occurrence has no plausible Windows path suffix")]
    # Regression fixtures deliberately demonstrate rejected input. Historical
    # records remain outside release payloads; no document or PE exemption.
    fixture = name.startswith("source/product/tools/tests/")
    if not fixture:
        raise ValueError("Unsupported drive dependency: " + name)
    return [dict(classification="Example or test fixture", occurrences=len(matches))]
