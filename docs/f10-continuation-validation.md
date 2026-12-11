# F10 continuation validation

This report distinguishes source implementation, automated checks and observed gameplay. It contains no predicted FPS gains.

## Baseline and preservation

The requested checkout began on `feat/argenlarp-runtime-center` at `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`, with extensive existing renderer, input, documentation and menu changes. The complete porcelain status, tracked binary diff and SHA-256 inventory were recorded externally before edits. No game or launcher was running at the audit; a Cargo check was running. No cache or original game asset was removed or rewritten.

The baseline had two reproduced failures: `world_tab` did not compile because its helper returned an iterator with incompatible lifetimes; its world registry test incorrectly required the renderer-owned `texture_detail` setting to be an untested title field. Both were fixed before launching the baseline through ARGENLARP Launcher.

The verified delivery base is the fork's `integration/optimization`, observed at `00843c80edeec9e6d9a3a9efd1c48bee79dd98a6`. An isolated delivery worktree preserves unrelated local changes. It does not include shader translators, blob-key changes or indirect-draw optimizations.

## Implemented behavior

| Feature | Code status | Verification scope |
| --- | --- | --- |
| Stable settings registry, metadata, choices and engine bindings | IMPLEMENTED | Unique identifiers, bounds, finite values and all field choices checked automatically |
| Object/grass/vehicle/vegetation/streaming fields | IMPLEMENTED | Settings-block byte writes/readbacks checked; visual impact remains unverified |
| Crowd and traffic density | IMPLEMENTED | Exact executable getter/caller checks; reduction-only validation; gameplay population counts pending |
| Shared world staging, Apply, Cancel, Reset, profiles | IMPLEMENTED | Persistence, profile parsing and staging tests |
| External configuration conflicts | IMPLEMENTED | Shared launcher lock; disjoint edits merge; conflicting keys reject without changing disk |
| F10 edge handling and focus recovery | IMPLEMENTED | Open/close, held-input, focus-return and post-close tests; baseline title-menu observation |
| Closed-menu rendering/telemetry lifecycle | IMPLEMENTED | No painter/inspection worker retained after close; input allocations measured separately |
| Effective-state readouts | IMPLEMENTED | Last engine apply value is separate from saved/running requests and provider status |
| Visual/performance verification for every option | BLOCKED | Actual gameplay scene and per-setting comparisons still required |

Defaults for title fields are captured from the title, rather than invented numeric constants. Bounds describe the listed choices; nonuniform lists step by one choice. Settings with no identified consumer are disabled. Provider-dependent values are checked against initialized capabilities. Resolution and other startup-only values remain marked for restart.

## Configuration ownership

The launcher owns normal startup and launch arguments. F10 and launcher graphics use the same title-specific `settings.ini`; environment/launch overrides take precedence. The launcher blocks writes while its child is active. Runtime Apply takes the same `settings.write-lock`, rereads current disk contents, merges disjoint edits and refuses conflicting edits to the same key. No runtime request is published after a failed write. Reload is explicit or occurs when opening F10; closed frames never poll the filesystem. Named profiles are snapshots of requested values, not a second active configuration system.

## Automated evidence

The original continuation workspace completed 342 HLE unit tests, with 0 failures and 12 ignored tests. Registry tests and the dedicated input integration test passed. Later integration checks are recorded below as they finish.

The input integration test wraps the application allocator and measures allocations on the input thread only:

| Operation | Iterations | Mean time | Allocations | Requested bytes |
| --- | ---: | ---: | ---: | ---: |
| Closed, movement held | 200,000 | 45.9 ns/poll | 0 | 0 |
| Open, idle | 100,000 | 59.3 ns/poll | 0 | 0 |
| Navigation press/release | 100 | 71.2 us/pair | 32,671 total | 4,555,548 total |
| Closed after navigation | 200,000 | 49.1 ns/poll | 0 | 0 |

This is a synthetic input-path measurement, not an FPS benchmark. It excludes painter-thread allocations, GPU rendering and disk operations. Navigation constructs an owned view only on input changes; idle polls reuse it. No CPU/GPU frame-time reduction is claimed.

The existing launcher worktree completed its release build, 40 Rust tests, 9 frontend tests, TypeScript check and production frontend build. Its source included unrelated ongoing release work and is identified separately from this menu branch.

## Actual title run

Hardware: Windows, NVIDIA RTX 5060 Ti 8 GB, driver `32.0.16.2147`; Series S, 1920x1080, DLSS Quality, frame generation 2x, texture detail one mip down. The baseline was started through the actual ARGENLARP Launcher using the existing compatible cache at the user's configured location.

F10 was observed in the actual title's startup menu. The run remained behind the title's startup pipeline hold (60,619 queued pipelines); this is **not actual gameplay verification**. Startup-menu presentation figures cannot establish gameplay FPS, frame pacing, isolated CPU/GPU overhead or population behavior. No gameplay verification box is checked on that basis.

## Remaining validation

Actual gameplay checks must cover open/close, navigation, focus loss/return, movement restoration, every supported setting, Apply/Cancel/Reset, restart-only policies, provider failures, save/reload and unchanged graphics features. Alternating equivalent-scene samples must cover closed/open/navigation/adjustments/profile Apply/save/reload, with FPS, frame intervals, CPU/GPU costs, memory and allocation attribution. Mission/scripted actors and scene population changes need direct observation. These gates remain BLOCKED until the title reaches gameplay and measurements are collected.
