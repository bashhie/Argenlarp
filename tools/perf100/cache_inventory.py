"""Disk-backed deterministic cache inventories; no links or ignored entries."""
from __future__ import annotations

import hashlib
from functools import lru_cache
import json
import os
from pathlib import Path
import sqlite3
import stat
import time
import unicodedata


@lru_cache(maxsize=1)
def windows_api():
    import ctypes
    from ctypes import wintypes
    class BasicInfo(ctypes.Structure):
        _fields_ = [(name, ctypes.c_int64) for name in
                    ["creation", "access", "write", "change"]] + [("attributes", wintypes.DWORD)]
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
        ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
    kernel.CreateFileW.restype = wintypes.HANDLE
    kernel.GetFileInformationByHandleEx.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    return ctypes, kernel, BasicInfo


def change_time(path: Path, info: os.stat_result) -> int:
    if os.name != "nt":
        return info.st_ctime_ns
    # Python 3.12 reports Windows ctime differently for stat and fstat. NTFS
    # ChangeTime also detects same-size writes with a restored LastWriteTime.
    ctypes, kernel, BasicInfo = windows_api()
    native = str(path.absolute())
    if not native.startswith("\\\\?\\"):
        native = "\\\\?\\UNC\\" + native[2:] if native.startswith("\\\\") else "\\\\?\\" + native
    handle = kernel.CreateFileW(native, 0x80, 7, None, 3, 0x02200000, None)
    if handle == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        basic = BasicInfo()
        if not kernel.GetFileInformationByHandleEx(handle, 0, ctypes.byref(basic), ctypes.sizeof(basic)):
            raise ctypes.WinError(ctypes.get_last_error())
        return basic.change * 100
    finally:
        kernel.CloseHandle(handle)


def canonical(value: str) -> str:
    return unicodedata.normalize("NFC", value).casefold()


def identity(info: os.stat_result, path: Path | None = None) -> dict:
    return dict(bytes=info.st_size, mtime_ns=info.st_mtime_ns,
                change_ns=change_time(path, info) if path else None, device=info.st_dev, inode=info.st_ino,
                attributes=getattr(info, "st_file_attributes", 0))


def handle_matches(info: os.stat_result, expected: dict) -> bool:
    actual = identity(info)
    return all(value == expected[key] for key, value in actual.items() if key != "change_ns")


def metadata(path: Path) -> dict:
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
        raise ValueError(f"PATH_ERROR: expected regular non-reparse file: {path}")
    return identity(info, path)


def hash_stable(path: Path, expected: dict | None = None) -> tuple[str, dict]:
    before = metadata(path)
    if expected is not None and expected != before:
        raise ValueError(f"SOURCE_CHANGED_DURING_COPY: {path}")
    with path.open("rb") as stream:
        if not handle_matches(os.fstat(stream.fileno()), before):
            raise ValueError(f"SOURCE_CHANGED_DURING_COPY: {path}")
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if not handle_matches(os.fstat(stream.fileno()), before):
            raise ValueError(f"SOURCE_CHANGED_DURING_COPY: {path}")
    if metadata(path) != before:
        raise ValueError(f"SOURCE_CHANGED_DURING_COPY: {path}")
    return digest, before


def write_json(stream, row: dict) -> None:
    stream.write(json.dumps(row, sort_keys=True, ensure_ascii=True, separators=(",", ":")) + "\n")


def database(path: Path) -> sqlite3.Connection:
    connection = sqlite3.connect(path, uri=True)
    connection.execute("PRAGMA cache_size=-8192")
    connection.execute("PRAGMA temp_store=FILE")
    connection.execute("PRAGMA synchronous=FULL")
    connection.executescript("""
        CREATE TABLE IF NOT EXISTS entries (
            inventory TEXT NOT NULL, path TEXT NOT NULL, normalized TEXT NOT NULL,
            kind TEXT NOT NULL, metadata TEXT NOT NULL,
            PRIMARY KEY(inventory,path));
        CREATE INDEX IF NOT EXISTS normalized_entries ON entries(inventory,normalized);
        CREATE TABLE IF NOT EXISTS traversal (path TEXT PRIMARY KEY, done INTEGER DEFAULT 0);
        CREATE TABLE IF NOT EXISTS errors (inventory TEXT, path TEXT, classification TEXT,
                                           code TEXT, message TEXT);
        CREATE TABLE IF NOT EXISTS verified (path TEXT PRIMARY KEY, source_metadata TEXT,
            destination_metadata TEXT, sha256 TEXT, row_json TEXT);
        CREATE TABLE IF NOT EXISTS inventories (label TEXT PRIMARY KEY, complete INTEGER, summary TEXT);
    """)
    return connection


def inventory(connection: sqlite3.Connection, label: str, root: Path) -> dict:
    """Scandir errors and reparse points are evidence, never empty directories."""
    connection.execute("DELETE FROM entries WHERE inventory=?", (label,))
    connection.execute("DELETE FROM errors WHERE inventory=?", (label,))
    connection.execute("INSERT OR REPLACE INTO inventories VALUES (?,0,NULL)", (label,))
    connection.execute("DELETE FROM traversal")
    connection.execute("INSERT INTO traversal(path) VALUES ('')")
    summary = dict(files=0, directories=0, bytes=0, hidden=0, system=0,
                    reparse=0, unicode=0, long_paths=0, maximum_depth=0, errors=0)
    last_progress = time.monotonic()

    def error(relative, classification, code, message):
        connection.execute("INSERT INTO errors VALUES (?,?,?,?,?)",
                           (label, relative, classification, str(code), message))
        summary["errors"] += 1

    root_info = root.lstat()
    if not stat.S_ISDIR(root_info.st_mode) or getattr(root_info, "st_file_attributes", 0) & 0x400:
        raise ValueError(f"PATH_ERROR: inventory root is not a physical directory: {root}")
    while True:
        pending = connection.execute("SELECT path FROM traversal WHERE done=0 ORDER BY path LIMIT 1").fetchone()
        if pending is None:
            break
        relative_dir = pending[0]
        try:
            with os.scandir(root / relative_dir) as iterator:
                for entry in iterator:
                    relative = (Path(relative_dir) / entry.name).as_posix()
                    try:
                        # DirEntry.stat omits Windows file IDs on Python 3.12.
                        # Path.lstat and fstat retain the actual NTFS identity.
                        info = Path(entry.path).lstat()
                        attributes = getattr(info, "st_file_attributes", 0)
                        reparse = stat.S_ISLNK(info.st_mode) or bool(attributes & 0x400)
                        kind = "reparse" if reparse else "directory" if stat.S_ISDIR(info.st_mode) else "file" if stat.S_ISREG(info.st_mode) else "special"
                        connection.execute("INSERT INTO entries VALUES (?,?,?,?,?)",
                            (label, relative, canonical(relative), kind, json.dumps(identity(info, Path(entry.path)), sort_keys=True)))
                        summary["maximum_depth"] = max(summary["maximum_depth"], relative.count("/") + 1)
                        summary["hidden"] += bool(attributes & 2)
                        summary["system"] += bool(attributes & 4)
                        summary["unicode"] += not relative.isascii()
                        summary["long_paths"] += len(str(root / relative)) >= 260
                        if kind == "directory":
                            summary["directories"] += 1
                            connection.execute("INSERT INTO traversal(path) VALUES (?)", (relative,))
                        elif kind == "file":
                            summary["files"] += 1
                            summary["bytes"] += info.st_size
                        else:
                            summary["reparse"] += reparse
                            error(relative, "PATH_ERROR", kind, "Linked or special entries cannot be silently excluded")
                        if summary["files"] % 1024 == 0:
                            connection.commit()
                    except OSError as exc:
                        error(relative, "ACCESS_DENIED" if isinstance(exc, PermissionError) else "READ_ERROR",
                              getattr(exc, "winerror", None) or exc.errno, str(exc))
        except OSError as exc:
            error(relative_dir, "ACCESS_DENIED" if isinstance(exc, PermissionError) else "READ_ERROR",
                  getattr(exc, "winerror", None) or exc.errno, str(exc))
        connection.execute("UPDATE traversal SET done=1 WHERE path=?", (relative_dir,))
        connection.commit()
        if time.monotonic() - last_progress >= 10:
            print(json.dumps(dict(inventory=label, phase="enumerating", complete=False,
                                  **summary)), flush=True)
            last_progress = time.monotonic()
    for normalized, count in connection.execute("SELECT normalized,COUNT(*) FROM entries WHERE inventory=? GROUP BY normalized HAVING COUNT(*)>1", (label,)):
        error(normalized, "DUPLICATE_OR_COLLISION", count, "Case or Unicode normalization collision requires explicit resolution")
    connection.execute("UPDATE inventories SET complete=1,summary=? WHERE label=?", (json.dumps(summary, sort_keys=True), label))
    connection.commit()
    return summary


def export_inventory(connection, label: str, path: Path) -> str:
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        for relative, kind, encoded in connection.execute("SELECT path,kind,metadata FROM entries WHERE inventory=? ORDER BY path", (label,)):
            write_json(stream, dict(path=relative, kind=kind, metadata=json.loads(encoded)))
    return hash_stable(path)[0]


def changed(connection, before: str, after: str) -> int:
    return sum(connection.execute("""SELECT COUNT(*) FROM (
        SELECT path,kind,metadata FROM entries WHERE inventory=?
        EXCEPT SELECT path,kind,metadata FROM entries WHERE inventory=?)""",
        pair).fetchone()[0] for pair in [(before, after), (after, before)])
