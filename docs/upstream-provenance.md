# ArgenLARP upstream provenance

> Historical runtime-fork report. Superseded for the VODKA-native product by
> [the integration contract](../argenlarp-integration/README.md) and
> [current validation](../argenlarp-integration/VALIDATION.md).
> The current engine is `runtime/argenlarp.exe`, built directly from pinned
> VODKA v0.5.4 plus the original ArgenLARP F10/identity patch in a separate
> worktree. `upstream/vodka` remains pristine. The historical pipeline below
> must not be used for this distribution or gameplay.

## Recorded clone

The required Git clone was performed directly into the workstation's existing
runtime workspace:

`C:\Users\Nico\Downloads\GrandTheftAuto\D3D12\upstream\vodka`

That path is a runtime folder rather than a Git product checkout, so the
primary ArgenLARP source remains in the Git repository under
`larp-workspaces\argenlarp-interface-20261208`. A second clean reference clone
is kept at `upstream/vodka` inside that checkout for repeatable source review.

| Field | Value |
| --- | --- |
| Repository | `https://github.com/skuza-oss/vodka.git` |
| Branch | `main` |
| Commit | `901ec6ca149c3440dbd732abfc98f64d00438ffe` |
| Tag | `v0.5.4` |
| Product branch | `feat/argenlarp-vodka-product-integration-20261210` |
| Integration date | `2026-12-10` |

## Investigation scope

The reference tree was inspected across its Rust workspace, D3D12/DXGI/GPU
modules, shader and replacement-source directories, Tauri launcher, runtime
package catalog, update scripts, release packaging, and notices. The current
ArgenLARP checkout already contained a large, dirty native implementation and
was preserved rather than overwritten.

## Integration policy

ArgenLARP adopts upstream engineering ideas only through existing ArgenLARP
interfaces. The authoritative paths are:

- `apps/larp`: ArgenLARP runtime CLI and launch lifecycle.
- `crates/larp-core`: product identity, user-data policy, events, and shared
  configuration primitives.
- `crates/larp-hle`: ArgenLARP input and Xbox API compatibility layer.
- `crates/larp-gpu`: ArgenLARP host D3D12, memory, synchronization, shader,
  pipeline, and diagnostics implementation.
- `launcher`: ArgenLARP's Tauri frontend, profile system, dependency checks,
  process boundary, and recoverable persistence.

No VODKA executable or unmodified launcher is substituted for these paths.
Compatibility names such as `larp.exe`, `settings.ini`, `controls.ini`, and
`LARP_*` remain stable so existing installations and profiles continue to
work. User-facing text uses ArgenLARP; upstream names are retained only in
legal attribution, source comments, migration code, and provenance records.

## Working-tree preservation

Before integration work, the existing dirty tree was copied to:

`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-vodka-integration-20261210`

The snapshot contains the initial binary diff, status, and hashes for the
407 modified or untracked product files. No reset, checkout, broad deletion,
or user-cache deletion was performed.
