"""Revalidate a sealed disposable cache immediately before launcher execution."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import shutil

from cache_inventory import database, export_inventory, hash_stable, inventory, write_json
from cache_reconcile import roots


def gate(result_path: Path, expected_seed: Path, expected_arm: Path, evidence: Path,
         journal_directory: Path | None = None):
    seed, arm, evidence = roots(expected_seed, expected_arm, evidence)
    result_path = result_path.resolve()
    accepted = json.loads(result_path.read_text(encoding="utf-8"))
    if accepted.get("status") != "TESTED" or Path(accepted["seed"]).resolve() != seed or Path(accepted["arm"]).resolve() != arm:
        raise ValueError("Cache acceptance does not identify the exact seed and disposable destination")
    for field in ["source_changed_entries", "destination_missing_or_extra", "failed", "extra_entries", "final_identity_mismatches"]:
        if accepted.get(field) != 0:
            raise ValueError("Cache acceptance has unresolved or missing reconciliation field: " + field)
    if not accepted.get("files") or accepted.get("exclusions") != []:
        raise ValueError("A nonempty complete inventory without unexplained exclusions is required")
    for name, field in [("files.jsonl", "files_manifest_sha256"), ("discrepancies.jsonl", "discrepancies_sha256"),
                        ("source-after.jsonl", "source-after_sha256"), ("destination-after.jsonl", "destination-after_sha256"),
                        ("inventory.sqlite3", "journal_sha256")]:
        if hash_stable(result_path.parent / name)[0] != accepted.get(field):
            raise ValueError("Accepted cache evidence changed: " + name)
    evidence.mkdir(parents=True, exist_ok=False)
    journal = evidence / "inventory.sqlite3"
    if journal_directory:
        _, _, directory = roots(seed, arm, journal_directory)
        if directory == evidence or directory.is_relative_to(evidence) or evidence.is_relative_to(directory):
            raise ValueError("Working gate journal and retained evidence must not overlap")
        directory.mkdir(parents=True, exist_ok=False)
        journal = directory / "inventory.sqlite3"
    current = database(journal)
    try:
        current.execute("ATTACH DATABASE ? AS accepted", (f"file:{(result_path.parent / 'inventory.sqlite3').as_posix()}?mode=ro",))
        if current.execute("SELECT COUNT(*) FROM accepted.verified").fetchone()[0] != accepted["files"]:
            raise ValueError("Accepted hash journal is incomplete")
        counts = {}
        for label, root in [("source-current", seed), ("destination-current", arm)]:
            counts[label] = inventory(current, label, root)
            if counts[label]["errors"]:
                raise ValueError("Current cache inventory has errors")
            export_inventory(current, label, evidence / (label + ".jsonl"))
        mismatch_count = 0
        with (evidence / "identity-mismatches.jsonl").open("x", encoding="utf-8", newline="\n") as stream:
            for label, accepted_label in [("source-current", "source-after"), ("destination-current", "destination-after")]:
                for operation, query in [("changed-or-added", """SELECT path,kind,metadata FROM entries WHERE inventory=?
                    EXCEPT SELECT path,kind,metadata FROM accepted.entries WHERE inventory=?"""),
                    ("removed", """SELECT path,kind,metadata FROM accepted.entries WHERE inventory=?
                    EXCEPT SELECT path,kind,metadata FROM entries WHERE inventory=?""")]:
                    parameters = (label, accepted_label) if operation != "removed" else (accepted_label, label)
                    for relative, kind, encoded in current.execute(query, parameters):
                        write_json(stream, dict(inventory=label, operation=operation, path=relative, kind=kind, metadata=json.loads(encoded)))
                        mismatch_count += 1
        # This reuses per-file hashes only with stable NTFS IDs, ChangeTime,
        # byte lengths and LastWriteTime for both the immutable source and arm.
        result = dict(status="TESTED" if mismatch_count == 0 else "BLOCKED", seed=str(seed), arm=str(arm),
            cache_acceptance_sha256=hash_stable(result_path)[0], files_manifest_sha256=accepted["files_manifest_sha256"],
            files=accepted["files"], identity_mismatches=mismatch_count, counts=counts,
            verification="Complete fresh file identity inventories match the independently hashed acceptance journal",
            gameplay="BLOCKED")
        current.commit()
        current.close()
        current = None
        if journal_directory:
            with journal.open("rb") as incoming, (evidence / "inventory.sqlite3").open("xb") as outgoing:
                shutil.copyfileobj(incoming, outgoing, 1024 * 1024)
            if hash_stable(journal)[0] != hash_stable(evidence / "inventory.sqlite3")[0]:
                raise ValueError("Published launch gate journal failed hash verification")
        result["journal_sha256"] = hash_stable(evidence / "inventory.sqlite3")[0]
        with (evidence / "result.json").open("x", encoding="utf-8") as stream:
            json.dump(result, stream, indent=2)
        if mismatch_count:
            raise ValueError("Cache changed after acceptance; launcher execution refused")
        return result
    finally:
        if current is not None:
            current.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["result", "seed", "arm", "evidence"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--journal-directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(gate(args.result, args.seed, args.arm, args.evidence, args.journal_directory), indent=2))
