# GPU resource bindings

Status: **DEFERRED** for Whiskey's promoted ABI; VODKA's existing bindings are
**IMPLEMENTED** in the preserved foundation.

VODKA 0.7 already uses SM 6.6 directly indexed resource/sampler heaps, root
CBVs/SRVs, user root constants, and descriptor tables. `emit/mod.rs`,
`pipeline/host.rs`, `draw.rs`, and `descriptor/host.rs` define both sides.
Reimplementing these existing mechanisms would not be a new contribution.

Whiskey `emit/abi.rs` ranks static table bindings by weighted dynamic use,
loop nesting and root DWORD cost. Root descriptors cost two DWORDs, a descriptor
table costs one; bundled consecutive SRV/UAV ranges reduce table cost. Lowering,
host plans, descriptor filling, draw binding and shader replacement interfaces
change together. The stage caps do not replace the combined 64-DWORD pipeline
limit. Whiskey supplies an unpromoted retry, including a separate masked-pixel
variant. Its VSH5 payload serializes promoted bindings absent from VSH1.

The four updated compute replacements explicitly use root CBVs at b128+,
SRVs at t128+, space2 tables and packed shift metadata. Copying their DXIL alone
into the existing runtime would violate that contract. They remain quarantined.
Required `.views`, `.interface`, `.cbvs`, `.srvs`, `.tsrvs`, `.tuavs` identities
are retained in the shader inventory; none is silently discarded.

No measured per-frame binding CPU hotspot or target-GPU timing exists yet.
The candidate retains the conventional VODKA path and its translation fallback.
No new capability toggle claims to enable promoted bindings. API acceptance,
heap lifetime, typed/null descriptor matching, visibility, state, UAV ordering,
GPU-based validation, AMD wave64 behavior and image A/B remain acceptance gates.
