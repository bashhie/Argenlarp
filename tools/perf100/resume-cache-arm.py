"""Reconcile or resume a disposable cache; the source seed is always read-only."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent))
from cache_reconcile import reconcile


def resume(seed: Path, arm: Path, evidence: Path, preserve_incomplete=False, **options):
    result = reconcile(seed, arm, evidence, repair=True,
                       preserve_incomplete=preserve_incomplete, **options)
    if result["status"] != "TESTED":
        raise ValueError("Cache reconciliation failed; preserve the arm and inspect discrepancies.jsonl")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["seed", "arm", "evidence"]:
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--preserve-incomplete", action="store_true")
    parser.add_argument("--read-only", action="store_true", help="Compare without modifying the destination")
    parser.add_argument("--inventory-only", action="store_true", help="Forensic path inventory, never an acceptance pass")
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--retries", type=int, default=2)
    parser.add_argument("--resume-from", type=Path, help="Prior inventory.sqlite3 with verified file identities")
    parser.add_argument("--journal-directory", type=Path, help="New metadata journal directory on a faster disk; final journal is verified in evidence")
    args = parser.parse_args()
    result = reconcile(args.seed, args.arm, args.evidence,
        repair=not args.read_only and not args.inventory_only,
        preserve_incomplete=args.preserve_incomplete, workers=args.workers,
        retries=args.retries, resume_from=args.resume_from, inventory_only=args.inventory_only,
        journal_directory=args.journal_directory)
    print(json.dumps(result, indent=2))
    raise SystemExit(0 if result["status"] == "TESTED" else 1)
