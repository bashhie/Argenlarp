# F10 DLSS reset investigation

## Reproduction and attribution

Windows 10 19045, GeForce RTX 5060 Ti 8 GB, NVIDIA 621.47, Series S,
1920x1080 output, DLSS and NGX frame generation 2x. Tests use copied save and
configuration directories and the existing compatible disk caches. No original
configuration, save, shader cache or pipeline cache was deleted.

The initial gameplay log reproduced a persistent collapse:

| State | Native FPS | Frame interval | CPU submission preparation | GPU submission wait | Local / shared memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| Balanced before switching (five samples) | 27.2 median | 36.8 ms | 5.8 ms | 0.0 ms | 6148 / 656 MiB at last sample |
| Quality, 15–65 seconds after reset | 2.7 median | 374.0 ms | 6.55 ms | 322.75 ms | 6415 / 685 MiB at last sample |
| Back to Balanced, 15–90 seconds after reset | 2.8 median | 356.7 ms | 7.8 ms | 297.3 ms | 6383 / 683 MiB at last sample |

All these intervals had zero pending PSOs. The scene continued while sampling;
these are symptom measurements, not a fixed-camera performance benchmark.
The log's “on the GPU” field measures a submission wait; it is not a GPU timestamp
measurement. The subsequent instrumented run uses `LARP_CARD_TIMES` to distinguish
GPU pass execution from those CPU waits.

The instrumented Quality → Ultra Quality → Quality run recorded:

- Each obsolete DLSS feature was released before the next feature was created.
  Created minus released returned to one. There was no accumulation of DLSS
  Super Resolution instances in that run.
- Ultra Quality briefly used 7683 MiB against a 6999 MiB local budget. Returning
  to Quality still left the game at approximately 2 FPS after memory fell below
  the budget.
- The timestamp report attributed hundreds of milliseconds to ordinary scene
  passes, while DLSS evaluation remained approximately 2 ms. The failure is not
  continuous NGX initialization or DLSS evaluation alone.
- Existing cleanup unmade 1666 and 1386 obsolete alias-pool descriptor slots,
  respectively. Reclaiming those slots at submission time did not prevent the
  earlier allocation burst.

## Execution path and change

F10 stages edits in `settings/transaction.rs`. Apply validates and persists them
on one worker, then `persistence::publish_reload` publishes changed values.
`dlss::render_frame_begins` requests the title's reset on its render thread;
`dlss::resetting` takes the selected provider and scale. The title rebuilds its
resolution-dependent targets and FidelityFX context. A DLSS context creates a
feature on its first dispatch. Lists retain that feature until their GPU work
finishes. The NGX runtime and the shader/PSO caches remain available throughout.

The reservation replacement already marks old alias-pool generations stale.
Previously their cleanup waited for the first submission using replacement
resources. This permits old descriptor holds and a replacement pool to occupy
VRAM together during the rebuild. The change invokes the existing serialized,
fence-safe cleanup when the replacement reservation is installed, before its
resources allocate host memory. The submission path retains its retry behavior.

Unused GPU mip textures are also dropped before the reset's allocation burst.
Active textures and references held by GPU lists retain their owners. This clears
only the in-memory reuse cache, not files on disk or the configured mip limit.

The optional CSV sampler additionally records DLSS feature/context lifetimes,
reset counts, requested/active provider state, dimensions, retired objects and
individual GPU memory pools. No new environment variable or setting is added.

Closing F10 hides its overlay, releases the painter, stops inspection and removes
its telemetry sampling consumer. The existing closed-menu input path does not
reload configuration files. Outstanding accepted saves are polled until their
single result arrives.

## Validation status

The release candidate and regression tests are under validation. The fix is not
accepted on build success alone. The complete six-mode transition matrix,
multiple-session recovery, device validation and memory stability must be
recorded before claiming the runtime bug is fixed.

Evidence is stored outside the repository in
`%LOCALAPPDATA%\Temp\opencode\dlss-hot-switch-20261210`: the initial workspace
patch, executable hashes, original reproduction log, independent runtime logs,
500 ms resource CSVs, timestamp reports, UI event timestamps and screenshots.
