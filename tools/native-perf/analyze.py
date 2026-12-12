"""Correlate source PresentX records with independent PresentMon QPC events.

No screenshots, generated FPS, or five-second log percentiles are accepted as
frame samples. Timing observations never certify gameplay or visual correctness.
"""
from __future__ import annotations

import argparse
import bisect
import csv
import hashlib
import json
import math
from pathlib import Path
import statistics


def digest(file: Path) -> str:
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def percentile(sorted_samples: list[float], fraction: float) -> float:
    position = (len(sorted_samples) - 1) * fraction
    lower, upper = math.floor(position), math.ceil(position)
    return sorted_samples[lower] + (sorted_samples[upper] - sorted_samples[lower]) * (position - lower)


def summarize(milliseconds: list[float]) -> dict:
    if not milliseconds or any(not math.isfinite(v) or v <= 0 for v in milliseconds):
        raise ValueError("Frame intervals must be finite and positive")
    ordered = sorted(milliseconds)
    slowest = list(reversed(ordered))
    tail = lambda share: statistics.fmean(slowest[:max(1, math.ceil(len(ordered) * share))])
    return {
        "interval_count": len(ordered), "average_fps": 1000 / statistics.fmean(ordered),
        "median_fps": 1000 / statistics.median(ordered),
        "one_percent_low_fps": 1000 / tail(.01), "point_one_percent_low_fps": 1000 / tail(.001),
        "frame_ms_p50": percentile(ordered, .5), "frame_ms_p90": percentile(ordered, .9), "frame_ms_p95": percentile(ordered, .95),
        "frame_ms_p99": percentile(ordered, .99), "frame_ms_max": ordered[-1],
        "over_16_667_ms": sum(v > 1000 / 60 for v in ordered),
        "over_50_ms": sum(v > 50 for v in ordered),
        "long_frames_per_minute": sum(v > 50 for v in ordered) * 60_000 / sum(ordered),
        "low_definition": "1000 / mean duration of the slowest ceil(N * share) intervals",
        "percentile_definition": "linear interpolation over individual frame durations",
    }


def read_csv(path: Path) -> list[dict]:
    return list(iter_csv(path))


def iter_csv(path: Path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        yield from csv.DictReader(stream)


def union_length(intervals: list[tuple[float, float]]) -> float:
    end, total = -math.inf, 0.
    for start, stop in sorted(intervals):
        if stop > max(start, end):
            total += stop - max(start, end)
        end = max(end, stop)
    return total


class QueueClock:
    """Find the nearest calibration without rescanning every sample per list.

    Subtract integer GPU ticks before converting to float. NVIDIA timestamps
    observed on this machine are around 1.8e18; converting the absolute ticks
    first needlessly loses precision. Frequency belongs to the selected queue.
    """
    def __init__(self, rows: list[dict], qpc_frequency: int):
        if qpc_frequency <= 0:
            raise ValueError("QPC frequency must be positive")
        self.frequency = qpc_frequency
        self.queues = {}
        for queue in (0, 1):
            samples = sorted((int(c["gpu_ticks"]), int(c["qpc_ticks"]), int(c["gpu_frequency"]))
                             for c in rows if int(c["queue"]) == queue and int(c["gpu_frequency"]) > 0)
            self.queues[queue] = ([c[0] for c in samples], samples)

    def reference(self, queue: int, tick: int):
        if queue not in self.queues:
            raise ValueError("Unknown GPU queue")
        ticks, samples = self.queues[queue]
        if not ticks:
            return None
        at = bisect.bisect_left(ticks, tick)
        choices = samples[max(0, at - 1):min(len(samples), at + 1)]
        return min(choices, key=lambda sample: abs(sample[0] - tick))

    def interval(self, queue: int, start: int, stop: int):
        if stop < start:
            raise ValueError("Reversed GPU timestamp interval")
        reference = self.reference(queue, start)
        if reference is None:
            return None
        card, cpu, hz = reference
        return (cpu + (start - card) * self.frequency / hz,
                cpu + (stop - card) * self.frequency / hz, hz)


def gpu_summary(capture: Path, begin: int, end: int, qpc_frequency: int) -> dict | None:
    clock = QueueClock(read_csv(capture / "clocks.csv"), qpc_frequency)
    buckets = {queue: {"intervals": [], "waits": [], "rt": 0.} for queue in (0, 1)}
    # Long-session files can contain millions of rows. Retain only intervals in
    # the measured scene window, not the full session's per-list dictionaries.
    for span in iter_csv(capture / "gpu-spans.csv"):
        queue = int(span["queue"])
        mapped = clock.interval(queue, int(span["start_gpu"]), int(span["end_gpu"]))
        if mapped is None:
            continue
        start, stop, hz = mapped
        clipped = max(start, begin), min(stop, end)
        if clipped[1] <= clipped[0]:
            continue
        bucket = buckets[queue]
        bucket["intervals"].append(clipped)
        if int(span["sent_gpu"]):
            bucket["waits"].append(max(0, int(span["start_gpu"]) - int(span["sent_gpu"])) * 1000 / hz)
        bucket["rt"] += int(span["rt_ticks"]) * 1000 / hz * (clipped[1] - clipped[0]) / (stop - start)
    queues, combined = {}, []
    for queue in (0, 1):
        if not clock.queues[queue][0]:
            continue
        intervals, waits = buckets[queue]["intervals"], buckets[queue]["waits"]
        observed_ms = union_length(intervals) * 1000 / qpc_frequency
        queues[str(queue)] = {"timestamped_lists": len(intervals), "covered_ms": observed_ms,
                              "uncovered_ms": max(0, (end - begin) * 1000 / qpc_frequency - observed_ms),
                              "send_to_start_ms_mean": statistics.fmean(waits) if waits else None,
                              "send_to_start_ms_max": max(waits) if waits else None,
                               "rt_build_mark_ms_sum_estimate_at_window_edges": buckets[queue]["rt"]}
        combined.extend(intervals)
    if not combined:
        return None
    return {"queues": queues, "combined_covered_ms": union_length(combined) * 1000 / qpc_frequency,
            "note": "Covered list intervals can overlap. Uncovered is not proven GPU idle; copy, uninstrumented lists, and waits are not separated."}


def stage_summary(capture: Path, begin: int, end: int, frequency: int) -> dict:
    if frequency <= 0 or end <= begin:
        raise ValueError("Invalid stage clock or scene window")
    result = {"cpu": None, "gpu": None}
    cpu_file = capture / "cpu-stages.csv"
    if cpu_file.exists():
        endpoints = {}
        for row in iter_csv(cpu_file):
            if not begin <= int(row["qpc"]) <= end:
                continue
            stage = row["stage"]
            if stage not in endpoints:
                endpoints[stage] = [row, row]
            previous = endpoints[stage][1]
            if any(int(row[key]) < int(previous[key]) for key in ("qpc", "work_ticks_total", "segments_total")):
                raise ValueError("CPU stage counters or timestamps moved backwards")
            endpoints[stage][1] = row
        stages = []
        for stage, (first, last) in endpoints.items():
            ticks = int(last["work_ticks_total"]) - int(first["work_ticks_total"])
            segments = int(last["segments_total"]) - int(first["segments_total"])
            duration = int(last["qpc"]) - int(first["qpc"])
            if min(ticks, segments, duration) < 0:
                raise ValueError("CPU stage counters or timestamps moved backwards")
            if duration:
                stages.append({"stage": stage, "exclusive_elapsed_ms": ticks * 1000 / frequency,
                               "segments": segments, "sampled_window_ms": duration * 1000 / frequency})
        stages.sort(key=lambda stage: stage["exclusive_elapsed_ms"], reverse=True)
        result["cpu"] = {"stages": stages, "note": "Exclusive elapsed QPC duration per thread, including descheduling and unmarked waits; not CPU running time. Parallel thread duration is not frame wall time. Uses internal sample endpoints without extrapolating scene edges."}
    gpu_file = capture / "gpu-stages.csv"
    if gpu_file.exists():
        clock = QueueClock(read_csv(capture / "clocks.csv"), frequency)
        queues = {}
        for row in iter_csv(gpu_file):
            queue, start, stop = (int(row[k]) for k in ("queue", "start_gpu", "end_gpu"))
            mapped = clock.interval(queue, start, stop)
            if mapped is None:
                continue
            left, right, hz = mapped
            covered = min(right, end) - max(left, begin)
            if covered <= 0:
                continue
            if int(row["invalid_intervals"]):
                raise ValueError("GPU stage capture contains reversed query intervals")
            ticks = {key.removesuffix("_ticks"): int(value) for key, value in row.items() if key.endswith("_ticks")}
            if any(value < 0 for value in ticks.values()) or sum(ticks.values()) != stop - start:
                raise ValueError("GPU stage durations do not partition their command list")
            bucket = queues.setdefault(str(queue), {})
            for stage, value in ticks.items():
                bucket[stage] = bucket.get(stage, 0.) + value * 1000 / hz * covered / (right - left)
        result["gpu"] = {"queue_stage_ms": queues, "note": "Bottom-of-pipe marked intervals; joint draw stages and work following marks are included. Scene-edge contributions are proportional estimates. Never sum overlapping queues as frame time."}
    return result


TRANSFER_CLASSES = ("fed_heap", "buffer_object", "taken_buffer", "geometry")


def transfer_summary(capture: Path, begin: int, end: int, frequency: int) -> dict | None:
    """Count submitted bytes, keeping overlapping input writes distinct.

    A batch crossing either window boundary is excluded whole. Splitting its
    bytes by elapsed time would invent bandwidth observations. Host preparation
    durations include driver calls/descheduling and are never called GPU time.
    """
    path = capture / "transfers.csv"
    if not path.exists():
        return None
    if frequency <= 0 or end <= begin:
        raise ValueError("Invalid transfer clock or scene window")
    routes, crossing = {}, 0
    for row in iter_csv(path):
        left, right = int(row["begin_qpc"]), int(row["end_qpc"])
        if right < left:
            raise ValueError("Transfer preparation timestamps moved backwards")
        if right <= begin or left >= end:
            continue
        if left < begin or right > end:
            crossing += 1
            continue
        route = row["route"]
        if route not in ("copy_queue", "graphics_scatter"):
            raise ValueError("Unknown upload route")
        counts = {key: int(row[key]) for direction in ("input", "output")
                  for category in TRANSFER_CLASSES for unit in ("copies", "bytes")
                  for key in (f"{direction}_{category}_{unit}",)}
        if any(value < 0 for value in counts.values()):
            raise ValueError("Negative transfer counter")
        # Span splitting can increase operation count, but no class may send
        # more bytes than its input. The planner never bridges destination gaps.
        if any(counts[f"output_{category}_bytes"] > counts[f"input_{category}_bytes"]
               for category in TRANSFER_CLASSES):
            raise ValueError("Submitted bytes exceed upload input")
        if any(counts[f"{direction}_{category}_bytes"] and not counts[f"{direction}_{category}_copies"]
               for direction in ("input", "output") for category in TRANSFER_CLASSES):
            raise ValueError("Upload bytes have no corresponding operations")
        bucket = routes.setdefault(route, {"batches": 0, "host_preparation_ms_sum": 0.,
                                          "host_preparation_ms_max": 0., "totals": {key: 0 for key in counts}})
        bucket["batches"] += 1
        elapsed = (right - left) * 1000 / frequency
        bucket["host_preparation_ms_sum"] += elapsed
        bucket["host_preparation_ms_max"] = max(bucket["host_preparation_ms_max"], elapsed)
        for key, value in counts.items():
            bucket["totals"][key] += value
    return {"routes": routes, "boundary_batches_excluded": crossing,
            "note": "CPU-observed batches submitted to the host; not GPU transfer duration, PCIe bandwidth, eviction counts or residency. Scatter operation counts describe planned ranges, not shader dispatches."}


def memory_budget_summary(rows: list[dict]) -> dict:
    """DXGI allocation usage and a dynamic budget are not physical residency."""
    result = {}
    for segment in ("local", "nonlocal"):
        samples = [(int(row[f"{segment}_used_bytes"]), int(row[f"{segment}_budget_bytes"]))
                   for row in rows if row.get(f"{segment}_used_bytes") and row.get(f"{segment}_budget_bytes")]
        if any(used < 0 or budget < 0 for used, budget in samples):
            raise ValueError("Negative DXGI memory sample")
        result[segment] = {
            "coverage": len(samples),
            "usage_peak_bytes": max((used for used, _ in samples), default=None),
            "budget_min_bytes": min((budget for _, budget in samples), default=None),
            "budget_max_bytes": max((budget for _, budget in samples), default=None),
            "samples_over_contemporaneous_budget": sum(used > budget for used, budget in samples),
            "max_over_budget_bytes": max((max(0, used - budget) for used, budget in samples), default=None),
        }
    result["note"] = "QueryVideoMemoryInfo allocation accounting. Over-budget usage is evidence of pressure; actual evictions, local residency and PCIe transfer cost require separate tracing."
    return result


def external_timing(rows: list[dict]) -> dict:
    report = {}
    for column in ("MsCPUBusy", "MsCPUWait", "MsGPULatency", "MsGPUTime", "MsGPUBusy", "MsGPUWait", "MsInPresentAPI"):
        values = []
        for row in rows:
            try:
                number = float(row.get(column, "NA"))
            except ValueError:
                continue
            if math.isfinite(number) and number >= 0:
                values.append(number)
        report[column] = {"coverage": len(values), "mean": statistics.fmean(values) if values else None,
                          "p95": percentile(sorted(values), .95) if values else None}
    return report


def correlate(frames: list[dict], presents: list[dict], process_id: int) -> dict:
    """One source-call bracket must contain exactly one DXGI application present.

    QPC domains are shared on Windows. CPUStartQPC is intentionally not used:
    it describes the start of application work, not the actual Present call.
    """
    selected = [p for p in presents if int(p["ProcessID"]) == process_id]
    chains = {p["SwapChainAddress"] for p in selected}
    if len(chains) != 1:
        raise ValueError("Select a capture with exactly one runtime swap chain")
    if any("TimeInQPC" not in p for p in selected):
        raise ValueError("PresentMon must export TimeInQPC with --qpc_time")
    selected.sort(key=lambda p: int(p["TimeInQPC"]))
    times = [int(p["TimeInQPC"]) for p in selected]
    matched: set[int] = set()
    unmatched, ambiguous = 0, 0
    for frame in frames:
        first = bisect.bisect_left(times, int(frame["begin_qpc"]))
        last = bisect.bisect_right(times, int(frame["end_qpc"]))
        if last - first != 1 or first in matched:
            unmatched += last == first
            ambiguous += last > first
            continue
        matched.add(first)
    kinds = {p.get("FrameType", "UNKNOWN") for p in selected}
    return {"engine_frames": len(frames), "external_presents": len(selected),
            "matched": len(matched), "unmatched_source_frames": unmatched,
            "ambiguous_source_frames": ambiguous, "unmatched_external_presents": len(selected) - len(matched),
            "frame_types": sorted(kinds), "swap_chain_count": len(chains),
            "all_external_frames_application": kinds == {"Application"}}


def frame_window(all_frames: list[dict], begin: int, end: int) -> list[dict]:
    """Keep complete intervals bracketing both edges, including a stalled tail.

    Dropping the final interval merely because its next frame arrives after the
    measurement deadline would hide the most expensive frame in a capture.
    Guard frames add at most one interval at each edge; they are never clipped
    into artificially short frame durations.
    """
    times = [int(frame["begin_qpc"]) for frame in all_frames]
    if any(b <= a for a, b in zip(times, times[1:])):
        raise ValueError("Source frame QPC timestamps must increase strictly")
    first = bisect.bisect_right(times, begin) - 1
    last = bisect.bisect_left(times, end)
    if first < 0 or last >= len(times):
        raise ValueError("Capture must bracket the complete scene window with source frames")
    return all_frames[first:last + 1]


def capture_conditions(workload: dict) -> list[str]:
    reasons = []
    for key, reason in (("settings_changed_during_capture", "Settings changed during capture"),
                        ("runtime_exited_during_capture", "Runtime exited during capture"),
                        ("focus_lost", "Runtime lost foreground focus")):
        if workload.get(key) is not False:
            reasons.append(reason + " or monitoring was unavailable")
    if workload.get("input_policy") == "fixed-camera" and workload.get("external_input_observed") is not False:
        reasons.append("Input occurred in a fixed-camera capture or monitoring was unavailable")
    return reasons


def external_summary(presentmon: Path, workload: dict, warmup: float, duration: float) -> dict:
    """Baseline observations for the shipped runtime without engine telemetry.

    This deliberately cannot establish independent source-frame verification or
    certify native FPS. It allows useful hardware and presentation evidence to
    be retained before changing the baseline executable.
    """
    frequency = int(workload["qpc_frequency"])
    if frequency <= 0 or warmup < 0 or duration <= 0:
        raise ValueError("Invalid workload clock or measurement duration")
    begin = int(workload["scene_start_qpc"]) + round(warmup * frequency)
    end = begin + round(duration * frequency)
    events = [p for p in read_csv(presentmon) if int(p["ProcessID"]) == int(workload["process_id"])]
    if len({p["SwapChainAddress"] for p in events}) != 1:
        raise ValueError("Baseline must have exactly one runtime swap chain")
    events.sort(key=lambda p: int(p["TimeInQPC"]))
    frames = frame_window([p | {"begin_qpc": p["TimeInQPC"]} for p in events], begin, end)
    intervals = [(int(b["TimeInQPC"]) - int(a["TimeInQPC"])) * 1000 / frequency
                 for a, b in zip(frames, frames[1:])]
    reasons = capture_conditions(workload)
    if workload.get("presentmon_exit_code") != 0:
        reasons.append("PresentMon did not report a successful capture exit")
    if workload.get("settings_sha256_before") != workload.get("settings_sha256_after"):
        reasons.append("Settings changed during measurement")
    if not workload.get("frame_generation_disabled"):
        reasons.append("FG-disabled configuration is not verified")
    if {p.get("FrameType", "UNKNOWN") for p in frames} != {"Application"}:
        reasons.append("External frame types include generated or unknown frames")
    return {"schema": "argenlarp-external-baseline@1", "status": "BLOCKED" if reasons else "PARTIALLY IMPLEMENTED",
            "reasons": reasons,
            "workload": workload, "qpc_window": [begin, end], "measured_seconds": sum(intervals) / 1000,
            "external_present_intervals": summarize(intervals), "external_timing_ms": external_timing(frames),
            "external_frame_types": sorted({p.get("FrameType", "UNKNOWN") for p in frames}),
            "independent_source_frame_verification": False, "meets_timing_target_in_this_run": False,
            "limitation": "Presentation-only baseline; engine source-frame identity is unavailable in the shipped executable.",
            "presentmon_sha256": digest(presentmon)}


def analyze(capture: Path, presentmon: Path, workload: dict, warmup: float, duration: float) -> dict:
    if warmup < 0 or duration <= 0:
        raise ValueError("Warm-up must be non-negative and duration positive")
    metadata = json.loads((capture / "capture.json").read_text(encoding="utf-8-sig"))
    if metadata["schema"] != "argenlarp-native-perf@1" or metadata["qpc_frequency"] <= 0:
        raise ValueError("Unknown engine capture schema or invalid QPC frequency")
    frequency = metadata["qpc_frequency"]
    all_frames = read_csv(capture / "frames.csv")
    if len(all_frames) < 2:
        raise ValueError("At least two source frames are required")
    # The scene operator supplies an explicit QPC at the reproducible route's
    # beginning, never an inferred startup threshold or a draw-count guess.
    begin = int(workload["scene_start_qpc"]) + round(warmup * frequency)
    end = begin + round(duration * frequency)
    frames = frame_window(all_frames, begin, end)
    if len(frames) < 2:
        raise ValueError("No source-frame interval inside the requested scene window")
    if any(int(b["source_id"]) != int(a["source_id"]) + 1 for a, b in zip(frames, frames[1:])):
        raise ValueError("Source frame IDs have gaps or duplicates")
    if any(int(f["end_qpc"]) < int(f["begin_qpc"]) for f in frames):
        raise ValueError("Source Present call has reversed QPC timestamps")
    intervals = [(int(b["begin_qpc"]) - int(a["begin_qpc"])) * 1000 / frequency
                 for a, b in zip(frames, frames[1:])]
    last_end = max(int(f["end_qpc"]) for f in frames)
    selected = [p for p in read_csv(presentmon) if int(frames[0]["begin_qpc"]) <= int(p["TimeInQPC"]) <= last_end]
    identity = correlate(frames, selected, int(workload["process_id"]))
    reasons = capture_conditions(workload)
    if metadata.get("process_id") != workload["process_id"]:
        reasons.append("Engine capture process identity does not match the workload")
    if workload.get("qpc_frequency") != frequency:
        reasons.append("Engine and workload QPC frequencies do not match")
    if metadata["dropped_records"] or (capture / "INCOMPLETE").exists() or not metadata["normal_shutdown"]:
        reasons.append("Engine capture did not close completely")
    if metadata["gpu_timestamps"]:
        reasons.append("GPU timestamp profiling overhead is enabled; not a final production-equivalent FPS run")
    if any(int(f["generated_each"]) or int(f["xess_presenting"]) for f in frames):
        reasons.append("Engine reports frame generation or an active XeSS FG swap chain")
    if not identity["all_external_frames_application"]:
        reasons.append("External frame types include generated or unknown frames")
    if identity["matched"] != len(frames) or identity["unmatched_external_presents"]:
        reasons.append("External presents do not match source frame brackets one-to-one")
    if any(not int(f["rendered"]) for f in frames):
        reasons.append("Some source presents did not reach the host renderer")
    token_column = "title_token" if metadata.get("present_token_source") == "title_plane" else "origin_token"
    if any(int(f.get(token_column, 0)) == 0 for f in frames):
        reasons.append("Presented frame token was not observed")
    if any(int(b.get(token_column, 0)) <= int(a.get(token_column, 0)) for a, b in zip(frames, frames[1:])):
        reasons.append("Repeated or reversed origin tokens cannot establish distinct rendered frames")
    if not workload.get("gameplay_observed") or not workload.get("visual_correctness_observed"):
        reasons.append("Actual gameplay and visual correctness have not both been observed")
    for key in ("runtime_sha256", "settings_sha256_before", "settings_sha256_after", "save_sha256", "route_id", "scenario"):
        if not workload.get(key):
            reasons.append(f"Missing workload identity: {key}")
    if workload.get("settings_sha256_before") != workload.get("settings_sha256_after"):
        reasons.append("Experimental settings changed during measurement")
    if workload.get("runtime_sha256") != workload.get("runtime_sha256_after"):
        reasons.append("Runtime identity changed or its final hash was not recorded")
    if not workload.get("frame_generation_disabled"):
        reasons.append("FG-disabled configuration is not verified")
    if workload.get("presentmon_exit_code") != 0:
        reasons.append("PresentMon did not report a successful capture exit")
    if not workload.get("runtime_environment_sha256"):
        reasons.append("Runtime launch environment identity was not recorded")
    elapsed = sum(intervals) / 1000
    if elapsed < duration - max(.25, duration * .005):
        reasons.append("Scene window coverage is shorter than requested")
    cpu = [(int(b["prepare_us_total"]) - int(a["prepare_us_total"])) / 1000
           for a, b in zip(frames, frames[1:])]
    if any(v < 0 for v in cpu):
        reasons.append("CPU preparation counters moved backwards")
    metrics = summarize(intervals)
    external_times = sorted(int(p["TimeInQPC"]) for p in selected if int(p["ProcessID"]) == int(workload["process_id"]))
    external = summarize([(b - a) * 1000 / frequency for a, b in zip(external_times, external_times[1:])]) if len(external_times) >= 2 else None
    resolutions = {tuple(int(f.get(k, 0)) for k in ("output_width", "output_height", "render_width", "render_height")) for f in frames}
    if any(0 in resolution for resolution in resolutions):
        reasons.append("Internal render or output dimensions were not observed")
    if metadata.get("render_size_source") not in ("upscaler_dispatch_per_present", "upscaler_dispatch_by_submitted_list"):
        reasons.append("Render dimensions were not observed from actual per-frame upscaler dispatches")
    if any(int(f.get("render_ambiguous", 0)) for f in frames):
        reasons.append("Multiple different upscaler render dimensions were observed in a source frame")
    memory = [m for m in read_csv(capture / "memory.csv") if begin <= int(m["qpc"]) < end]
    peaks = {}
    for column in ("working_set_bytes", "private_bytes", "local_used_bytes", "nonlocal_used_bytes"):
        values = [int(m[column]) for m in memory if m.get(column)]
        peaks[column] = {"coverage": len(values), "peak": max(values) if values else None}
    counters = {}
    for column in ("draws_total", "dispatches_total", "graphics_lists_total", "compute_lists_total",
                   "graphics_executes_total", "compute_executes_total", "descriptor_requests_total",
                   "descriptor_slots_total", "descriptor_refusals_total", "pso_made_total", "pso_loaded_total",
                   "submit_wall_us_total", "submit_lock_us_total"):
        if all(column in f for f in frames):
            deltas = [int(b[column]) - int(a[column]) for a, b in zip(frames, frames[1:])]
            counters[column] = {"sum": sum(deltas), "per_source_frame_mean": statistics.fmean(deltas)}
            if any(v < 0 for v in deltas):
                reasons.append(f"Cumulative counter moved backwards: {column}")
    return {"schema": "argenlarp-native-report@1", "status": "BLOCKED" if reasons else "TESTED",
            "reasons": reasons, "workload": workload, "qpc_window": [begin, end],
             "measured_seconds": elapsed, "warmup_seconds": warmup,
             "boundary_policy": "complete frame intervals bracketing both window edges, without clipping long frames",
             "source_frames": metrics, "independent_correlation": identity,
             "presented_token_column": token_column,
            "external_present_intervals": external,
            "external_timing_ms": external_timing([p for p in selected if int(p["ProcessID"]) == int(workload["process_id"])]),
            "observed_dimensions_output_then_render": sorted(resolutions), "memory_peaks": peaks,
            "memory_budget": memory_budget_summary(memory),
            "counter_deltas": counters,
             "gpu_timestamp_intervals": gpu_summary(capture, begin, end, frequency),
              "stage_attribution": stage_summary(capture, begin, end, frequency),
              "upload_preparation": transfer_summary(capture, begin, end, frequency),
            "cpu_preparation_work_ms_mean": statistics.fmean(cpu),
            "cpu_preparation_note": "cumulative work; excludes lock waits before the existing prepare interval; not frame wall time",
            "meets_timing_target_in_this_run": not reasons and metrics["one_percent_low_fps"] >= 60
                and metrics["over_16_667_ms"] == 0,
            "final_acceptance": "Requires all five separate five-minute stress runs plus functional and memory validation",
            "evidence_sha256": {"engine_frames": digest(capture / "frames.csv"), "presentmon": digest(presentmon)}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path)
    parser.add_argument("--external-baseline", action="store_true")
    parser.add_argument("--presentmon", type=Path, required=True)
    parser.add_argument("--workload", type=Path, required=True)
    parser.add_argument("--warmup", type=float, default=15)
    parser.add_argument("--duration", type=float, default=120)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    workload = json.loads(args.workload.read_text(encoding="utf-8-sig"))
    if args.external_baseline:
        if args.capture:
            parser.error("Choose an engine capture or a presentation-only baseline")
        report = external_summary(args.presentmon, workload, args.warmup, args.duration)
    else:
        if not args.capture:
            parser.error("--capture is required for independent source-frame correlation")
        report = analyze(args.capture, args.presentmon, workload, args.warmup, args.duration)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write("\n")
    print(json.dumps({"status": report["status"], "reasons": report.get("reasons", []),
                      "metrics": report.get("source_frames", report["external_present_intervals"])}, indent=2))


if __name__ == "__main__":
    main()
