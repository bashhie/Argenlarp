# Implementation evidence — VODKA 0.7.0 continuation

## Source and preservation

- Official VODKA checkout: clean release tag `v0.7.0`, commit `ad61e45734ef790fe2de3f16e425eb566e48fc2d`.
- Derived ArgenLARP runtime source remains a separate worktree. `tools/integrate-vodka07.py --refresh` regenerates the pinned patch and provenance; current patch SHA-256 is recorded in `argenlarp-integration/vodka07/provenance.json`.
- Whiskey source release archives were verified against their published GitHub SHA-256 digests before extraction: v0.1.0 archive SHA-256 `b6fec15c313c453eece73f2adfadd0b46b4855fbc8f6db2281a3ec3177c4a261`; v0.1.1 archive SHA-256 `80a87ff5ef1868e1f154db9069e0e837df700b088ac5d5aa3314fd1fdd717dcf`.
- The pre-run preservation inventory records 272,814 cache files / 16,545,481,379 bytes (94,911 shader, 177,892 pipeline, 6 DirectStorage and 5 image entries). This work did not launch a runtime against that cache. No final full cache rehash has yet been recorded.
- The historical recovery ledger records 330/343 files recovered, 13 unresolved, and original runtime Git metadata unreconstructed. This blocker remains open.

## Hardware observed on this machine (not an in-game run)

- GPU: NVIDIA GeForce RTX 5060 Ti, NVIDIA driver `621.47` (`32.0.16.2147` through CIM), 8,151 MiB reported by `nvidia-smi`, PCI device `10DE:2D04`, compute capability 12.0.
- CPU: AMD Ryzen 7 5700G, 8 cores / 16 logical processors.
- RAM: two 16 GiB Kingston DDR4 DIMMs, 3200 MT/s (32 GiB total).
- OS: Windows 10 Pro 22H2, build 19045, x64.
- Desktop display mode observed: 1920×1080. API target: D3D12. No gameplay settings or game process were observed in this session.
- This does not recover any missing AMD-reference machine details.

## Tests/builds run in this session

- Launcher frontend: 16 Node tests passed; TypeScript check passed; Biome lint passed; Vite production frontend build passed.
- `tools/native-perf` Python suite: 36 passed, 1 skipped because an installed runtime was not supplied.
- `tools/runtime-extreme` candidate tests: 1 passed.
- VODKA-derived `larp-hle` exact FOV preview/cancel/save regression: passed after adapting cancellation to the ArgenLARP compositor (which does not instantiate the old native-menu slider). The broader `larp-hle --lib` run before this targeted fix had one FOV test failure; a focused test now passes, but the full suite has not yet been rerun after the fix.
- VODKA-derived `larp-gpu --lib`: 565 passed, 19 ignored, 1 filtered. The unfiltered run had 565 passed, 19 ignored and one failure in the system D3D12 root-signature serializer on flags `0xd1e`; a repository helper documents that system serializer limitation and can validate with Agility SDK 1.620.2 if available.
- A prior unscoped `cargo test --workspace` invocation failed because `ARGENLARP_PATCH_SHA256` was not set; this is a required integration build identity, not a source compile error. No release runtime build was completed.
- Launcher native Rust tests were started with Cargo but did not finish within the foreground time limit; they are still running or will report separately. Do not count them until their final result is available.

## Not executed

No actual game/gameplay launch, no screenshot scene replay, no AMD hardware test, no PresentMon run, no PIX/Nsight/ETW GPU capture, no before/after benchmark, no visual A/B, no release ZIP verification and no GitHub PR creation. No NVIDIA performance gain, FPS, low, latency or image-equivalence result is claimed.
