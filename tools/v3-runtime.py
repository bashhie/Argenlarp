"""Apply focused V3 changes to the existing, preserved VODKA candidate only."""
import argparse
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parents[1]


def apply(runtime):
    if "pub(super) fn prepare_compute<T>" not in (runtime / "crates/larp-gpu/src/pipeline/blobs.rs").read_text(encoding="utf-8"):
        raise ValueError("Apply the sealed candidate.patch first; this helper only refreshes the integrated V3 tree")
    def edit(name, before, after):
        p = runtime / name
        text = p.read_text(encoding="utf-8")
        if after in text:
            return
        if text.count(before) != 1:
            raise ValueError(f"Nonunique V3 anchor: {name}: {before[:100]}")
        p.write_text(text.replace(before, after, 1), encoding="utf-8", newline="\n")

    for name in ["bridge.rs", "graphics.rs"]:
        shutil.copyfile(ROOT / "argenlarp-integration/f10-integration" / name,
                        runtime / "crates/larp-hle/src/settings/argenlarp" / name)
    dest = runtime / "apps/larp/src/translate/prepare/roots.rs"
    dest.parent.mkdir(exist_ok=True)
    shutil.copyfile(ROOT / "tools/v3-prepare-roots.rs", dest)
    p = "apps/larp/src/translate/prepare.rs"
    edit(p, "use super::{VertexStubs, check_pipeline, lock, open_host, worker_threads};",
         "use super::{lock, open_host, worker_threads};\n\nmod roots;")
    edit(p, "    pipeline_time: Duration,", "    pipeline_time: Duration,\n    root_time: Duration,\n    pso_time: Duration,\n    root_hits: usize,\n    root_misses: usize,")
    edit(p, "            let mut stubs = VertexStubs::default();", "            let mut checks = roots::Checks::default();")
    if "prepare_compute_container(&bytes)" not in (runtime / p).read_text(encoding="utf-8"):
        edit(p, "made = Some(check_pipeline(device, shader, &mut stubs).is_ok());", "made = Some(checks.pipeline(device, shader).is_ok());")
    edit(p, "            }\n        })?;", "            }\n            let mut s = lock(&stats);\n            s.root_time += checks.root_time;\n            s.pso_time += checks.pso_time;\n            s.root_hits += checks.hits;\n            s.root_misses += checks.misses;\n        })?;")
    edit(p, "    let (hits, misses) = d3d12x::shader_cache_stats();", "    println!(\"root_reuse   hits={} misses={} root_worker_us={} pso_worker_us={}\", s.root_hits, s.root_misses, s.root_time.as_micros(), s.pso_time.as_micros());\n    let (hits, misses) = d3d12x::shader_cache_stats();")
    edit("apps/larp/src/main.rs", 'version = "2.0.0-rc.2+vodka.0.7.0"', 'version = "3.0.0-rc.1+vodka.0.7.0"')
    edit("apps/larp/Cargo.toml", "tracing.workspace = true", 'tracing.workspace = true\nwindows = { workspace = true, features = ["Win32_Graphics_Direct3D12"] }')
    p = runtime / "crates/larp-gpu/src/pipeline.rs"
    text = p.read_text(encoding="utf-8")
    if "pub fn prepare_compute_container" not in text:
        p.write_text(text + "\n" + (ROOT / "tools/v3-compute-prepare.rs").read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
    else:
        start = text.index("/// Offline compute preparation uses the exact gameplay pipeline description,")
        p.write_text(text[:start] + (ROOT / "tools/v3-compute-prepare.rs").read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
    edit("apps/larp/src/translate/prepare.rs", "made = Some(checks.pipeline(device, shader).is_ok());",
         "made = Some(if shader.stage == HwStage::Cs {\n                        larp_gpu::pipeline::prepare_compute_container(&bytes).is_ok()\n                    } else { checks.pipeline(device, shader).is_ok() });")
    if "larp_gpu::pipeline::save_pipeline_cache();" not in (runtime / "apps/larp/src/translate/prepare.rs").read_text(encoding="utf-8"):
        edit("apps/larp/src/translate/prepare.rs", "    let s = stats.into_inner().unwrap();",
             '    larp_gpu::pipeline::save_pipeline_cache();\n    let (created, restored) = larp_gpu::pipeline::preparation_counts();\n    println!("runtime_pso  created={created} restored={restored}");\n    let s = stats.into_inner().unwrap();')


def brand():
    p = ROOT / "launcher/src/views.ts"
    text = p.read_text(encoding="utf-8")
    p.write_text(text.replace("ArgenLARP V2", "ArgenLARP V3"), encoding="utf-8", newline="\n")
    p = ROOT / "argenlarp-integration/whiskey/provenance.json"
    p.write_bytes(p.read_bytes().replace(b"\r\n", b"\n"))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("runtime", type=Path)
    brand()
    apply(p.parse_args().runtime.resolve())
