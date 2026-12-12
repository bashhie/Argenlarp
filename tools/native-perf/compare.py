"""Compare repeated source-frame reports without promoting rejected captures.

Observed run ranges are descriptive, not confidence intervals. Three matching
runs can establish a comparison; final native-60 acceptance needs the separate
five-run stress series and functional/memory verification.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import statistics

from analyze import digest


METRICS = ("average_fps", "median_fps", "one_percent_low_fps", "point_one_percent_low_fps",
           "frame_ms_p50", "frame_ms_p90", "frame_ms_p95", "frame_ms_p99", "frame_ms_max", "over_16_667_ms",
           "long_frames_per_minute")


def measurement_identity(workload: dict) -> str:
    identity = workload.get("measurement_identity")
    if not isinstance(identity, dict):
        raise ValueError("Hardware, driver, game, cache and camera measurement identity is required")
    for key in ("machine", "game_sha256", "cache_seed_manifest_sha256", "cache_condition", "scene_camera", "simulation_state"):
        if not identity.get(key):
            raise ValueError("Missing measurement identity: " + key)
    for key in ("game_sha256", "cache_seed_manifest_sha256"):
        if not isinstance(identity[key], str) or not re.fullmatch(r"[a-f0-9]{64}", identity[key]):
            raise ValueError("Invalid measurement identity hash: " + key)
    machine = identity["machine"]
    if not isinstance(machine, dict) or any(not machine.get(key) for key in ("cpu", "gpu", "driver", "os_build", "ram_bytes")):
        raise ValueError("Incomplete measured hardware/driver/OS identity")
    return json.dumps(identity, sort_keys=True, separators=(",", ":"), allow_nan=False)


def workload_key(report: dict) -> tuple:
    workload = report["workload"]
    dimensions = report.get("observed_dimensions_output_then_render", [])
    if len(dimensions) != 1 or any(int(v) <= 0 for v in dimensions[0]):
        raise ValueError("A comparison requires one observed render/output resolution")
    return (workload["settings_sha256_before"], workload["save_sha256"], workload["route_id"],
            workload["scenario"], workload["warmup_seconds"], workload["measure_seconds"],
            workload["runtime_environment_sha256"], tuple(dimensions[0]), measurement_identity(workload))


def validate_runs(reports: list[dict], arm: str) -> tuple:
    if len(reports) < 3:
        raise ValueError(f"{arm}: at least three repeated runs are required")
    identities, keys = set(), set()
    for report in reports:
        if report.get("schema") != "argenlarp-native-report@1" or report.get("status") != "TESTED" or report.get("reasons"):
            raise ValueError(f"{arm}: rejected, incomplete or presentation-only evidence cannot enter an A/B result")
        workload = report["workload"]
        if workload.get("warmup_seconds", 0) < 15 or workload.get("measure_seconds", 0) < 120:
            raise ValueError(f"{arm}: requires a 15-second warm-up and at least 120 measured seconds")
        if report.get("measured_seconds", 0) < workload["measure_seconds"] - .25:
            raise ValueError(f"{arm}: measurement coverage is incomplete")
        if not workload.get("frame_generation_disabled"):
            raise ValueError(f"{arm}: Frame Generation is not verified off")
        if not workload.get("runtime_environment_sha256"):
            raise ValueError(f"{arm}: runtime environment identity is missing")
        if workload.get("settings_sha256_before") != workload.get("settings_sha256_after"):
            raise ValueError(f"{arm}: graphics configuration changed")
        image = workload.get("runtime_sha256")
        if not image or image != workload.get("runtime_sha256_after"):
            raise ValueError(f"{arm}: runtime identity is incomplete or changed")
        if not workload.get("gameplay_observed") or not workload.get("visual_correctness_observed"):
            raise ValueError(f"{arm}: gameplay/visual observation is missing")
        correlation = report["independent_correlation"]
        if (not correlation.get("all_external_frames_application")
                or correlation.get("matched", 0) != correlation.get("engine_frames")
                or correlation.get("unmatched_external_presents", 0)):
            raise ValueError(f"{arm}: source frames and external presents do not agree")
        identities.add(image)
        keys.add(workload_key(report))
    if len(identities) != 1 or len(keys) != 1:
        raise ValueError(f"{arm}: repeated runs use different images or workloads")
    return next(iter(keys))


def compare(before: list[dict], after: list[dict]) -> dict:
    first, second = validate_runs(before, "before"), validate_runs(after, "after")
    if first != second:
        raise ValueError("Before and after must preserve settings, save, route, scenario, duration, observed resolutions, hardware, driver, game, cache and camera")
    all_runs = before + after
    hashes = [run["evidence_sha256"]["presentmon"] for run in all_runs]
    if len(hashes) != len(set(hashes)):
        raise ValueError("Reused external evidence cannot count as another repetition")
    windows = sorted(tuple(run["qpc_window"]) for run in all_runs)
    if any(end <= begin for begin, end in windows) or any(b < a for (_, a), (b, _) in zip(windows, windows[1:])):
        raise ValueError("A/B measurement windows must be valid and nonoverlapping")
    summary = {}
    for metric in METRICS:
        arms = [[run["source_frames"][metric] for run in group] for group in (before, after)]
        summary[metric] = {
            name: {"all_runs": values, "minimum": min(values), "median": statistics.median(values), "maximum": max(values)}
            for name, values in zip(("before", "after"), arms)
        }
        summary[metric]["median_change"] = statistics.median(arms[1]) - statistics.median(arms[0])
    before_frame = [1000 / run["source_frames"]["average_fps"] for run in before]
    after_frame = [1000 / run["source_frames"]["average_fps"] for run in after]
    different_image = before[0]["workload"]["runtime_sha256"] != after[0]["workload"]["runtime_sha256"]
    average_separates = max(after_frame) < min(before_frame)
    tail_separates = max(run["source_frames"]["frame_ms_p99"] for run in after) < min(run["source_frames"]["frame_ms_p99"] for run in before)
    return {
        "schema": "argenlarp-native-comparison@1", "status": "TESTED",
        "before_runtime": before[0]["workload"]["runtime_sha256"],
        "after_runtime": after[0]["workload"]["runtime_sha256"],
        "metrics": summary,
        "different_runtime_images": different_image,
        "average_frame_time_observed_ranges_separate": average_separates,
        "p99_observed_ranges_separate": tail_separates,
        "both_improve_beyond_observed_run_spread": different_image and average_separates and tail_separates,
        "statistical_limit": "Nonoverlapping observed ranges, not a confidence interval or proof of a causal gain. Retain all runs and alternate A/B order where practical.",
        "native_60_fps_final_acceptance": False,
        "acceptance_limit": "Requires five consecutive five-minute gameplay stress runs, all timing targets, unchanged options, functional/visual checks and long-session memory validation.",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, nargs="+", required=True)
    parser.add_argument("--after", type=Path, nargs="+", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    load = lambda paths: [json.loads(path.read_text(encoding="utf-8-sig")) for path in paths]
    result = compare(load(args.before), load(args.after))
    result["input_report_sha256"] = [{"path": str(path.resolve()), "sha256": digest(path)} for path in args.before + args.after]
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2, allow_nan=False)
        stream.write("\n")
    print(json.dumps({key: result[key] for key in ("status", "both_improve_beyond_observed_run_spread", "native_60_fps_final_acceptance")}))


if __name__ == "__main__":
    main()
