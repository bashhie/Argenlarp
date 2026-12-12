"""Import sealed cache identities without trusting interrupted or altered journals."""
from __future__ import annotations

import json
from pathlib import Path
import re
import sqlite3

from cache_inventory import hash_stable


def import_verified(connection, journal: Path, seed: Path) -> int:
    """Stream only identities bound to a complete, hash-sealed result.

    Destination identities may belong to another disposable arm. They cannot
    qualify for a destination reuse unless fresh file identities also match;
    unchanged source identities remain useful for forensic comparisons.
    """
    journal = journal.resolve(strict=True)
    result_path = journal.with_name("result.json")
    if not result_path.is_file():
        raise ValueError("Resume journal is not sealed by a completed result.json")
    result = json.loads(result_path.read_text(encoding="utf-8"))
    if result.get("status") not in {"TESTED", "BLOCKED"}:
        raise ValueError("Resume result has no completed reconciliation status")
    if Path(result.get("seed", "")).resolve() != seed.resolve():
        raise ValueError("Resume journal belongs to another immutable seed")
    if hash_stable(journal)[0] != result.get("journal_sha256"):
        raise ValueError("Resume journal failed its sealed SHA-256 verification")
    for name, field in [("files.jsonl", "files_manifest_sha256"),
                        ("discrepancies.jsonl", "discrepancies_sha256")]:
        if hash_stable(journal.with_name(name))[0] != result.get(field):
            raise ValueError("Resume evidence failed sealed verification: " + name)
    before_hash, before_identity = hash_stable(journal)
    previous = sqlite3.connect(journal.as_uri() + "?mode=ro", uri=True)
    imported = 0
    try:
        if previous.execute("PRAGMA quick_check").fetchone() != ("ok",):
            raise ValueError("Resume journal failed SQLite integrity verification")
        count = previous.execute("SELECT COUNT(*) FROM verified").fetchone()[0]
        if count != result.get("files") or count != result.get("verified"):
            raise ValueError("Resume journal verified count differs from its seal")
        for relative, source_encoded, destination_encoded, digest, encoded in previous.execute(
                "SELECT path,source_metadata,destination_metadata,sha256,row_json FROM verified ORDER BY path"):
            source, destination, row = map(json.loads, (source_encoded, destination_encoded, encoded))
            if (not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)
                    or row.get("path") != relative or row.get("source_hash") != digest
                    or row.get("destination_hash") != digest
                    or row.get("final_disposition") != "VERIFIED_IDENTICAL"
                    or row.get("source_metadata") != source
                    or row.get("destination_metadata") != destination):
                raise ValueError("Resume journal contains an inconsistent verified row: " + relative)
            # A zero/missing file ID or change time cannot justify skipping bytes.
            if not source.get("inode") or not source.get("change_ns"):
                continue
            current = connection.execute("SELECT metadata FROM entries WHERE inventory='source-before' AND path=? AND kind='file'",
                                         (relative,)).fetchone()
            if current is None or json.loads(current[0]) != source:
                continue
            connection.execute("INSERT INTO verified VALUES (?,?,?,?,?)",
                               (relative, source_encoded, destination_encoded, digest, encoded))
            imported += 1
        after_hash, after_identity = hash_stable(journal)
        if before_hash != after_hash or before_identity != after_identity:
            raise ValueError("Resume journal changed during import")
        connection.commit()
        return imported
    except BaseException:
        connection.rollback()
        raise
    finally:
        previous.close()
