"""Create public build evidence bound to binaries; private inputs stay outside."""
import argparse
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def module(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tools" / (name + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def summarize_tests(log):
    raw = log.read_bytes()
    text = raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace")
    rows = re.findall(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
    return dict(log=log.name, sha256=sha(log), passed=sum(int(r[1]) for r in rows),
        failed=sum(int(r[2]) for r in rows), ignored=sum(int(r[3]) for r in rows), test_result_groups=len(rows))


def records(a):
    evidence = a.evidence or a.output
    manifest = json.loads((a.runtime / "runtime-manifest.json").read_text())
    launcher = a.launcher
    public = a.output / "public-reports"
    public.mkdir(exist_ok=False)
    build = dict(status="TESTED", launcher="argenlarp-launcher.exe", launcher_sha256=sha(launcher),
        launcher_source_commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        runtime_source_commit=manifest["source_commit"], runtime_source_tree=manifest["source_tree"],
        runtime_sha256=manifest["runtime_sha256"], runtime_manifest_sha256=sha(a.runtime / "runtime-manifest.json"),
        product_version="3.0.0-rc.1", architecture="x86_64-pc-windows-msvc", bundled_installer=False)
    record = a.output / "launcher-build.json"
    # Only the clean-source build helper can attribute a launcher to a commit.
    # Never synthesize a successful build record from files found on disk.
    existing = json.loads(record.read_text(encoding="utf-8-sig"))
    for key in ["launcher_sha256", "runtime_sha256", "runtime_manifest_sha256", "runtime_source_tree", "runtime_source_commit"]:
        if existing[key] != build[key]:
            raise ValueError("Existing matched build differs: " + key)
    build = existing
    final_runtime_tests = a.output / "runtime-tests-final.log"
    if not final_runtime_tests.is_file():
        final_runtime_tests = evidence / "runtime-tests-final-02.log"
    tests = dict(runtime=summarize_tests(final_runtime_tests), launcher=summarize_tests(evidence / "launcher-tests.log"))
    if any(r["failed"] or r["passed"] == 0 for r in tests.values()):
        raise ValueError("Automated suite failed or missing")
    (public / "automated-tests.json").write_text(json.dumps(tests, indent=2) + "\n")
    checks = ["F9 gameplay", "F10 native pointer input", "resolution restart", "DLSS Quality/Balanced/Performance", "FG scheduling and displayed/native FPS", "native gameplay A/B", "SSIM/PSNR and temporal images", "Windows AMD/Linux soak"]
    validation = dict(status="PARTIALLY IMPLEMENTED", runtime_sha256=manifest["runtime_sha256"],
        launcher_sha256=build["launcher_sha256"], renderer_patch_sha256=manifest["renderer_patch_sha256"],
        utc=datetime.now(timezone.utc).isoformat(), automated="TESTED", gameplay="NOT VERIFIED",
        unverified=checks, native_fps_improvement=None, visual_quality_comparison=None,
        live_preservation="No stop/input/overwrite issued. Historical baseline log reports window closed and exit 0; completion CIM inspection found no game or launcher process.")
    (a.output / "VALIDATION.json").write_text(json.dumps(validation, indent=2) + "\n")
    for name in ["launcher-build.json", "VALIDATION.json"]:
        data = json.loads((a.output / name).read_text(encoding="utf-8-sig"))
        data.pop("target", None)
        (public / name).write_text(json.dumps(data, indent=2) + "\n")
    for filename in ["source-verification-final.json", "runtime-build.json"]:
        p = a.output / filename
        if not p.is_file():
            p = evidence / filename
        if p.is_file():
            data = json.loads(p.read_text(encoding="utf-8-sig"))
            for key in ["worktree", "target", "runtime_path", "executable"]:
                data.pop(key, None)
            (public / filename).write_text(json.dumps(data, indent=2) + "\n")
    summary = a.benchmark / "summary.json" if a.benchmark else a.output / "benchmark/summary.json"
    if summary.is_file():
        shutil.copy2(summary, public / "pipeline-summary.json")
    for filename in ["runtime-test-summary.json", "d3d12-offline-validation.json", "incremental-cross-build.json",
                     "cache-preservation-public.json", "replacement-byte-equivalence.json", "whiskey-validation-public.json", "v2-reference-public.json", "paired-pipeline-uncertainty.json"]:
        shutil.copy2(a.output / filename, public / filename)
    contract = json.loads((a.output / "launcher-contract-final/v3-contract.json").read_text())
    # Process state includes private absolute paths; retain the assertions and
    # binary identity without distributing the launcher's local preferences.
    (public / "launcher-contract.json").write_text(json.dumps({k: v for k, v in contract.items() if k != "process"}, indent=2) + "\n")
    shutil.copy2(ROOT / "PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv", public / "PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv")
    # Retain actual test output with workspace/user paths removed; no runtime
    # logs, extracted shader inputs, preferences or launch history are copied.
    for filename in ["runtime-tests-final-02.log", "launcher-tests.log", "product-tests-final-02.log", "additional-integration-tests.log", "performance-tools-tests.log", "frontend-tests.log", "lint-final.log", "typescript-final.log", "frontend-production.log"]:
        path = evidence / filename
        if filename == "runtime-tests-final-02.log":
            path = final_runtime_tests
        if filename == "product-tests-final-02.log" and (a.output / "product-tests-final.log").is_file():
            path = a.output / "product-tests-final.log"
        raw = path.read_bytes()
        text = raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace")
        text = text.replace(str(ROOT.parent), "<build-root>").replace(str(ROOT.parent).replace("\\", "/"), "<build-root>")
        text = text.replace(str(Path.home()), "<builder>").replace(str(Path.home()).replace("\\", "/"), "<builder>")
        (public / (filename + ".txt")).write_text(text, encoding="utf-8")
    print(json.dumps(dict(launcher_build=build, validation=validation, tests=tests), indent=2))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ["runtime", "launcher", "output"]:
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--evidence", type=Path, help="Preserved automated-test output directory")
    p.add_argument("--benchmark", type=Path, help="Final offline benchmark directory")
    records(p.parse_args())
