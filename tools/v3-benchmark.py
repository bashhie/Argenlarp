"""Run bounded offline before/after checks with isolated data and disposable caches.

Never launches gameplay, never uses a default/live cache, never packages inputs.
The corpus is a deterministic sample of existing extracted shader containers.
"""
import argparse
import csv
import ctypes
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import time

FIELDS = ["implementation", "cache", "profile", "repeat", "status", "shader_count", "shader_hits", "shader_misses",
    "shader_worker_ms", "pipeline_count", "pipeline_hits", "pipeline_misses", "duplicate_requests_avoided",
    "root_hits", "root_misses", "root_worker_us", "pso_worker_us", "pipeline_worker_ms", "warmup_ms",
    "preparation_wall_ms", "process_wall_ms", "peak_ram_bytes", "peak_vram_bytes", "disk_read_bytes",
    "disk_write_bytes", "first_gameplay_hitches", "worst_pipeline_frame_ms", "scan_ms", "dedup_ms", "enqueue_ms",
    "shader_compilation_ms", "dxil_validation_ms", "descriptor_preparation_ms", "pipeline_cache_read_ms", "pipeline_publication_ms",
    "runtime_pso_creation_ms", "runtime_pso_restoration_ms", "published_pso_count", "shader_cache_lookups_note", "pipeline_reused_without_creation"]


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


class Memory(ctypes.Structure):
    _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong), *[(n, ctypes.c_size_t) for n in
        ["peak_working", "working", "peak_paged", "paged", "peak_nonpaged", "nonpaged", "pagefile", "peak_pagefile", "private"]]]


class IO(ctypes.Structure):
    _fields_ = [(n, ctypes.c_ulonglong) for n in ["read_ops", "write_ops", "other_ops", "read_bytes", "write_bytes", "other_bytes"]]


def counters(process):
    kernel, psapi = ctypes.windll.kernel32, ctypes.windll.psapi
    kernel.OpenProcess.argtypes = [ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
    kernel.OpenProcess.restype = ctypes.c_void_p
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    kernel.GetProcessIoCounters.argtypes = [ctypes.c_void_p, ctypes.POINTER(IO)]
    psapi.GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.POINTER(Memory), ctypes.c_ulong]
    handle = kernel.OpenProcess(0x410, False, process.pid)
    memory, io = Memory(), IO()
    memory.cb = ctypes.sizeof(memory)
    if handle:
        psapi.GetProcessMemoryInfo(handle, ctypes.byref(memory), ctypes.sizeof(memory))
        kernel.GetProcessIoCounters(handle, ctypes.byref(io))
        kernel.CloseHandle(handle)
    return memory.peak_working, io.read_bytes, io.write_bytes


def run(exe, corpus, cache, data, mode, output, debug=False):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("LARP_", "ARGENLARP_", "VKD3D_"))}
    env.update(LARP_CACHE_DIR=str(cache), LARP_DATA_DIR=str(data), LARP_PIPELINE_CACHE_DIR=str(cache / "pipelines"),
        LARP_SHADER_REPLACE=str(exe.parent / "shader-replace"), NO_COLOR="1", LARP_LOG="info,larp_gpu::pipeline::blobs=debug")
    if debug:
        env["LARP_D3D12_DEBUG"] = "1"
    command = [str(exe), "prepare-shaders", str(corpus), "--prepare-mode", mode, "--jobs", "1"]
    began = time.perf_counter()
    peak, reads, writes = 0, 0, 0
    with output.open("xb") as log:
        process = subprocess.Popen(command, cwd=exe.parent, env=env, stdout=log, stderr=subprocess.STDOUT,
            creationflags=0x4000)  # Below normal; no affinity/topology assumptions.
        while process.poll() is None:
            m, r, w = counters(process)
            peak, reads, writes = max(peak, m), max(reads, r), max(writes, w)
            time.sleep(.1)
        code = process.wait()
    row = dict(status="TESTED" if code == 0 else "BLOCKED", process_wall_ms=round((time.perf_counter() - began) * 1000, 3),
        peak_ram_bytes=peak, disk_read_bytes=reads, disk_write_bytes=writes)
    # OS I/O transfer counters include cache hits, and are sampled lower bounds,
    # not physical SSD bytes. Do not label them physical bandwidth.
    row.update(parse_log(output.read_text(encoding="utf-8", errors="replace")))
    if code:
        raise RuntimeError(f"Offline check failed ({code}): {output}")
    return row


def parse_log(text):
    # Absent instrumentation remains absent and becomes NOT VERIFIED in CSV.
    # In particular generic graphics checks never count as runtime PSO hits.
    row = {}
    for k, v in re.findall(r"\b([a-z_]+)=(\d+)\b", text):
        if k in {"wall_ms", "scan_ms", "dedup_ms", "enqueue_ms", "shader_worker_ms", "pipeline_worker_ms", "root_worker_us", "pso_worker_us"}:
            row["preparation_wall_ms" if k == "wall_ms" else k] = int(v)
    prepared = re.search(r"prepared\s+(\d+)/(\d+) shaders \((\d+) cached, (\d+) newly translated, (\d+) pipelines, (\d+) skipped\)", text)
    if prepared:
        good, total, hits, misses, pso, skipped = map(int, prepared.groups())
        row.update(shader_count=total, shader_hits=hits, shader_misses=misses, pipeline_count=pso,
            shader_cache_lookups_note="Lookup counters; compute runtime path can read an already translated entry again; not distinct-shader counts")
        if good != total or skipped or "pipeline checks failed" in text:
            row["status"] = "PARTIALLY IMPLEMENTED"
    roots = re.search(r"root_reuse\s+hits=(\d+) misses=(\d+)", text)
    if roots:
        row.update(root_hits=int(roots[1]), root_misses=int(roots[2]))
    pso = re.search(r"runtime_pso\s+created=(\d+) restored=(\d+)", text)
    if pso:
        row.update(pipeline_misses=int(pso[1]), pipeline_hits=int(pso[2]))
    reused = re.search(r"runtime_pso\s+created=\d+ restored=\d+ reused=(\d+)", text)
    if reused:
        row["pipeline_reused_without_creation"] = int(reused[1])
    timing = re.search(r"runtime_pso_timing cache_read_us=(\d+) publication_us=(\d+) create_us=(\d+) restore_us=(\d+) published=(\d+)", text)
    if timing:
        values = list(map(int, timing.groups()))
        for field, value in zip(["pipeline_cache_read_ms", "pipeline_publication_ms", "runtime_pso_creation_ms", "runtime_pso_restoration_ms"], values[:4]):
            row[field] = value / 1000
        row["published_pso_count"] = values[4]
    for label, field in [("reads", "pipeline_cache_read_ms"), ("writes", "pipeline_publication_ms"),
                         ("create_without", "runtime_pso_creation_ms"), ("create_with_blob", "runtime_pso_restoration_ms")]:
        found = re.findall(r"\b" + label + r"=(?:compute )?(\d+) in ([\d.]+) ms", text)
        if found:
            row[field] = float(found[-1][1])
    published = re.findall(r"\bwritten=(\d+)", text)
    if published:
        row["published_pso_count"] = int(published[-1])
    return row


def compare(args):
    if args.count < 1:
        raise ValueError("The real shader sample must not be empty")
    if args.repeats < 3:
        raise ValueError("Use at least three warm measurements per arm")
    args.output.mkdir(exist_ok=False)
    # Preserve complete source inputs once, read-only afterwards. These are
    # local extracted containers; never distribute them with either ZIP.
    corpus = args.output / "private-corpus"
    corpus.mkdir()
    inputs = sorted(args.corpus.glob("*.cdxil"))[:args.count]
    if not inputs:
        raise ValueError("No real extracted shader inputs")
    hashes = {}
    for src in inputs:
        shutil.copy2(src, corpus / src.name)
        hashes[src.name] = sha(src)
    (args.output / "private-input-manifest.json").write_text(json.dumps(hashes, indent=2) + "\n")
    rows = []
    # Interleave A/B runs and reverse the first arm on every repetition. Both
    # arms keep their own disposable cache; no installed cache is ever opened.
    for index, mode in enumerate(["fast", "balanced", "full"]):
        arms = [('existing', args.before), ('v3', args.after)]
        for name, _ in arms:
            arm = args.output / f"{name}-{mode}"
            arm.mkdir()
        for repeat in range(args.repeats + 1):
            for name, exe in (arms if (index + repeat) % 2 == 0 else reversed(arms)):
                arm = args.output / f"{name}-{mode}"
                row = run(exe, corpus, arm / "cache", arm / "data", mode, arm / f"run-{repeat}.txt")
                row.update(implementation=name, cache="disposable cold" if repeat == 0 else "warm", profile=mode.upper(), repeat=repeat)
                rows.append(row)
                print(json.dumps(row), flush=True)
                with (args.output / "PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv").open("w", newline="", encoding="utf-8") as f:
                    writer = csv.DictWriter(f, fieldnames=FIELDS, restval="NOT VERIFIED")
                    writer.writeheader()
                    writer.writerows(rows)
    summary = dict(status="TESTED", utc=datetime.now(timezone.utc).isoformat(), input_count=len(inputs),
        before_sha256=sha(args.before), after_sha256=sha(args.after), input_manifest_sha256=sha(args.output / "private-input-manifest.json"),
        method="Real extracted shader sample; 1 worker; no game; OS I/O lower bounds; driver disk cache not cleared; compatible compute restores are distinct from unverified gameplay benefit",
        profiles={})
    for mode in ["FAST", "BALANCED", "FULL"]:
        result = {}
        for name in ["existing", "v3"]:
            cohort = [r["preparation_wall_ms"] for r in rows if r["implementation"] == name and r["profile"] == mode and r["cache"] == "warm"]
            result[name] = dict(median_ms=statistics.median(cohort), minimum_ms=min(cohort), maximum_ms=max(cohort),
                repeats=len(cohort), stdev_ms=statistics.stdev(cohort))
        result["median_change_percent"] = 100 * (1 - result["v3"]["median_ms"] / result["existing"]["median_ms"])
        result["warm_ranges_separated"] = result["v3"]["maximum_ms"] < result["existing"]["minimum_ms"]
        summary["profiles"][mode] = result
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ["before", "after", "corpus", "output"]:
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--count", type=int, default=128)
    p.add_argument("--repeats", type=int, default=5, help="Warm runs for each implementation and profile")
    compare(p.parse_args())
