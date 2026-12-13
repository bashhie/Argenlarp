"""Reject private build locations and credentials in public release payloads."""
from pathlib import Path
import re


SECRET_PATTERNS = [
    re.compile(rb"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(rb"gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{50,}"),
    re.compile(rb"AKIA[A-Z0-9]{16}"),
    re.compile(rb"(?:https?|ssh)://[^\s/:]+:[A-Za-z0-9][^\s/@${}]+@", re.I),
]


def check_payload(name, data, private_roots=()):
    # Normalize slash spelling, JSON escaping and UTF-16 strings. This also
    # checks PE images and symbols rather than silently exempting them.
    normalized = data.replace(b"\0", b"").replace(b"\\", b"/").lower()
    while b"//" in normalized:
        normalized = normalized.replace(b"//", b"/")
    roots = [str(Path.home()), *private_roots]
    for root in roots:
        marker = str(root).replace("\\", "/").rstrip("/").lower().encode()
        if marker and marker in normalized:
            raise ValueError("Private builder path: " + name)
    # Named user fixtures in tests are intentional examples, not evidence from
    # a builder. Their exact content remains available to sanitization tests.
    fixture = name.startswith(("source/product/tools/measure/tests/", "source/product/tools/tests/"))
    sample_users = {
        "apps/larp/src/mods.rs": {b"me"},
        "apps/larp/src/ziplogs.rs": {b"alice", b"bob", b"x", b"y", b"example", b"example name", b"t\xc3\xa9st-user"},
        "crates/larp-hle/src/settings/share.rs": {b"someone"},
    }
    allowed = next((users for path, users in sample_users.items()
        if name in {"source/product/" + path, "source/runtime/" + path}), set())
    if not fixture:
        for match in re.finditer(rb"(?:(?<![a-z0-9])[a-z]:/users/|(?<![a-z0-9:/])/(?:home|users)/)([^/\r\n\"<>`]+?)/", normalized):
            user = match[1]
            if not re.match(rb"[a-z0-9_\x80-\xff]", user):
                continue  # Shell globs, redacted placeholders and path patterns.
            if user not in allowed | {b"public", b"default", b".."} and not user.startswith((b"$", b"%")):
                raise ValueError("Private user directory: " + name)
    if any(pattern.search(data.replace(b"\0", b"")) for pattern in SECRET_PATTERNS):
        raise ValueError("Credential material: " + name)
