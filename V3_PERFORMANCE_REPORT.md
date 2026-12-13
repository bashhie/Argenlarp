# V3 performance evidence

The primary target was observed as RTX 5060 Ti 8 GB (8,151 MiB reported by
NVML), Ryzen 7 5700G 8C/16T, 32 GB RAM, Windows 10 Pro 19045, NVIDIA 621.47,
1920×1080 desktop. Initial passive GPU sample: 77% utilization, 7,617 MiB used,
2,775 MHz graphics, 14,001 MHz memory, 91.05 W and 61.27 °C. Initial free RAM
was about 2 GiB. Builds used one job while preserving the live installation.
The final completion builds used two jobs at below-normal priority, with about
22 GiB free RAM observed and no visible game process; no worker count was raised
in the runtime policy.

Passive baseline evidence identifies PID 30220, launcher 29960, original runtime
SHA-256 `e4c4216decc7ae0a2e1d6cd01a15470860976e1b8e7cdc90f347fdf794471f3d`
and launcher SHA-256
`627dca21f156f6dc4003afde6049469df21e353459544e03c7396aa4f90e4d2d`.
Loaded modules included Agility 1.620.2, NGX DLSS and Streamline 2.14.16.
Successful presentation and NGX logs reported output 1920×1080 and rendering
1280×720. Settings were DLSS Quality, texture detail full, HDR/RR requested,
FG off. This is not a native-rendering baseline.

The last 120-second source-frame window contains 2,870 intervals: 23.910991
rendered FPS, median 26.566564 FPS, 1% low 4.694402 FPS, 0.1% low 1.396954 FPS,
median 37.6413 ms, P99 89.363012 ms, P99.9 507.205849 ms, maximum 777.0081 ms.
The window includes uncontrolled play/closing behavior. Camera equivalence,
stable settings and comparable candidate scene are NOT VERIFIED; these figures
are observations, not performance acceptance. The final runtime log records
window closed at 21:14:16 UTC and exit code 0 at 21:14:20 UTC.

Recent logs show CPU preparation hitches (one 153.9 ms interval includes
133.5 ms preparation) and VRAM pressure (7,161 MiB card accounting against
7,098 MiB budget in one sample). `on the GPU` in the inherited log is a host
wait measure and is not calibrated GPU timestamp execution. Utilization alone
does not establish the critical path. Queue utilization, PSO/shader execution,
bandwidth and present-to-display latency remain NOT VERIFIED.

IMPLEMENTED in this task: bounded root-signature reuse for offline graphics
checks and gameplay-compatible compute cache preparation. Existing direct
bindings, upload boundary, DXIL shedding, concurrency/memory admission and
Whiskey adaptations are retained; they are not new measured FPS gains. No new
GPU execution optimization was accepted without a controlled target comparison.

Native FPS increase, 1% low increase, 0.1% low increase, frame-time reduction and
VRAM reduction: **NOT VERIFIED**. Offline results are recorded independently in
`V3_PIPELINE_REPORT.md`. No matched images were available, so image preservation
is an implementation property of the new preparation-only work, not VERIFIED
IN GAME or measured SSIM/PSNR equivalence.

Completion inspection found no game or launcher process visible to CIM. A fresh
passive sample confirmed the same adapter and driver, 663 MiB VRAM in use, 2%
GPU utilization and 585 MHz graphics clock at that instant. These idle host
samples do not replace the recorded gameplay baseline. The completion issued
no game launch, OS input, process termination or installed-cache modification.

TESTED offline CPU preparation on the target: BALANCED median 125 → 113 ms
(9.60%); FULL 256 → 241 ms (5.86%) over fifteen alternating warm pairs each.
Paired-median 95% bootstrap intervals are 8–16 ms and 15–18 ms saved. This is a
128-container preparation sample with 127 supported inputs, not full startup or
frame preparation. FAST's 111 → 109 ms overlaps variation and is not accepted
as a speedup. Cold application-cache samples do not show a reliable improvement.
See the pipeline report for all values, cache counters and costs.
