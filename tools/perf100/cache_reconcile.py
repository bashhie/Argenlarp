"""Bounded, resumable cache reconciliation with immutable per-attempt evidence."""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import errno
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import threading
import time
import uuid

from cache_inventory import database, export_inventory, hash_stable, handle_matches, inventory, metadata, write_json, changed


class CacheFailure(ValueError):
    def __init__(self, classification, message, code=None):
        super().__init__(message)
        self.classification, self.code = classification, code


def roots(seed, arm, evidence):
    result = []
    for path in (seed, arm, evidence):
        path = Path(os.path.abspath(path))
        for parent in [path, *path.parents]:
            if parent.exists() and (parent.is_symlink() or parent.is_junction()):
                raise ValueError(f"PATH_ERROR: linked path component: {parent}")
        result.append(path)
    for index, left in enumerate(result):
        for right in result[index + 1:]:
            if left == right or left.is_relative_to(right) or right.is_relative_to(left):
                raise ValueError("Cache seed, disposable arm and evidence must not overlap")
    if not result[0].is_dir():
        raise NotADirectoryError(result[0])
    return result


def classification(exc, writing=False):
    if isinstance(exc, CacheFailure):
        return exc.classification, exc.code
    code = getattr(exc, "winerror", None) or getattr(exc, "errno", None)
    if isinstance(exc, PermissionError):
        return "ACCESS_DENIED", code
    if "SOURCE_CHANGED_DURING_COPY" in str(exc):
        return "SOURCE_CHANGED_DURING_COPY", code
    if isinstance(exc, (FileNotFoundError, NotADirectoryError)) or "PATH_ERROR" in str(exc):
        return "PATH_ERROR", code
    return ("WRITE_ERROR" if writing else "READ_ERROR"), code


def atomic_copy(source, destination, expected, expected_hash, retained, staging, cancellation=None):
    """Publish only a fully written, independently hashed file on the same volume."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    staging.mkdir(parents=True, exist_ok=True)
    if staging.stat().st_dev != destination.parent.stat().st_dev:
        raise CacheFailure("PATH_ERROR", "Atomic cache publication requires evidence on the destination volume")
    temporary = staging / (uuid.uuid4().hex + ".partial")
    try:
        digest = hashlib.sha256()
        with source.open("rb") as incoming, temporary.open("xb") as outgoing:
            if not handle_matches(os.fstat(incoming.fileno()), expected):
                raise CacheFailure("SOURCE_CHANGED_DURING_COPY", str(source))
            while block := incoming.read(1024 * 1024):
                if cancellation and cancellation.is_set():
                    raise CacheFailure("READ_ERROR", "Cancellation requested; partial retained in evidence", "CANCELLED")
                outgoing.write(block)
                digest.update(block)
            outgoing.flush()
            os.fsync(outgoing.fileno())
            if not handle_matches(os.fstat(incoming.fileno()), expected) or metadata(source) != expected:
                raise CacheFailure("SOURCE_CHANGED_DURING_COPY", str(source))
        if digest.hexdigest() != expected_hash:
            raise CacheFailure("SOURCE_CHANGED_DURING_COPY", f"Source digest changed: {source}")
        if hash_stable(temporary)[0] != expected_hash:
            raise CacheFailure("HASH_MISMATCH", f"Written bytes failed readback: {temporary}")
        shutil.copystat(source, temporary)
        if destination.exists():
            retained.parent.mkdir(parents=True, exist_ok=True)
            os.rename(destination, retained)
        # rename deliberately refuses an existing target on Windows. On POSIX,
        # link publishes without replacement and leaves crash evidence intact.
        if os.name == "nt":
            os.rename(temporary, destination)
        else:
            os.link(temporary, destination)
            temporary.unlink()
        published_hash, published_metadata = hash_stable(destination)
        if published_hash != expected_hash:
            raise CacheFailure("HASH_MISMATCH", f"Published bytes changed: {destination}")
        return published_metadata
    except BaseException:
        # An interrupted partial remains evidence and cannot be mistaken for a
        # cache entry. The next inventory rejects it until it is preserved.
        raise


def process_file(seed, arm, evidence, relative, source_meta, destination_meta,
                 repair, preserve_incomplete, retries, cached=None, cancellation=None):
    source, destination = seed / relative, arm / relative
    row = dict(path=relative, file_type=(source.suffix or "extensionless"),
        source_exists=True, destination_exists=destination_meta is not None,
        source_size=source_meta["bytes"], destination_size=destination_meta["bytes"] if destination_meta else None,
        source_hash=None, destination_hash=None, source_metadata=source_meta,
        destination_metadata=destination_meta, error_code=None, retry_count=0,
        classification="MISSING", copy_status="pending", final_disposition="BLOCKED")
    writing = False
    for attempt in range(retries + 1):
        row["retry_count"] = attempt
        try:
            if cancellation and cancellation.is_set():
                raise CacheFailure("READ_ERROR", "Cancellation requested before file processing", "CANCELLED")
            if destination_meta and source_meta["inode"] and (source_meta["device"], source_meta["inode"]) == (destination_meta["device"], destination_meta["inode"]):
                raise CacheFailure("PATH_ERROR", "Disposable cache member is a hard link to its immutable seed: " + relative)
            # Reuse requires the exact file identity from this tool, and fresh
            # metadata checks of both paths; old size-only manifests do not qualify.
            if cached and cached["source_metadata"] == source_meta and cached["destination_metadata"] == destination_meta:
                if metadata(source) == source_meta and metadata(destination) == destination_meta:
                    row.update(source_hash=cached["sha256"], destination_hash=cached["sha256"],
                        classification="VERIFIED_IDENTICAL", copy_status="reused-verified", final_disposition="VERIFIED_IDENTICAL")
                    return row
            if cached and cached["source_metadata"] == source_meta and metadata(source) == source_meta:
                expected = cached["sha256"]
            else:
                expected, _ = hash_stable(source, source_meta)
            row["source_hash"] = expected
            if destination_meta is not None:
                actual, observed = hash_stable(destination, destination_meta)
                row.update(destination_hash=actual, destination_metadata=observed)
                row["classification"] = "SIZE_MISMATCH" if observed["bytes"] != source_meta["bytes"] else "HASH_MISMATCH" if actual != expected else "VERIFIED_IDENTICAL"
            if row["classification"] != "VERIFIED_IDENTICAL" and repair:
                if destination_meta and not preserve_incomplete:
                    raise CacheFailure(row["classification"], "Existing bytes differ; preserve before resuming: " + relative)
                writing = True
                retained = evidence / "incomplete" / relative
                if destination_meta and metadata(destination) != destination_meta:
                    raise CacheFailure("WRITE_ERROR", "Destination changed before preservation: " + relative)
                info = atomic_copy(source, destination, source_meta, expected, retained, evidence / "partials", cancellation)
                row.update(destination_exists=True, destination_size=info["bytes"],
                           destination_metadata=info, destination_hash=expected, copy_status="copied-and-verified")
                if destination_meta:
                    row["preserved_at"] = str(retained)
            elif row["classification"] == "VERIFIED_IDENTICAL":
                row["copy_status"] = "verified-existing"
            if row["destination_hash"] == expected and row["destination_size"] == source_meta["bytes"]:
                if metadata(source) != source_meta:
                    raise CacheFailure("SOURCE_CHANGED_DURING_COPY", str(source))
                row["final_disposition"] = "VERIFIED_IDENTICAL"
            return row
        except (OSError, ValueError) as exc:
            category, code = classification(exc, writing)
            # A changed source is rejected against the fixed initial inventory.
            # Transient sharing/busy errors retry with bounded backoff.
            transient = code in {errno.EAGAIN, errno.EBUSY, errno.EINTR, 32, 33}
            if transient and attempt < retries and not writing:
                time.sleep(min(0.1 * 2 ** attempt, 1.0))
                continue
            row.update(classification=category, error_code=code, error=str(exc),
                       copy_status="failed", final_disposition=category)
            return row
    raise AssertionError("unreachable")


def reconcile(seed, arm, evidence, *, repair=False, preserve_incomplete=False,
              workers=4, retries=2, resume_from=None, inventory_only=False,
              journal_directory=None):
    if not 1 <= workers <= 8 or not 0 <= retries <= 5:
        raise ValueError("workers must be 1..8 and retries 0..5")
    seed, arm, evidence = roots(seed, arm, evidence)
    if evidence.exists():
        raise FileExistsError("Existing cache verification evidence is preserved")
    if not arm.is_dir():
        if repair:
            arm.mkdir(parents=True, exist_ok=False)
        else:
            raise NotADirectoryError(arm)
    evidence.mkdir(parents=True)
    journal = evidence / "inventory.sqlite3"
    if journal_directory:
        _, _, directory = roots(seed, arm, journal_directory)
        directory.mkdir(parents=True, exist_ok=False)
        journal = directory / "inventory.sqlite3"
    connection = database(journal)
    started = datetime.now(timezone.utc).isoformat()
    try:
        summary = dict(status="BLOCKED", seed=str(seed), arm=str(arm), started_utc=started,
            exclusions=[], workers=workers, pending_limit=workers * 4, retry_limit=retries,
            working_journal=str(journal), source_commit=None)
        import subprocess
        try:
            summary["source_commit"] = subprocess.check_output(["git", "-C", str(Path(__file__).resolve().parents[2]), "rev-parse", "HEAD"], text=True).strip()
        except (OSError, subprocess.CalledProcessError):
            pass
        for label, root in [("source-before", seed), ("destination-before", arm)]:
            summary[label] = inventory(connection, label, root)
            summary[label + "_sha256"] = export_inventory(connection, label, evidence / (label + ".jsonl"))
            print(json.dumps(dict(inventory=label, **summary[label])), flush=True)
        with (evidence / "inventory-errors.jsonl").open("x", encoding="utf-8", newline="\n") as errors:
            for label, relative, category, code, message in connection.execute("SELECT * FROM errors ORDER BY inventory,path"):
                write_json(errors, dict(inventory=label, path=relative, classification=category, error_code=code, error=message))
        if summary["source-before"]["errors"] or summary["destination-before"]["errors"]:
            raise CacheFailure("PATH_ERROR", "Inventory errors must be resolved; inspect inventory.sqlite3 errors")
        if not summary["source-before"]["files"]:
            raise ValueError("Cache seed is empty")
        extra = connection.execute("""SELECT COUNT(*) FROM entries d WHERE d.inventory='destination-before'
            AND NOT EXISTS(SELECT 1 FROM entries s WHERE s.inventory='source-before' AND s.path=d.path)""").fetchone()[0]
        summary["extra_entries"] = extra
        conflicts = connection.execute("""SELECT COUNT(*) FROM entries s JOIN entries d ON s.path=d.path
            WHERE s.inventory='source-before' AND d.inventory='destination-before' AND s.kind<>d.kind""").fetchone()[0]
        summary["path_type_conflicts"] = conflicts
        missing = connection.execute("""SELECT COUNT(*) FROM entries s WHERE s.inventory='source-before' AND s.kind='file'
            AND NOT EXISTS(SELECT 1 FROM entries d WHERE d.inventory='destination-before' AND d.path=s.path AND d.kind='file')""").fetchone()[0]
        summary["missing_files"] = missing
        if repair and extra:
            raise CacheFailure("PATH_ERROR", "Disposable arm has additional entries; preserve it and select another arm")
        if conflicts:
            raise CacheFailure("PATH_ERROR", "File/directory collisions must be resolved explicitly")
        if repair:
            for relative, in connection.execute("SELECT path FROM entries WHERE inventory='source-before' AND kind='directory' ORDER BY path"):
                (arm / relative).mkdir(parents=True, exist_ok=True)
        if resume_from:
            from cache_resume import import_verified
            summary["resumed_identities"] = import_verified(connection, Path(resume_from), seed)
        counts = dict(verified=0, copied=0, preserved_incomplete=0, failed=0)
        cancellation = threading.Event()
        previous_handlers = {}
        if threading.current_thread() is threading.main_thread():
            for event in (signal.SIGINT, signal.SIGTERM):
                previous_handlers[event] = signal.signal(event, lambda *_: cancellation.set())
        query = """SELECT s.path,s.metadata,d.metadata FROM entries s LEFT JOIN entries d
            ON d.inventory='destination-before' AND d.path=s.path AND d.kind='file'
            WHERE s.inventory='source-before' AND s.kind='file' ORDER BY s.path"""
        cursor = connection.execute(query)
        with (evidence / "discrepancies.jsonl").open("x", encoding="utf-8", newline="\n") as report:
            with ThreadPoolExecutor(max_workers=workers) as pool:
                while batch := cursor.fetchmany(workers * 4):
                    tasks = []
                    for relative, source_encoded, destination_encoded in batch:
                        source_meta = json.loads(source_encoded)
                        destination_meta = json.loads(destination_encoded) if destination_encoded else None
                        if inventory_only:
                            row = dict(path=relative, file_type=Path(relative).suffix or "extensionless",
                                source_exists=True, destination_exists=destination_meta is not None,
                                source_size=source_meta["bytes"], destination_size=destination_meta["bytes"] if destination_meta else None,
                                source_hash=None, destination_hash=None, source_metadata=source_meta,
                                destination_metadata=destination_meta, classification="MISSING" if destination_meta is None else "SIZE_MISMATCH" if destination_meta["bytes"] != source_meta["bytes"] else "UNVERIFIED",
                                copy_status="inventory-only", error_code=None, retry_count=0, final_disposition="BLOCKED")
                            write_json(report, row)
                            continue
                        cached_row = connection.execute("SELECT source_metadata,destination_metadata,sha256 FROM verified WHERE path=?", (relative,)).fetchone()
                        cached = dict(source_metadata=json.loads(cached_row[0]), destination_metadata=json.loads(cached_row[1]), sha256=cached_row[2]) if cached_row else None
                        tasks.append(pool.submit(process_file, seed, arm, evidence, relative, source_meta,
                            destination_meta, repair, preserve_incomplete, retries, cached, cancellation))
                    for future in tasks:
                        row = future.result()
                        write_json(report, row)
                        if row["final_disposition"] == "VERIFIED_IDENTICAL":
                            counts["verified"] += 1
                            counts["copied"] += row["copy_status"] == "copied-and-verified"
                            counts["preserved_incomplete"] += "preserved_at" in row
                            connection.execute("INSERT OR REPLACE INTO verified VALUES (?,?,?,?,?)", (row["path"],
                                json.dumps(row["source_metadata"], sort_keys=True), json.dumps(row["destination_metadata"], sort_keys=True), row["source_hash"], json.dumps(row, sort_keys=True)))
                        else:
                            counts["failed"] += 1
                            connection.execute("DELETE FROM verified WHERE path=?", (row["path"],))
                    # FULL transactions remain durable. Bound journal commits to
                    # at most 1024 completed files instead of seeking the disk
                    # for every 16-file queue batch; interruption rechecks the
                    # bounded uncommitted tail rather than trusting it.
                    if (counts["verified"] + counts["failed"]) % 1024 == 0:
                        connection.commit()
                    report.flush()
                    if cancellation.is_set():
                        raise CacheFailure("READ_ERROR", "Cancelled safely; verified journal and partials preserved", "CANCELLED")
                    if counts["verified"] and counts["verified"] % 1024 == 0:
                        print(json.dumps(dict(progress=counts, total=summary["source-before"]["files"])), flush=True)
                for relative, kind, encoded in connection.execute("""SELECT d.path,d.kind,d.metadata FROM entries d
                    WHERE d.inventory='destination-before' AND NOT EXISTS (
                    SELECT 1 FROM entries s WHERE s.inventory='source-before' AND s.path=d.path) ORDER BY d.path"""):
                    info = json.loads(encoded)
                    write_json(report, dict(path=relative, file_type=Path(relative).suffix or kind,
                        source_exists=False, destination_exists=True, source_size=None, destination_size=info["bytes"],
                        source_hash=None, destination_hash=None, source_metadata=None, destination_metadata=info,
                        classification="DUPLICATE_OR_COLLISION", copy_status="unexpected-destination-member",
                        error_code=None, retry_count=0, final_disposition="DUPLICATE_OR_COLLISION"))
                    counts["failed"] += 1
        summary.update(counts)
        connection.commit()
        for event, handler in previous_handlers.items():
            signal.signal(event, handler)
        previous_handlers.clear()
        for label, root in [("source-after", seed), ("destination-after", arm)]:
            summary[label] = inventory(connection, label, root)
            summary[label + "_sha256"] = export_inventory(connection, label, evidence / (label + ".jsonl"))
        summary["source_changed_entries"] = changed(connection, "source-before", "source-after")
        summary["destination_missing_or_extra"] = connection.execute("""SELECT COUNT(*) FROM (
            SELECT path,kind FROM entries WHERE inventory='source-after'
            EXCEPT SELECT path,kind FROM entries WHERE inventory='destination-after')""").fetchone()[0] + connection.execute("""SELECT COUNT(*) FROM (
            SELECT path,kind FROM entries WHERE inventory='destination-after'
            EXCEPT SELECT path,kind FROM entries WHERE inventory='source-after')""").fetchone()[0]
        summary["files"] = counts["verified"]
        summary["bytes"] = summary["source-before"]["bytes"]
        with (evidence / "files.jsonl").open("x", encoding="utf-8", newline="\n") as stream:
            for relative, encoded, digest in connection.execute("SELECT path,source_metadata,sha256 FROM verified ORDER BY path"):
                write_json(stream, dict(path=relative, bytes=json.loads(encoded)["bytes"], sha256=digest))
        summary["files_manifest_sha256"] = hash_stable(evidence / "files.jsonl")[0]
        summary["discrepancies_sha256"] = hash_stable(evidence / "discrepancies.jsonl")[0]
        if (not inventory_only and not counts["failed"] and counts["verified"] == summary["source-before"]["files"]
                and not summary["source_changed_entries"] and not summary["destination_missing_or_extra"]
                and not summary["source-after"]["errors"] and not summary["destination-after"]["errors"]):
            # Reconcile the exact identities verified by workers with the final inventory.
            mismatches = 0
            with (evidence / "final-identity-mismatches.jsonl").open("x", encoding="utf-8", newline="\n") as errors:
                for relative, source_encoded, destination_encoded in connection.execute("SELECT path,source_metadata,destination_metadata FROM verified ORDER BY path"):
                    for label, encoded in [("source-after", source_encoded), ("destination-after", destination_encoded)]:
                        observed = connection.execute("SELECT metadata FROM entries WHERE inventory=? AND path=?", (label, relative)).fetchone()
                        if observed is None or json.loads(observed[0]) != json.loads(encoded):
                            write_json(errors, dict(path=relative, inventory=label,
                                classification="SOURCE_CHANGED_DURING_COPY" if label == "source-after" else "WRITE_ERROR",
                                verified_metadata=json.loads(encoded), final_metadata=json.loads(observed[0]) if observed else None))
                            mismatches += 1
            summary["final_identity_mismatches"] = mismatches
            if not mismatches:
                summary["status"] = "TESTED"
        summary["finished_utc"] = datetime.now(timezone.utc).isoformat()
        if journal_directory:
            target_journal = evidence / "inventory.sqlite3"
            with target_journal.open("xb") as outgoing, journal.open("rb") as incoming:
                shutil.copyfileobj(incoming, outgoing, 1024 * 1024)
            if hash_stable(target_journal)[0] != hash_stable(journal)[0]:
                raise CacheFailure("WRITE_ERROR", "Published journal failed integrity comparison")
        summary["journal_sha256"] = hash_stable(evidence / "inventory.sqlite3")[0]
        with (evidence / "result.json").open("x", encoding="utf-8") as stream:
            json.dump(summary, stream, indent=2)
        return summary
    except BaseException as exc:
        with (evidence / "failure.json").open("x", encoding="utf-8") as stream:
            json.dump(dict(status="BLOCKED", error=str(exc), classification=classification(exc)[0]), stream, indent=2)
        raise
    finally:
        for event, handler in locals().get("previous_handlers", {}).items():
            signal.signal(event, handler)
        connection.close()
