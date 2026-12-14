# Derived V2 runtime execution paths

This map describes the pinned VODKA workspace plus the reproduced ArgenLARP
integration. The parent checkout's historical renderer is not the implementation
target. Costs not captured in gameplay remain unknown.

| Operation | Actual path | Dependencies and critical-path relevance |
| --- | --- | --- |
| Launch and image preparation | `apps/larp/src/main.rs` Run -> `run::run` -> `larp_loader::prepare/load` | Loads the image before title execution; startup only. |
| Title settings | `run::run` -> `larp_hle::runtime` -> `settings::load` -> title hooks | Settings and environment determine effective rendering; preserve both. |
| Device and adapter | HLE `modules/d3d12x` -> `larp_gpu::device::create` -> lazy `host::host/create` | Host makes graphics, compute and copy queues, fences, and DXGI adapter. Device initialization is serialized once. |
| Shader translation | `pipeline` shader access -> `shader_cache::host_shader/translation/cached` -> `larp_shader::emit` | Cache identity includes normalized translator sources and host wave/descriptor/float settings. First-use translation can block pipeline creation. |
| PSO creation and warm cache | `pipeline::create_graphics/create_compute/create_stream` -> `make::Pending` -> `pipeline/host` -> `blobs::pipeline` | Background warm queue and demand creation differ; skipping a warm pipeline must never skip a demanded draw. |
| Command-list recording | `list.rs`, `list/thin.rs`, `draw.rs`, `host::HostList` | Per-recording-thread contexts and deferred host translation already exist. COM lifetime pins survive deferred recording. |
| Worker distribution | `apps/larp/src/subrender.rs` -> `larp_game::subrender` -> moved title arrays and recording hooks | Title recording counts are constrained by its context bit masks, not simply host core count. Existing expansion can turn off the title's own async-compute option; host queue overlap is a distinct mechanism. |
| Title submission | `queue::execute/execute_x` -> `submit_cut` -> list detachment -> `host::execute_late` or `execute` | Queue-held waits and list cuts preserve producer/consumer ordering. SENDPREP can split dependency-closed groups. |
| Submission preparation | `Host::submit` -> submission mutex -> order planning, refresh/copies, preludes, snapshots -> send | CPU preparation counter starts after initial lock/order/sweep work; the new wall/lock counters keep those distinctions visible. |
| Graphics/compute execution | `Host::send_groups/send_lists` -> `ExecuteCommandLists` -> queue fence | Cross-queue order follows texture/buffer/RT touches. Graphics-only states cannot enter compute lists. |
| Copy execution | `Host::copy_send` -> copy-stream planning -> copy list -> copy fence -> `behind_copies` | Staging data must live until the consuming flight completes. Copy waits on host queues are GPU dependencies, not CPU execution time. |
| GPU uploads | `scratch_buffer`, `Host::card_mapped_buffer/upload_buffer`, `heapfeed`, `staging` | Existing GPU-upload attempt has an ordinary upload fallback. Windows 10 must be tested; neither OS support nor a fast path is assumed. |
| Streaming and allocation | title pager/mip hooks -> `pager`, `streamed`, `mips`, `texheap`, `ownedslab`, `resource` | Async archive/decompression and resource preparation compete for CPU time. User texture levels remain fixed. |
| Memory budget | `cardmem::look/refresh_look/may_grow/may_place` -> `Host::video_memory` | DXGI local budget is dynamic. Placeable copies, required resources, retained mips and title demand have different policies. |
| RT preparation and build | `rt::prebuild`, batched build -> geometry/instance preparation -> `record_jobs` -> D3D12 AS builds | BLAS/TLAS data, scratch, postbuild results, compaction and in-place updates have distinct lifetimes. Existing fast-trace policy and oversized slabs are already present. |
| Presentation | `queue::present` -> resource host side -> `Host::present` -> copy/plane composition -> DXGI Present | One title PresentX can lead to additional FG presents. Source IDs alone do not prove visible gameplay; correlate with independent ETW. |
| GPU completion and reclamation | host lander/relay -> completed fence -> flight landing -> reset/recycle/retire | Timestamp readbacks are read here, never by adding a frame wait. Lists, descriptors and COM resources must not be recycled early. |
| Shutdown | `lifecycle::end_title/end` or CRT `kernel::exit` -> UI/input shutdown -> cache save -> termination | Capture export flushes on normal shutdown; crash/forced termination leaves incomplete evidence. |

The sustained frame dependency chain is title simulation/recording -> required
submission preparation -> host queue dependencies and rendering -> presentation.
Recording, uploads and different host queues may overlap. Summing their elapsed
durations overstates frame time. Timing traces must locate the longest dependent
chain and idle gaps before choosing a rewrite.

Current ranked hypotheses are deliberately conditional:

| Rank | Hypothesis | Evidence now | Falsification and next measurement |
| --- | --- | --- | --- |
| 1 | Source-frame and GPU attribution are insufficient for acceptance | Shipped HUD/logs do not export per-frame source IDs; existing GPU-looking log value counts CPU waiting | QPC source brackets + PresentMon + fence-completed GPU spans must agree, with FG Off. Instrumentation is implementation work, not a speed claim. |
| 2 | Warm-start pipeline work is avoidable | Actual startup held about 100,000 pipeline jobs; VODKA v0.5.5 adds a validated description-skip manifest | Compare second warmed launches. If pipeline preparation is absent in steady gameplay, it cannot explain sustained FPS. Native Windows scoping must precede a manifest port. |
| 3 | CPU submission serializes title progress | DILIH has a compatible research direction; no local gameplay evidence yet | Compare prepare wall time, lock wait, title-call timeline and GPU idle gaps. Reject if GPU execution dominates the frame. |
| 4 | VRAM/PCIe or RT consumes the remaining frame budget | 8 GB card and Windows 10 are verified; no representative loaded-world measurement yet | Measure DXGI local/nonlocal budgets, copy occupancy, RT timestamps and shader traces before changing allocator or RT policy. |

Predicted local frame-time improvements, ceilings, and confidence in an FPS gain
are unknown until the gameplay baseline exists. Upstream benchmark numbers are
not substituted for those measurements.
