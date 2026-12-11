# Performance integration record

This checkout was compared with the GPL-3.0-or-later reference projects
[VODKA](https://github.com/skuza-oss/vodka) and
[DropItLikeItsHot](https://github.com/RicerBoy/DropItLikeItsHot). The reference
heads examined were VODKA `822b03306d21b5077e0be969df67875a65fb55b1` and
DropItLikeItsHot `2d97f5b4600522871d0618af9b9720270e475aa7`. ArgenLARP remains
GPL-3.0-or-later.

## Imported and adapted work

| Area | Reference | Target | Status | Validation |
| --- | --- | --- | --- | --- |
| BCPack rANS lane decode | DropItLikeItsHot `2d97f5b`, adapted from Foxhound `2262afb` | `crates/larp-formats/src/bcpack.rs`, new `bcpack/avx2.rs` | IMPLEMENTED | Scalar/AVX2 result and error equivalence test; release format tests |
| XMA sequential frame walk | VODKA `822b033`, source change `#3828` | `crates/larp-formats/src/xma.rs`, `crates/larp-hle/src/modules/audio.rs` | IMPLEMENTED | Cursor test against the seek-safe walker; full `larp-hle` tests |
| Decoded DirectStorage cache retention | ArgenLARP safety improvement | `crates/larp-hle/src/modules/dstorage/store.rs` | IMPLEMENTED | Round-trip, transient-open recovery, full `larp-hle` tests |

The BCPack implementation keeps ArgenLARP's existing thread-local record
scratch and scalar fallback. AVX2 is selected at runtime; no global target CPU
requirement is introduced. The BCPack source and AVX2 source are both part of
the decoded-store identity, so old decoded data is not silently reused for a
different decoder.

The decoded-store migration is intentionally conservative. If the legacy
`data.bin`/`index.bin` pair has a different identity, it is not truncated. A
new identity-scoped `decoder-v1-*` generation is used and the prior files stay
recoverable.

## Reference work deliberately not imported

- VODKA's broad renderer, heap, shader, and platform branch changes were not
  copied wholesale because this checkout already has different ownership,
  cache-scoping, and Windows per-adapter blob invariants.
- VODKA's removal of path-keyed cache miss coordination was rejected; it would
  permit duplicate cold translations.
- High-priority alias-pool residency and async-compute experiments remain
  unenabled until representative GPU measurements justify their risks.
- Large texture detile threading and shader replacement sets require A/B
  measurements and are not claimed as integrated here.

## Baseline measurements

Machine: Windows 10 Pro 19045, Ryzen 7 5700G, RTX 5060 Ti 8 GiB, NVIDIA
driver 621.47, Rust 1.98.1 release profile.

The existing release detile benchmark (`cargo test --release --locked -p
larp-formats --test detile_bench detile_tile_medians -- --ignored --nocapture`)
was run before the focused changes. Representative medians were:

| Case | Detile | Tile |
| --- | ---: | ---: |
| 4K BC7 64KB_S mip0 | 2043.01 us | 1980.39 us |
| 2K RGBA8 64KB_S mip0 | 2313.49 us | 2055.44 us |
| 4K BC7 all 13 mips | 2824.65 us | 2708.10 us |

No end-to-end FPS or GPU frame-time improvement is claimed yet. A clean
before/after BCPack throughput run and real-game PresentMon capture remain
required before labeling a performance delta as measured.

## License provenance

The imported BCPack lane algorithm retains GPL provenance in
`crates/larp-formats/src/bcpack/avx2.rs`. VODKA's XMA cursor is an adapted
algorithmic change rather than a copied file. Existing AMD addrlib, zlib, Opus,
and other third-party notices remain unchanged.
