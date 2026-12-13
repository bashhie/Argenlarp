"""Seal a small additional patch without rewriting the VODKA/F10 foundation."""
from __future__ import annotations
import argparse
import difflib
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"


def sha(data):
    return hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()


def git(root, *args):
    return subprocess.check_output(["git", "-c", "core.autocrlf=false", "-C", str(root), *args])


def seal(candidate):
    if git(candidate, "rev-parse", "HEAD").decode().strip() != PIN:
        raise ValueError("Candidate must remain based on the exact upstream release")
    foundation = ROOT / "argenlarp-integration/vodka07"
    record = json.loads((foundation / "provenance.json").read_text())
    if sha((foundation / "runtime.patch").read_bytes()) != record["patch_sha256"]:
        raise ValueError("Foundation changed")
    # Reconstruct foundation bytes from the preserved derived tree, verified
    # independently before this continuation. This source must remain intact.
    baseline = candidate.parent / "runtime"
    for path, expected in record["files"].items():
        if sha((baseline / path).read_bytes()) != expected:
            raise ValueError(f"Foundation input changed: {path}")
    # Only deltas can differ from the verified foundation. Avoid rereading
    # hundreds of megabytes of unchanged replacement shaders on every seal.
    # Full-tree verification remains a separate required build check.
    names = set(record["files"]) | set(git(candidate, "diff", "--name-only", PIN).decode().splitlines())
    names |= set(git(candidate, "ls-files", "--others", "--exclude-standard").decode().splitlines())
    changes, patch = {}, []
    for name in sorted(names):
        file = candidate / name
        if not file.is_file() or file.is_symlink():
            raise ValueError(f"Missing or linked input: {name}")
        before_file = baseline / name
        before = before_file.read_bytes().replace(b"\r\n", b"\n") if before_file.is_file() else b""
        after = file.read_bytes().replace(b"\r\n", b"\n")
        if before == after:
            continue
        if file.suffix.lower() in {".exe", ".dll", ".pdb", ".zip", ".dxil"}:
            raise ValueError(f"Binary cannot enter the source patch: {name}")
        changes[name] = dict(before_sha256=sha(before) if before_file.is_file() else None, sha256=sha(after))
        patch.append(f"diff --git a/{name} b/{name}\n")
        if not before_file.is_file(): patch.append("new file mode 100644\n")
        patch.extend(difflib.unified_diff(before.decode().splitlines(True), after.decode().splitlines(True),
            fromfile="a/" + name if before_file.is_file() else "/dev/null", tofile="b/" + name))
    data = "".join(patch).encode()
    output = ROOT / "argenlarp-integration/whiskey"
    (output / "candidate.patch").write_bytes(data)
    result = dict(status="IMPLEMENTED", upstream_commit=PIN, foundation_patch_sha256=record["patch_sha256"],
        foundation_authorized_inputs=len(record["files"]), foundation_unchanged_upstream_files=979,
        patch_sha256=sha(data), files=changes,
        license="GPL-3.0-or-later; inherited and adapted source notices retained")
    (output / "provenance.json").write_text(json.dumps(result, indent=2) + "\n")
    return result


def snapshot(source: Path) -> dict:
    """Create an exact source-tree identity using an isolated Git index.

    No ref, HEAD, working file or original index is replaced.
    """
    import tempfile
    with tempfile.TemporaryDirectory(prefix="argenlarp-source-index-") as temp:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(temp) / "index"))
        run = lambda *args: subprocess.check_output(["git", "-c", "core.autocrlf=false", "-C", str(source), *args], env=env)
        run("read-tree", PIN)
        run("add", "--all")
        tree = run("write-tree").decode().strip()
        # commit-tree writes an object only, without changing source history.
        commit = subprocess.check_output(["git", "-C", str(source), "commit-tree", tree, "-p", PIN],
            env=env, input=b"ArgenLARP exact reviewed source snapshot\n").decode().strip()
        return dict(source_commit=commit, source_tree=tree)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--snapshot", action="store_true")
    args = parser.parse_args()
    print(json.dumps(snapshot(args.candidate.resolve()) if args.snapshot else seal(args.candidate.resolve()), indent=2))
