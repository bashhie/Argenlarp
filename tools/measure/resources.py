"""Summarize the optional resource CSV without turning pending work into failures."""
import argparse
import csv
import json


def summarize(rows):
    rows = list(rows)
    if not rows:
        raise ValueError("the profile contains no samples")
    first, last = rows[0], rows[-1]
    number = lambda row, field: float(row[field]) if row.get(field, "") != "" else None
    seconds = (number(last, "elapsed_ms") - number(first, "elapsed_ms")) / 1000
    result = {"samples": len(rows), "observed_seconds": seconds,
              "final_pending": number(last, "pso_pending"),
              "final_completed_unique": number(last, "pso_completed_unique"),
              "final_failed_unique": number(last, "pso_failed_unique"),
              "final_deduplicated": number(last, "pso_deduplicated"),
              "precache_observed_drained": any(number(row, "pso_unique") > 0 and number(row, "pso_pending") == 0 for row in rows)}
    fields = ("private_committed_bytes", "working_set_bytes", "gpu_dedicated_used_bytes", "gpu_shared_used_bytes",
              "pso_blob_queue_bytes", "shader_container_bytes", "shader_dxil_bytes", "upload_staging_pc_bytes",
              "bind_scratch_pc_bytes", "dstorage_staging_reserved_bytes")
    result["memory_bytes"] = {}
    for field in fields:
        values = [number(row, field) for row in rows if number(row, field) is not None]
        result["memory_bytes"][field] = ({"initial": values[0], "peak": max(values), "final": values[-1]} if values else None)
    for name, count, total, maximum in [
        ("pipeline_creation", "pso_latency_count", "pso_latency_total_ns", "pso_latency_max_ns"),
        ("queue_wait", "pso_queue_wait_count", "pso_queue_wait_total_ns", "pso_queue_wait_max_ns"),
        ("driver_creation", "pso_driver_calls", "pso_driver_total_ns", "pso_driver_max_ns"),
    ]:
        n, elapsed, longest = (number(last, key) for key in (count, total, maximum))
        result[name] = {"count": n, "total_ms": elapsed / 1e6 if elapsed is not None else None,
                        "average_ms": elapsed / n / 1e6 if n and elapsed is not None else None,
                        "maximum_ms": longest / 1e6 if longest is not None else None}
    occupied, available = 0.0, 0.0
    for previous, current in zip(rows, rows[1:]):
        elapsed = (number(current, "elapsed_ms")-number(previous, "elapsed_ms"))/1000
        busy, workers = number(previous, "pipeline_workers_busy"), number(previous, "pipeline_workers")
        if busy is not None and workers is not None:
            occupied += busy*elapsed
            available += workers*elapsed
    result["sampled_worker_occupancy"] = occupied/available if available else None
    result["limitations"] = ["sampled occupancy is not CPU utilization", "private commit does not identify allocation ownership",
                            "pending pipelines are not failures", "drained once does not prove a playable scene",
                            "empty values are unmeasured, not zero"]
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv")
    args = parser.parse_args()
    with open(args.csv, newline="", encoding="utf-8") as source:
        print(json.dumps(summarize(csv.DictReader(source)), indent=2))
