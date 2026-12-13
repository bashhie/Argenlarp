# Native F9/F10 integration and release validation — 2026-12-11

Overall acceptance: **BLOCKED**. This report covers the retained native redesign
and its derived VODKA build. Historical runtime builds and screenshots are not
evidence for this revision. No release archives or installers are created.

## Source and preservation

The product uses VODKA v0.5.4, commit
`901ec6ca149c3440dbd732abfc98f64d00438ffe`, plus the generated
[`argenlarp-runtime.patch`](../argenlarp-integration/f10-integration/argenlarp-runtime.patch).
The parent working tree starts at `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`
with extensive existing changes; that commit alone does not identify the inputs.
[`port-provenance.json`](../argenlarp-integration/f10-integration/port-provenance.json)
hashes every integration input. The official upstream checkout remains read-only.

Previous integration sources, patch, provenance, generator, derived diff and
executable identity were preserved under
`<validation-root>/argenlarp-ui-validation-20261211-r1/before`.
Previous executable/build directories remain in place. New runtime and launcher
builds use separate output directories, with copied compiler caches.

The previous patch digest was
`e98397e7d0bc4becaa79f204a62939b999b03fc27efcc0085a0095c6adeaf58d`.
Comparing its added modules to the retained source found one real omission:
`panels.rs` lacked the latest top-panel preparation/cache functions. The other
ten module copies matched; none had duplicate patch sections. The regenerated
patch includes those functions. Exact source/module hashes, duplicate-section
checks, regeneration and application in a separate worktree verify reproduction.

## Implemented corrections

**IMPLEMENTED:** the same F10 painter, bridge, tokens, motion, hit testing, F9
sampler, GPU upload transport and existing pipeline progress owner remain.
The executable is still built directly as `argenlarp.exe`; launcher identity
checks retain the upstream commit and integration digest.

- Native owner messages reproduced a painter deadlock: the game-window thread
  waited for a synchronous message while the painter slept on a condition
  variable. Windows wait-chain evidence is retained. The same mailbox now wakes
  through posted thread messages and a message-aware native wait. Stable and
  closed windows sleep until input, owner, geometry or shutdown events.
- Mailbox revisions are rechecked after painting, preventing a lost publish/hide
  notification. Entrances retarget after elapsed time is applied to the previous
  transition, so time spent closed does not consume a new entrance.
- F9 exit transitions retain their final upload until the exit completes, then
  release it and clear the global visibility flag. Old worker generations cannot
  return spare buffers or publish a stale upload into a later session.
- F9 workers are joined at UI shutdown. The progress owner parks when idle and
  wakes for a new batch or shutdown. No new gameplay polling loop is introduced.
- Compiler admission/attempt events publish coherent submitted, pending, active,
  completed and failed counts using multi-writer atomics. Racing snapshots are
  skipped without a reader spin or a new compiler-thread mutex. Cache hit/load
  statistics remain independent counters. Unknown totals stay indeterminate;
  known totals describe only the current queued batch.
- Native input retains the existing settings owner. Focus recovery waits for
  held keys to release, pointer hits follow the animated position, control-choice
  pointer routing uses the native controls editor, and profile-hidden choices
  cannot bypass the native restriction. Apply commits only after persistence;
  Cancel discards the draft. Reduced motion can settle an active transition.

The patch generator now rejects missing integration anchors. Test-only changes
adapt the existing RR regression to staged Apply semantics and make the
ultrawide output fixture use a temporary file on Windows.

## Execution records

Evidence directory:
`<validation-root>/argenlarp-ui-validation-20261211-r1`.
Here `<validation-root>` is the external evidence directory chosen by the
builder; its machine-specific location is intentionally not published.
Logs from failed or interrupted attempts are retained alongside later executions.
They are not counted as successful runs.

| Check | Status | Scope |
| --- | --- | --- |
| Patch/source comparison and independent reproduction | TESTED | Exact added-module contents and authorized upstream changes |
| Protected Windows PSO-scoping regression | TESTED | Historical parent tree, one test executed; not a derived-runtime counterpart |
| Python integration/packaging regressions | TESTED | 11 executed checks before final regeneration |
| Native launcher tests | TESTED | 73 passed |
| Launcher frontend tests | TESTED | 14 passed; TypeScript and lint also executed |
| GPU and HLE interruption tests | TESTED | Each existing 1,000-cycle motion loop executed |
| F9 sampler lifecycle | TESTED | 1,000 Off → Simple → Full → Off cycles executed |
| Concurrent compilation telemetry | TESTED | Eight producers, 8,000 jobs, coherent accepted snapshots |
| Native window lifecycle | TESTED | Latest full run passes resize, focus, minimize/restore, active shutdown and worker recreation |
| Current product release build and pairing | BLOCKED | Final integrated build/staging/pair validation pending |
| Gameplay, fresh screenshots and comparative overhead | BLOCKED | Exact current launcher/runtime execution pending |

The isolated native window execution returned GDI counts to 9 after each worker
shutdown (baseline 9). USER counts were 13 after each generation (baseline 11),
with no growth in the second generation. The closed worker's tick count stopped.
These are native fixture measurements, not gameplay overhead or FPS results.

The complete workspace was executed with `--no-fail-fast`. Its first complete
run identified a root-signature serialization failure (`0x80070057`), a native
focus-test deadline, the RR test's old immediate-apply navigation and an inherited
`/tmp/out_patch.bin` fixture path. Later results must explicitly resolve each;
the full suite is not reported as passing on the basis of the successful tests.
The third run completed 717 passed, one failed and 23 ignored. HLE passed all
111 applicable tests; the ultrawide fixture also passed. The sole remaining
failure is the system root serializer: its actual error blob reads
`Unsupported bit-flag set (root signature flags d1e).` An independent execution
of the same mesh/shared-SRV description with Agility 1.620.2's device
configuration serializer passed, preserving every flag. This supplemental check
does not change the failed status of the original system-serializer test.

The pinned VODKA blob implementation is byte-for-byte unchanged by this patch.
It does not contain the parent tree's named protected PSO test or its native
Windows identity-scoping implementation. The parent's passing regression must
not be presented as verification of equivalent behavior in the product runtime.

## Remaining release gates

**BLOCKED:** final build, source-bound launcher/runtime pairing and complete
applicable regressions; actual gameplay interaction, audio/controls observation,
normal shutdown/relaunch; new exact-revision screenshots; same-scene F9/F10
open/closed/compilation comparisons against the preserved previous binary;
frame-time, input-latency, animation-duration and resource-allocation evidence.

Frame Generation must remain disabled. Native process/resource queries and
PresentMon capture are external diagnostics; no injected instrumentation or
browser runtime is added to the product. Process creation, swap-chain setup,
loading screens and synthetic tests cannot certify gameplay. No game-FPS
improvement is claimed.
