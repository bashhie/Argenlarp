# Graphics / compute scheduling

Status: **PARTIALLY IMPLEMENTED**. No critical-path GPU improvement is claimed.

VODKA v0.7.0 already has separate direct, compute and copy queues,
capability-dependent command lists, compute barrier sanitization, resource-touch
tracking and cross-queue fences. Its default async-compute support is inherited,
not a new Whiskey port.

Whiskey's `queues.rs::sends_boundary` and `host.rs` add a signal immediately
after coalesced helper-upload lists. Previously the compute consumer could wait
behind the first title group or the complete graphics submission. The candidate
adapts this one boundary, without importing narrower resource guesses, removing
waits or changing the final resource-retirement fence. The helper signal is
removed from the list of title-group marks before deferred writes are assigned.
It only applies when helper lists precede title lists and a compute queue has
already been used. Conventional one-queue operation retains its path.

Whiskey barrier coalescing, layout-scoped copy barriers and alias-pool packing
remain **DEFERRED**. The coalescing implementation queues barriers across host
calls and flushes before work; auditing only the merge helper would miss commands
that must trigger a flush. Split, UAV, alias and overlapping subresource ordering
must remain intact. The packing code must preserve common-page byte restrictions
and opaque-format exclusions already present in VODKA.

Tests of boundary decisions and title-group signal ordering are separate from
hardware execution. Queue waits, graphics/compute/copy GPU spans, idle periods,
combined wall time and GPU-based validation remain **NOT TESTED** unless a
later exact-build evidence record says otherwise. Queue durations must not be
summed to infer frame time when execution overlaps.
