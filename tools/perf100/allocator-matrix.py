"""Five preserved allocator arms, oracle checks, raw latency and batch distributions."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import time

SOURCE = "crates/larp-gpu/src/heaps/pages.rs"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def distribution(values: list[float]) -> dict:
    values = sorted(values)
    result = {f"p{p}_ns": values[max(0, math.ceil(len(values) * p / 100) - 1)] for p in [50, 90, 95, 99]}
    return dict(samples=len(values), **result, max_ns=max(values), mean_ns=statistics.mean(values),
                stdev_ns=statistics.stdev(values) if len(values) > 1 else 0)


def prepare(runtime: Path, deque: Path, fast: Path, output: Path) -> None:
    output.mkdir(parents=True, exist_ok=False)
    records = []
    for arm, source, revision in [("bitmap", runtime, "40c02bbe"), ("sorted_vec", runtime, "826ab7f"),
                                  ("word", runtime, "5dc694b"), ("deque", deque, None), ("fast", fast, "HEAD")]:
        if revision:
            data = subprocess.check_output(["git", "-C", str(source), "show", f"{revision}:{SOURCE}"])
            commit = subprocess.check_output(["git", "-C", str(source), "rev-parse", revision], text=True).strip()
        else:
            data, commit = (source / SOURCE).read_bytes(), "preserved uncommitted VecDeque source"
        (output / f"{arm}-original.rs").write_bytes(data)
        field = "runs.capacity() * std::mem::size_of::<Run>()" if arm in {"sorted_vec", "deque"} else "words.len() * 8"
        measured = data.split(b"#[cfg(test)]", 1)[0] + (
            f"\nimpl Pages {{ pub(super) fn metadata_bytes(&self) -> usize {{ self.{field} }} }}\n".encode())
        (output / f"{arm}.rs").write_bytes(measured)
        records.append(dict(arm=arm, commit=commit, source=str(source), original_sha256=sha(data), measured_sha256=sha(measured)))
    driver = Path(__file__).with_suffix(".rs").read_bytes()
    (output / "driver.rs").write_bytes(driver)
    command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=x86-64-v3", str(output / "driver.rs"), "-o", str(output / "matrix.exe")]
    compiler = subprocess.check_output(["rustc", "-vV"], text=True)
    (output / "inputs.json").write_text(json.dumps(dict(arms=records, compiler=compiler, command=command,
        driver_sha256=sha(driver), scope="Synthetic CPU allocator operations; no gameplay performance evidence",
        timing="Individual samples include clock overhead; batch distributions are amortized; round 0 is warmup",
        unavailable=["hardware cache misses", "CPU cycles", "internal search length", "internal metadata operation count", "production lock contention"]), indent=2) + "\n")
    subprocess.run(command, check=True)
    with (output / "oracle.log").open("xb") as log:
        subprocess.run([str(output / "matrix.exe"), "--verify-only"], stdout=log, stderr=subprocess.STDOUT, check=True)


def measure(output: Path) -> None:
    inputs = json.loads((output / "inputs.json").read_text())
    if sha((output / "driver.rs").read_bytes()) != inputs["driver_sha256"]:
        raise ValueError("Measured driver differs from retained source")
    for entry in inputs["arms"]:
        if sha((output / (entry["arm"] + ".rs")).read_bytes()) != entry["measured_sha256"]:
            raise ValueError("Measured arm differs from retained source")
    began = time.perf_counter()
    with (output / "samples.jsonl").open("xb") as log:
        subprocess.run([str(output / "matrix.exe")], stdout=log, stderr=subprocess.STDOUT, check=True)
    groups, clocks = {}, []
    with (output / "samples.jsonl").open() as stream:
        for line in stream:
            entry = json.loads(line)
            if entry["kind"] == "clock-overhead":
                clocks.append(entry["ns"])
            if entry["kind"] == "sample" and entry["round"] != 0:
                key = tuple(entry[k] for k in ["pages", "need", "scenario", "arm", "metric"])
                groups.setdefault(key, []).append(entry["ns"] / entry["operations"])
    results = []
    for key, values in sorted(groups.items()):
        result = dict(zip(["pages", "need", "scenario", "arm", "metric"], key), **distribution(values))
        result["throughput_operations_per_second"] = 1e9 / result["mean_ns"] if result["mean_ns"] else None
        results.append(result)
    (output / "summary.json").write_text(json.dumps(dict(status="TESTED", elapsed_seconds=time.perf_counter() - began,
        clock_overhead=distribution(clocks), samples_sha256=sha((output / "samples.jsonl").read_bytes()),
        percentile_scope=inputs["timing"], results=results), indent=2) + "\n")
    print(json.dumps(dict(status="TESTED", measurements=len(results), output=str(output))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["prepare", "measure"])
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runtime", type=Path)
    parser.add_argument("--deque", type=Path)
    parser.add_argument("--fast", type=Path)
    args = parser.parse_args()
    if args.action == "prepare":
        prepare(args.runtime.resolve(), args.deque.resolve(), args.fast.resolve(), args.output.resolve())
    else:
        measure(args.output.resolve())
