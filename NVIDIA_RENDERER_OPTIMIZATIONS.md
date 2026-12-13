# NVIDIA renderer continuation

Status: **PARTIALLY IMPLEMENTED**. Native FPS, lows, GPU time and sustained VRAM
improvements are **NOT TESTED** until exact-build paired gameplay captures exist.

The additional patch is intentionally separate from the immutable 34-input
VODKA/F10 foundation. `argenlarp-integration/whiskey/provenance.json` names every
changed runtime input, before/after hashes and renderer-patch digest. The runtime
embeds both foundation and renderer identities. The historical root runtime is
not the executable build input.

Implemented candidates include publication-failure recovery, volume-aware cache
disk reserve, atomic cache storage, exact fog bounds, narrowly proven unsigned
scale guards, a helper-upload queue signal boundary, free scratch trimming,
quality-preserving texture pressure policy and actual F10 status rows. Each is
an implementation candidate, not an accepted native-FPS improvement.

Direct table promotions, per-hash pressure/occupancy profiles, wider wave fast
skips, shader replacements, barrier batching, alias repacking and frame-surface
residency priority are **DEFERRED**. They need measured hotspots, the complete
host/shader contract, hardware A/B and quality evidence. No global aggressive
optimization, hybrid-CPU affinity or EcoQoS default is copied for the 5700G.

Whiskey's RTX 4080 native-4K prologue median 34.3 FPS remains publisher evidence.
It does not isolate any technique and does not establish an RTX 5070 Ti city
result. ArgenLARP's A/B/C/D workload must keep game build, scene, camera,
weather/time, quality, native/internal resolution, FG, cap and cache cohort fixed.
