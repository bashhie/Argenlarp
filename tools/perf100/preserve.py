"""Read-only continuation inventory; preserve source diffs and existing evidence.

No refs, worktrees, caches or protected files are changed. Run before tests or
measurements; each output directory must be new. Large cache contents and build
artifacts are deliberately not traversed by the source inventory.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def git(source: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(source), *args])


def inventory(source: Path, output: Path) -> dict:
    output.mkdir(parents=True, exist_ok=False)
    refs = git(source, "for-each-ref", "--format=%(refname) %(objectname)")
    (output / "refs.txt").write_bytes(refs)
    worktrees = git(source, "worktree", "list", "--porcelain")
    (output / "worktrees.txt").write_bytes(worktrees)
    records = []
    for line in worktrees.decode("utf-8").splitlines():
        if not line.startswith("worktree "):
            continue
        directory = Path(line.removeprefix("worktree "))
        item = {"directory": str(directory), "exists": directory.is_dir()}
        if directory.is_dir():
            slot = output / f"worktree-{len(records):02}"
            slot.mkdir()
            for name, arguments in (
                ("status.txt", ["status", "--porcelain=v2", "--branch", "--untracked-files=all"]),
                ("working.patch", ["diff", "--binary", "--no-ext-diff"]),
                ("index.patch", ["diff", "--cached", "--binary", "--no-ext-diff"]),
                ("head.txt", ["rev-parse", "HEAD", "HEAD^{tree}"]),
            ):
                (slot / name).write_bytes(git(directory, *arguments))
            untracked = git(directory, "ls-files", "--others", "--exclude-standard", "-z")
            items = []
            for raw in untracked.split(b"\0"):
                if not raw:
                    continue
                relative = raw.decode("utf-8")
                file = directory / relative
                items.append({"path": relative, "bytes": file.stat().st_size, "sha256": sha(file)})
                # Preserve source, not a second copy of arbitrary user data/binaries.
                if file.suffix.lower() in {".rs", ".py", ".ps1", ".ts", ".mjs", ".css", ".md", ".json", ".toml", ".patch"}:
                    copy = slot / "untracked" / relative
                    copy.parent.mkdir(parents=True, exist_ok=True)
                    copy.write_bytes(file.read_bytes())
            (slot / "untracked.json").write_text(json.dumps(items, indent=2), encoding="utf-8")
            item["snapshot"] = slot.name
        records.append(item)
    return {"repository": str(source), "refs_sha256": hashlib.sha256(refs).hexdigest(), "worktrees": records}


def protected(manifest: Path) -> dict:
    entries = json.loads(manifest.read_text(encoding="utf-8-sig"))
    checked, changed = [], []
    for entry in entries:
        file = Path(entry["path"])
        actual = sha(file) if file.is_file() else None
        item = {**entry, "actual_sha256": actual, "unchanged": actual == entry["sha256"]}
        checked.append(item)
        if not item["unchanged"]:
            changed.append(str(file))
    return {"checked": len(checked), "changed": changed, "files": checked}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--product", type=Path, required=True)
    parser.add_argument("--protected", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    result = {"runtime": inventory(args.runtime, args.output / "runtime"),
              "product": inventory(args.product, args.output / "product"),
              "protected": protected(args.protected)}
    (args.output / "inventory.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"worktrees": sum(len(result[r]["worktrees"]) for r in ("runtime", "product")),
                      "protected": {k: v for k, v in result["protected"].items() if k != "files"}}))
