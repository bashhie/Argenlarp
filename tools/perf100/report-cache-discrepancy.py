"""Summarize preserved cache-copy inventories without traversing either cache."""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import sqlite3

from cache_inventory import hash_stable, write_json


def report(database_path: Path, output: Path):
    if output.exists():
        raise FileExistsError(output)
    connection = sqlite3.connect(f"file:{database_path.resolve().as_posix()}?mode=ro", uri=True)
    try:
        completed = dict(connection.execute("SELECT label,complete FROM inventories"))
        if not all(completed.get(label) == 1 for label in ["source-before", "destination-before"]):
            raise ValueError("Both source and destination inventories must complete before a discrepancy report")
        output.mkdir(parents=True, exist_ok=False)
    except BaseException:
        connection.close()
        raise
    summary = dict(status="PARTIALLY IMPLEMENTED", database=str(database_path.resolve()),
        database_sha256=hash_stable(database_path)[0], inventories={}, missing_families={},
        missing_extensions={}, size_mismatches=0, missing=0, extra=0,
        limitations=["Inventory metadata identifies missing and truncated members; byte equality requires complete per-file hashing",
            "A copy termination cause cannot be inferred from absent diagnostics alone"])
    try:
        for label, kind, count in connection.execute("SELECT inventory,kind,COUNT(*) FROM entries GROUP BY inventory,kind ORDER BY inventory,kind"):
            summary["inventories"].setdefault(label, {})[kind] = count
        query = """SELECT s.path,s.metadata,d.metadata FROM entries s LEFT JOIN entries d
            ON d.inventory='destination-before' AND d.path=s.path AND d.kind='file'
            WHERE s.inventory='source-before' AND s.kind='file' ORDER BY s.path"""
        families, extensions = Counter(), Counter()
        boundaries = {}
        with (output / "missing-and-size-mismatches.jsonl").open("x", encoding="utf-8", newline="\n") as stream:
            for relative, source_encoded, destination_encoded in connection.execute(query):
                source = json.loads(source_encoded)
                destination = json.loads(destination_encoded) if destination_encoded else None
                if destination is None:
                    category = "MISSING"
                    summary["missing"] += 1
                    family = "/".join(relative.split("/")[:2])
                    families[family] += 1
                    extensions[Path(relative).suffix or "extensionless"] += 1
                    boundary = boundaries.setdefault(family, dict(first_missing=relative, last_missing=relative))
                    boundary["last_missing"] = relative
                elif destination["bytes"] != source["bytes"]:
                    category = "SIZE_MISMATCH"
                    summary["size_mismatches"] += 1
                else:
                    continue
                write_json(stream, dict(path=relative, classification=category, file_type=Path(relative).suffix or "extensionless",
                    source_exists=True, destination_exists=destination is not None,
                    source_size=source["bytes"], destination_size=destination["bytes"] if destination else None,
                    source_metadata=source, destination_metadata=destination,
                    source_hash=None, destination_hash=None, copy_status="historical-copy-preserved",
                    error_code=None, retry_count=0, final_disposition="BLOCKED"))
        summary["extra"] = connection.execute("""SELECT COUNT(*) FROM entries d WHERE d.inventory='destination-before'
            AND NOT EXISTS(SELECT 1 FROM entries s WHERE s.inventory='source-before' AND s.path=d.path)""").fetchone()[0]
        summary["missing_families"], summary["missing_extensions"] = dict(sorted(families.items())), dict(sorted(extensions.items()))
        summary["boundaries"] = boundaries
        summary["inventory_errors"] = connection.execute("SELECT inventory,path,classification,code,message FROM errors ORDER BY inventory,path").fetchall()
        summary["report_sha256"] = hash_stable(output / "missing-and-size-mismatches.jsonl")[0]
        with (output / "summary.json").open("x", encoding="utf-8") as stream:
            json.dump(summary, stream, indent=2)
        return summary
    finally:
        connection.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(report(args.database, args.output), indent=2))
