# ArgenLARP V2 — release candidate validation

Version: **2.0.0-rc.1**. This is a release candidate; remaining gameplay gates
must not be reported as completed. The original user report includes blue water
edges, square shadows, GPU-owned-memory reads, an ambiguous black restore
capture and a close that recreated a window.

**Delivery continuation, 2026-12-11:** current test counts, build privacy, real
launcher/runtime stages and the observed `0x80000003` shutdown failure are recorded
in [v2-delivery-validation.md](v2-delivery-validation.md). The results below are
historical engineering evidence, not the final archive inspection record.

## Preservation and source identity

Continued `feat/argenlarp-runtime-center` from
`73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`. A checkpoint branch and binary diffs,
304 modified/untracked source files and their SHA-256 inventory are retained at
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-v2-20261210-195448`.
The earlier executable `F1AA8EEE25267C89E9FABAC9F72F2D481C37D4243E3D237239B676BDAE8878FD`
remains in the prior runtime directory. Launcher changes were copied from the
advanced launcher worktree after preserving its diff/inventory; that worktree
and its known-good executable are retained. No user cache, save or settings file
was removed. Test save operations use disposable synthetic trees or isolated data
copies. No public release, push or remote branch deletion is authorized here.

The executable/launcher version is V2; internal libraries retain `0.1.0` because
the GPU library’s version participates in translated-shader cache identity.
No cache-format/key or adapter/driver/PIX namespace was weakened. Replacement
shader changes affect only their own PSOs. The complete inherited dirty tree
includes earlier translator changes and is **Cache: FULL** relative to HEAD;
that is distinct from this continuation’s compatible-cache preservation.

## Implementations and exact limits

| Area | Status | Evidence/remaining scope |
| --- | --- | --- |
| Decal object-index underflow | IMPLEMENTED | Low 16 bits of packed visibility object+1 are checked before subtracting; resolve retains view vectors for neighboring quad derivatives. Existing GPL fix branch was inspected and adapted. |
| Water/reflection appearance | BLOCKED | The caller-provided dock screenshot confirms broken, intense blue horizontal reflection bands. Blue light sources are also visible on the structure/shoreline. The repository contains no source water material/reflection shader or intermediate water/reflection captures; the changed replacements are decal classify/resolve and tiled shadow work. No root cause or visual fix is established. |
| Square shadows | BLOCKED | Existing `191ecaed66eea3b1` replacement is confirmed loaded on driver 621.47; no additional speculative shadow change is claimed. |
| GPU-owned memory reads | IMPLEMENTED | Page/window mirror refreshes copy CPU-backed gaps only. Requests actually reaching a GPU-owned buffer retain their existing error rather than silently fabricating data. Gameplay log comparison pending. |
| Window close | IMPLEMENTED | WM_CLOSE and SC_CLOSE share save/suspend delivery for title and fallback HWND. Terminal presentation state prevents a late present from recreating a window. Runner returns normally after save callbacks; no game TerminateProcess or launcher force-kill timeout. |
| Restore history | IMPLEMENTED | WM_SIZE changes a presentation generation; each context resets once, including FG inputs. FSR/XeSS retry a reset after a failed dispatch. Rendered restoration still needs observation. |
| Save ZIP | TESTED | 64 Rust tests pass, including archive/transaction tests. Actual production native export, file picker, conflict preview, cancellation, import and backup passed. See save archive contract. |
| Deferred recording | IMPLEMENTED | Experimental opt-in launcher selection maps to existing LARP_DEFER_LISTS; release compiles deferred-lists. Immediate remains default. Same-scene gameplay comparison pending. |
| F10 | PARTIALLY IMPLEMENTED | Existing implementation/tests preserved; this release’s gameplay interactions still need inspection. |

## Current checks

- `cargo check --workspace --offline --features diagnostics,deferred-lists,xess`: exit 0.
- `cargo test --workspace --locked --features deferred-lists,xess -- --quiet`:
  exit 0, including 556 GPU and 354 HLE tests, plus isolated child assertions.
- `cargo build --release --locked -p larp --features deferred-lists,xess`:
  exit 0; subsequent history-reset rebuild recorded separately.
- `cargo test --locked --manifest-path launcher/src-tauri/Cargo.toml`:
  64 passed, 0 failed.
- `pnpm --dir launcher typecheck`, `build`, `lint`, `format:check`, `test`:
  exit 0; 14 frontend tests.
- `hdr_negative_luminance_and_nonfinite_channels_remain_valid_on_gpu`:
  explicit native D3D12 run passed; signed valid RGB survives, negative luminance
  produces finite zero luma, NaN/Inf are rejected and FP16 bounds are respected.
- `python tools/v2-shader-guards.py`: all 65,536 empty-object instance values,
  valid index boundaries and retained group synchronization checked.
- Production launcher release and x64 NSIS build: exit 0. Warnings about existing
  unused metadata imports and benign MSVC linker output remain documented.

## Water screenshot investigation

The supplied 1913x379 nighttime dock image shows saturated cobalt/electric-blue
segments in broken horizontal bands over dark water near the dock and shoreline.
Blue-lit areas are also visible on the structure and along the distant shore, so
the image alone cannot establish that those reflections are invalid. The image
does not establish temporal ghosting. The current runtime source dynamically
translates title shaders; the checked-in HLSL replacements found in this checkout
are `191ecaed66eea3b1` (tiled shadow work) and
`b96880482a17f632` / `c4183d3cbee28e8e` (decal classification/resolve). No
tracked water-material, reflection-probe, screen-space-reflection, or water
composition shader was found. HDR code configures swap-chain output color space;
no evidence ties it to these bands. The current tree has no PIX/renderdoc capture
of the supplied scene or raw reflection/composition targets. Therefore the first
incorrect rendering stage and the visual correction remain **BLOCKED**; no blue
channel scale, water tint, reflection disable, or temporal-history change was
made to mask the symptom. Static/moving-camera history tests and same-scene
before/after gameplay validation remain outstanding.

## Telemetry evidence

The retained prior gameplay CSV parsed successfully with Python's `csv` reader:
1,666 total records including the header (1,665 measurement rows), 109 columns,
1,008,826 bytes, and every row had the header's field count. This establishes
that the retained run's CSV was not empty; the original reported empty artifact
was not present to inspect. The code now creates missing output directories and
adds separate native FPS, generated/displayed multiplier-based estimates, and
bounded-histogram native-frame interval metrics. CPU/GPU frame-time values remain
blank until measured by the relevant timing source. The new schema has passed
four targeted Rust unit tests; a built-runtime CSV smoke test is still pending.

## CPU measurements

Ryzen 7 5700G, 8 cores/16 threads, 32 GiB RAM, Windows 10 19045,
RTX 5060 Ti 8 GiB, driver 621.47. `rustc --edition 2024 -O tools/gen2-cpu-bench.rs`
builds one executable containing both implementations with identical inputs.
These are synthetic CPU metadata timings measured during concurrent build work;
they do not measure GPU execution, game FPS or p99.

| Workload | Previous ms | Integrated ms |
| --- | ---: | ---: |
| Shader lookup, 1 thread, 40,000 requests | 1.396 | 2.687 |
| Shader lookup, 8 threads, 320,000 requests | 64.557 | 5.352 |
| Shader lookup, 16 threads, 640,000 requests | 122.933 | 10.747 |
| Fragmented free-space miss, 1,024 holes, 100,000 requests | 154.185 | 0.284 |
| Single-hole allocate/return, 100,000 cycles | 4.826 | 0.556 |
| Held FIFO drain, 16,384 operations | 383.451 | 0.072 |

Single-thread shader lookup regresses; parallel throughput improves. Existing
PSO scheduling measurements likewise include tradeoffs, retained in
`gen2-performance-20261210.md`. There is no comparable game GPU-time/FPS gain
available yet. User baseline remains 23–31 native FPS / about 45–57 displayed
with FG, 6.4–6.7 GiB local / 0.7 GiB shared memory; those are observations from
the earlier run, not a measured improvement from this release candidate.

## Required game matrix

Immediate/deferred, FG on/off, temporal upscaler/native path, supported scales,
water with static/moving camera, nearby/distant geometry, repeated restore,
resize, exit/relaunch, and cache-hit counters on both launches remain separate
gates. Reflections/RT switches without a confirmed runtime consumer cannot be
counted as RT-off tests. No second PC or wave64 AMD machine is connected.
`PrintWindow` returning black is not proof that D3D12 presented a black frame;
screen capture or a fenced GPU readback is required to adjudicate restoration.
