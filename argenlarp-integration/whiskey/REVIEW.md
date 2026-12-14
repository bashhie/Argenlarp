# Renderer continuation review — 2026-12-13

The user explicitly authorized implementing and testing compatible Whiskey and
Aexis improvements. The existing VODKA 0.7.0 foundation is immutable for this
continuation: patch SHA-256
`bb89fb4f89028b412ab6e6dbfc8f057f2d5681c99309663b32f6ce3cfd5897ed`, 34 authorized
inputs, 979 unchanged tracked upstream files. Its files were separately copied
to the continuation preservation directory before edits.

Additional implementation belongs in a separate derived candidate and an
additional patch. It must not rewrite the foundation's provenance. The official
VODKA checkout and the two verified Whiskey archives remain reference inputs.

Reviewed candidates:

- Shader-cache publication: keep converter version 2, VSH1 encoding, build,
  diagnostics, wave-mode and per-shader rules keys. Return a successful
  translation even when optional disk publication fails. Preserve prior entries
  until replacement succeeds. Source: Whiskey v0.1.1 `shader_cache.rs` and
  `larp-pipeline/src/cache.rs`; reimplement against the existing ABI.
- Disk reserve: account actual serialized writes, query the caller's free-space
  quota, stop optional cache writes near the floor and resume with hysteresis.
  Keep cache reads and translation active. Source: Whiskey `cache_space.rs`;
  review multi-volume handling before adoption.
- Replacement/pipeline fallback: inspect every replacement and interface as one
  unit; a replacement PSO refusal must retry the original translated shader.
  Source: Whiskey `pipeline.rs`, `pipeline/host.rs`, `shader_replace.rs`.
- Fog tile bounds: inspect the exact length/FNV rule and unsigned coordinate
  guard from Whiskey and original larpcity PR #2998; verify both host wave modes.
- Empty card heap safety: require the heap to be empty at removal under the
  existing pool lock. Source: Aexis `heaps.rs`. Do not infer emptiness from age.
- Memory pressure: expose contemporaneous DXGI local/non-local budgets, and
  preserve texture quality in the default profile. Any optional preparation
  throttling must leave first-use required work running.

Direct binding ABI promotion, queue scheduling, shader profiles, wave gates,
alias packing and residency priority require separate source review and GPU
validation. They are not approved defaults by this record. Aexis branding,
runner integration, foreign signing keys and product launchers are excluded.

No runtime FPS, quality or sustained-memory result is established by this file.
