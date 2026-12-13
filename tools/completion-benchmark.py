"""Summarize an observed PresentMon capture without certifying scene equivalence.

This preserves failed captures and reports timing only. Gameplay, camera stability,
render size and quality remain independent observations in workload.json.
"""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import statistics


def percentile(values, share):
    x=(len(values)-1)*share
    lo,hi=math.floor(x),math.ceil(x)
    return values[lo]+(values[hi]-values[lo])*(x-lo)


def summarize(values):
    if not values or any(not math.isfinite(v) or v<=0 for v in values):
        raise ValueError("Nonpositive, missing or invalid frame intervals")
    ordered=sorted(values)
    low=lambda share:1000/statistics.fmean(ordered[-max(1,math.ceil(len(ordered)*share)):])
    return dict(samples=len(values),native_fps=1000/statistics.fmean(values),
        one_percent_low_fps=low(.01),point_one_percent_low_fps=low(.001),
        average_frame_ms=statistics.fmean(values),median_frame_ms=statistics.median(values),
        p99_frame_ms=percentile(ordered,.99),p999_frame_ms=percentile(ordered,.999),
        maximum_frame_ms=max(values))


def analyze(directory):
    workload=json.loads((directory/"workload.json").read_text(encoding="utf-8-sig"))
    if not workload.get("frame_generation_disabled"):raise ValueError("Native cohort requires FG disabled")
    reasons=[key for key in ["external_input_observed","focus_lost","settings_changed_during_capture","runtime_exited_during_capture"] if workload.get(key)]
    rows=list(csv.DictReader((directory/"presentmon.csv").open(encoding="utf-8-sig")))
    rows=[r for r in rows if int(r["ProcessID"])==workload["process_id"]]
    swaps={r["SwapChainAddress"] for r in rows}
    if len(swaps)!=1:raise ValueError(f"Ambiguous swapchains: {swaps}")
    if any(r.get("FrameType","") not in {"","NotSet","Application"} for r in rows):
        reasons.append("non-application frame types")
    start=workload["scene_start_qpc"]
    hz=workload["qpc_frequency"]
    begin=start+workload["warmup_seconds"]*hz
    end=begin+workload["measure_seconds"]*hz
    times=[int(r.get("TimeInQPC") or r["CPUStartQPC"]) for r in rows]
    intervals=[(b-a)*1000/hz for a,b in zip(times,times[1:]) if a>=begin and b<=end]
    if not times or times[0]>begin or times[-1]<end:reasons.append("incomplete interval coverage")
    if workload["measure_seconds"]<120:reasons.append("less than 120 seconds")
    for key in ["camera_stability_observed","gameplay_observed","visual_correctness_observed"]:
        if not workload.get(key):reasons.append(key+" not established")
    result=dict(status="MEASURED" if not reasons else "BLOCKED",timing_observation=summarize(intervals),
        limitations=reasons,scene_equivalence="NOT ESTABLISHED",runtime_sha256=workload["runtime_sha256"],
        presentmon_sha256=hashlib.sha256((directory/"presentmon.csv").read_bytes()).hexdigest(),
        native_metric_basis="Application DXGI Present intervals; FG explicitly off; independent source correlation required")
    for key in ["GPUTime","GPUBusy","CPUFrameTime"]:
        samples=[float(r[key]) for r,t in zip(rows,times) if begin<=t<=end and r.get(key) not in {None,"","NA"}]
        if samples:result[key+"_mean_ms"]=statistics.fmean(samples)
    return result


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("directory",type=Path);p.add_argument("--output",type=Path,required=True)
    a=p.parse_args();result=analyze(a.directory)
    with a.output.open("x",encoding="utf-8") as f:json.dump(result,f,indent=2);f.write("\n")
    print(json.dumps(result,indent=2))
