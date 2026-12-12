"""Create a new disposable save/settings arm and verify every copied byte."""
import argparse
import json
from pathlib import Path
import shutil

from preserve import sha


def inventory(root: Path) -> list[dict]:
    return [dict(path=file.relative_to(root).as_posix(), bytes=file.stat().st_size, sha256=sha(file))
            for file in sorted(root.rglob("*")) if file.is_file()]


def clone(source: Path, destination: Path, manifest: Path) -> dict:
    source, destination, manifest = (p.resolve() for p in (source, destination, manifest))
    if source == destination or destination.is_relative_to(source) or source.is_relative_to(destination):
        raise ValueError("Source and disposable data arm must not overlap")
    if manifest.is_relative_to(source) or manifest.is_relative_to(destination):
        raise ValueError("Data-arm manifest must remain outside both data trees")
    if destination.exists():
        raise FileExistsError(f"Existing data arm is preserved; choose another destination: {destination}")
    if manifest.exists():
        raise FileExistsError(f"Existing data-arm manifest is preserved: {manifest}")
    if not source.is_dir():
        raise NotADirectoryError(source)
    # Reject links before copying: a disposable arm must never retain access to
    # a writable original through a symlink or Windows directory junction.
    for file in [source, *source.rglob("*")]:
        if file.is_symlink() or file.is_junction():
            raise ValueError(f"Linked data member cannot become disposable: {file}")
    expected = inventory(source)
    shutil.copytree(source, destination)
    actual = inventory(destination)
    if expected != actual or expected != inventory(source):
        raise ValueError(f"Data arm copy differs; preserve it and choose a new destination: {destination}")
    result = dict(status="TESTED", source=str(source), arm=str(destination), files=len(actual),
        bytes=sum(entry["bytes"] for entry in actual), files_manifest=actual)
    with manifest.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    args = parser.parse_args()
    result = clone(args.source.resolve(), args.destination.resolve(), args.manifest.resolve())
    print(json.dumps({key: value for key, value in result.items() if key != "files_manifest"}))
