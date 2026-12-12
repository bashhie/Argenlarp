"""Hash every preserved cache-seed file against a writable clone."""
import argparse
import importlib.util
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent))
spec = importlib.util.spec_from_file_location("stage_inputs", Path(__file__).with_name("stage-inputs.py"))
stage_inputs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stage_inputs)
verify_seed = stage_inputs.verify_seed


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", required=True, type=Path)
    parser.add_argument("--arm", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    result = verify_seed(args.seed.resolve(), args.arm.resolve())
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps({"status": "TESTED", "files": len(result["files"]),
        "bytes": sum(entry["bytes"] for entry in result["files"]), "source": result["seed"], "arm": result["arm"]}))
