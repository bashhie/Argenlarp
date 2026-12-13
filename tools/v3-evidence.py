"""Record passive observations and summarize existing telemetry; never attach or inject."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def passive(output):
    output.mkdir(exist_ok=False)
    base = ROOT.parent
    session = base / "completion-20261213/gameplay/launcher-home"
    def ps(command):
        return subprocess.check_output(["powershell", "-NoProfile", "-Command", command], text=True)
    process = json.loads(ps("Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -in 30220,29960 } | Select-Object ProcessId,ParentProcessId,Name,ExecutablePath,CommandLine | ConvertTo-Json"))
    sample = ps("Get-Process -Id 30220 -ErrorAction SilentlyContinue | Select-Object CPU,WorkingSet64,PrivateMemorySize64,MainWindowTitle | ConvertTo-Json; exit 0")
    before = json.loads(sample) if sample.strip() else {"status": "Exited before snapshot; no task termination command issued"}
    hardware = ps("Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors | ConvertTo-Json")
    (output / "cpu.json").write_text(hardware, encoding="utf-8")
    gpu = subprocess.check_output(["nvidia-smi", "--query-gpu=name,driver_version,memory.total,memory.used,utilization.gpu,utilization.memory,clocks.current.graphics,clocks.current.memory,power.draw,temperature.gpu", "--format=csv"], text=True)
    (output / "gpu.csv").write_text(gpu, encoding="utf-8")
    # Read a finite prefix of a growing file. A snapshot may end at a partial
    # line, discarded below. Never seek or write in the live log/cache.
    log = session / "logs/launcher.log"
    with log.open("rb") as f:
        raw = f.read(log.stat().st_size)
    (output / "runtime-log-snapshot.jsonl").write_bytes(raw)
    lines = []
    for line in raw.decode("utf-8", errors="replace").splitlines():
        try:
            lines.append(json.loads(line).get("text", ""))
        except json.JSONDecodeError:
            pass
    patterns = ["host pipeline workers:", "pipelines:", "pipeline warm manifest:", "shader cache:", "card memory summary", "DLSS", "ARGENLARP_OUTPUT_PRESENTED"]
    selected = [line for line in lines if any(p in line for p in patterns)]
    (output / "runtime-summary.txt").write_text("\n".join(selected) + "\n", encoding="utf-8")
    frames = session / "profiles/runtime-1797194206519495200/source-frames.csv"
    with frames.open("rb") as f:
        raw_frames = f.read(frames.stat().st_size)
    complete = raw_frames[:raw_frames.rfind(b"\n") + 1]
    (output / "source-frames.csv").write_bytes(complete)
    spec = importlib.util.spec_from_file_location("metrics", ROOT / "tools/completion-benchmark.py")
    metrics = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(metrics)
    rows = list(csv.DictReader(complete.decode("utf-8-sig").splitlines()))
    end = float(rows[-1]["elapsed_ns"])
    values = [float(r["native_frame_ms"]) for r in rows if float(r["elapsed_ns"]) >= end - 120e9]
    stats = metrics.summarize(values)
    stats["median_fps"] = 1000 / stats["median_frame_ms"]
    stats["intervals_observed"] = len(values)
    data = base / "completion-20261213/game-data/7952987A"
    settings = {n: (data / n).read_text(encoding="utf-8-sig") for n in ["settings.ini", "argenlarp-graphics-center.ini", "argenlarp-output-state.json"]}
    runtime = base / "completion-20261213/runtime/argenlarp.exe"
    launcher = base / "target-launcher/release/argenlarp-launcher.exe"
    record = dict(status="TESTED", scope="Passive baseline observation; uncontrolled gameplay; no candidate comparison",
        utc=datetime.now(timezone.utc).isoformat(), processes=process, process_sample=before,
        working_directory=json.loads((base / "completion-20261213/gameplay/preview.json").read_text())["workingDirectory"],
        runtime_sha256=digest(runtime), launcher_sha256=digest(launcher), settings=settings,
        frame_observation=stats, settings_stable_during_window="NOT VERIFIED", native_rendering=False,
        frame_generation_setting="off", upscaler_setting="DLSS Quality", image_quality="NOT VERIFIED",
        gpu_execution_time="NOT VERIFIED: existing log GPU wait is not timestamp execution duration",
        active_cache_modified_by_this_task=False)
    (output / "passive.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(record, indent=2))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("output", type=Path)
    passive(p.parse_args().output)
