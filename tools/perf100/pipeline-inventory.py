"""Read retained pipeline-state metadata without opening or changing driver blobs."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct


STAGES = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"]


def inventory(source: Path) -> dict:
    raw = source.read_bytes()
    if raw[:8] != b"VICPSOS1":
        raise ValueError("Unknown retained pipeline history format")
    at = 8
    stages, combinations, kinds, topologies, formats, samples = [Counter() for _ in range(6)]
    records, variants, layouts = 0, [], 0
    while at < len(raw):
        if at + 4 > len(raw):
            raise ValueError(f"Truncated record length at {at}")
        length, = struct.unpack_from("<I", raw, at)
        at += 4
        body = raw[at:at + length]
        if len(body) != length:
            raise ValueError(f"Truncated pipeline record at {at}")
        at += length
        if not body:
            raise ValueError("Empty pipeline record")
        count, cursor = body[0], 1
        names, shaders = [], []
        for _ in range(count):
            stage = STAGES[body[cursor]]
            hash_value, = struct.unpack_from("<Q", body, cursor + 1)
            cursor += 9
            names.append(stage)
            shaders.append(dict(stage=stage, hash=f"{hash_value:016x}"))
            stages[stage] += 1
        combinations["+".join(sorted(names))] += 1
        is_stream = body[cursor]
        cursor += 1
        state = {}
        if is_stream:
            while cursor < len(body):
                kind, size = struct.unpack_from("<II", body, cursor)
                cursor += 8
                data = body[cursor:cursor + size]
                cursor += size
                if len(data) != size:
                    raise ValueError("Truncated state subobject")
                kinds[kind] += 1
                if kind == 14:
                    topology, = struct.unpack_from("<I", data)
                    topologies[topology] += 1
                    state["topology"] = topology
                elif kind == 15:
                    values = struct.unpack_from("<9I", data)
                    target_formats = list(values[:values[8]])
                    for value in target_formats:
                        formats[value] += 1
                    state["render_targets"] = target_formats
                elif kind == 16:
                    state["depth_format"], = struct.unpack_from("<I", data)
                elif kind == 17:
                    sample_count, quality = struct.unpack_from("<II", data)
                    samples[f"{sample_count}:{quality}"] += 1
                    state["samples"] = [sample_count, quality]
                elif kind == 9:
                    state["sample_mask"], = struct.unpack_from("<I", data)
                elif kind == 12:
                    layouts += 1
                elif kind in [8, 10, 11, 21]:
                    # Raw state is not code or a proprietary compiled blob.
                    # Hash plus source location makes later PSO tests traceable.
                    state[str(kind) + "_sha256"] = hashlib.sha256(data).hexdigest()
        records += 1
        variants.append(dict(shaders=shaders, state=state, record_bytes=length, stream=bool(is_stream)))
    return dict(status="TESTED", source=str(source), source_sha256=hashlib.sha256(raw).hexdigest(),
        records=records, stages=dict(stages), stage_combinations=dict(combinations),
        state_subobjects=dict(kinds), topology_types=dict(topologies), render_target_formats=dict(formats),
        sample_configurations=dict(samples), input_layouts=layouts, variants=variants,
        source_platform="observed Xbox pipeline history", ps5_metadata="unknown", comparison_captures="unavailable",
        scope="Inventory of observed creations; neither complete game coverage nor proof that every creation was drawn")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--history", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    result = inventory(args.history)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps({key: value for key, value in result.items() if key != "variants"}))
