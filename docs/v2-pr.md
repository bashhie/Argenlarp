# ArgenLARP V2 release candidate: rendering guards, save transactions and lifecycle recovery

The previous gameplay run reported blue water trails, GPU-owned-memory reads,
black restore captures and a close that recreated a window. This integration
preserves the recovered renderer/menu work, adds concrete decal/shadow/HDR guards,
prevents stale CPU mirror reads, and routes close/restore through explicit
runtime lifecycle state. Water and square-shadow visual acceptance remains open.

The advanced launcher is consolidated into the working tree with a real save ZIP
workflow: bounded manifest/CRC/SHA validation, native preview/confirmation,
cross-process save ownership, retained backup, recoverable staging/commit and
rollback tests. Immediate remains default; deferred mode is explicit/experimental.

Validation and measured tradeoffs: `docs/v2-validation.md`. Release notes:
`docs/v2-release-notes.md`. Synthetic CPU and native D3D12 copy measurements are
reported separately from gameplay. No FPS improvement or second-PC validation
is claimed. Exact source inventory identifies inherited changes separately from
this continuation.

Existing overlap: fork PR #31 supplies live launcher-setting feedback already
included in the recovered advanced launcher; PR #9 supplies render diagnostics
documentation. Neither needs a competing implementation. Upstream grouped
backlogs `#2714` and `#2704` were read before preparing this draft.

Goal: `goal:input-audio-ux` for the launcher/save/lifecycle slice. Rendering and
performance changes need separate focused review commits before upstreaming;
this product release integration is not proposed as one upstream mega-fix.
Net cost and final validation counts are recorded in the final source inventory.
No new `LARP_*` names; `LARP_DEFER_LISTS` remains an existing opt-in experiment
to promote only after equivalent gameplay validation or remove if unsuccessful.
Mirror refresh adds ownership lookup/gap handling only when ranges overlap;
shadow flags add two groupshared atomics at the existing exchanges. Internal
shader/PSO compatibility scopes are retained.

Publication is local-only pending explicit push/PR authorization. Do not mark
this candidate stable or publish a release until its open gameplay gates pass.
