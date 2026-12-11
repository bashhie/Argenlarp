# Resource and pipeline profiling

Set the existing local profiler's `LARP_PROFILE_CSV` to a **new file outside this
checkout**. Missing parent directories are created after validating the path;
existing files are never overwritten. Sampling starts at command startup, runs
every 500 ms on one worker, and flushes every sample. The rendering thread does no
profiling disk I/O. No unbounded queue of frame samples is needed. Ordinary
command returns stop and join the sampler. A crash or `ExitProcess` can bypass
the final sample.

```powershell
$env:LARP_PROFILE_CSV = 'D:\measurements\startup-resources.csv'
# Run the normal startup command with separate game mirror, cache and data paths.
python tools/measure/resources.py D:\measurements\startup-resources.csv
```

The CSV distinguishes process `PrivateUsage` (private committed bytes) from
`WorkingSetSize`. DXGI local and nonlocal usage are reported separately. The
existing GPU resource account supplies upload/staging, binding scratch and other
named resource pools; these counts overlap DXGI usage and must not be added to it.
Shader container and retained DXIL sizes are CPU payloads, not allocator totals.
DirectStorage staging is a scheduler reservation, not measured heap capacity.
Blob queue bytes include the writer's active job until its buffer is released;
the pending map and job share an Arc, so they are counted once per queued job.

The CSV also reports native title-frame count/rate, separate estimated generated
and displayed rates when the active provider exposes its multiplier, and mean,
P95, P99 and maximum native presentation intervals. Rate columns are in
milliframes/second; interval columns are in microseconds. Generated/displayed
rates are estimates from the provider's active multiplier, not GPU timestamps.
`cpu_frame_time_us` and `gpu_frame_time_us` remain empty because this sampling
path does not have per-frame CPU execution timing or D3D12 GPU timestamp results.
Empty means unavailable, not zero. Interval percentiles use a bounded
250-microsecond histogram and are bucket-resolution estimates.

Translation temporaries, CPU pipeline worker scratch, driver private allocations
and texture decoder intermediates are **empty/unmeasured**, not zero. Their sizes
cannot be deduced by subtracting unrelated counters from private bytes. Use heap
or allocation tracing to attribute that residual before changing memory bounds.
The profiler never starts a graphics device or storage workers merely to sample.

`pso_requests`, `pso_unique` and `pso_deduplicated` count calls to the shared pipeline
registry (title, listed and quad variants). Unique outcomes record the first
completed, failed or deliberately skipped result; completion includes successful
disk warmup without keeping a native object. Later recreation attempts are counted
in latency and driver-call counts. Pending includes queued and active work and is
not added to failures. Snapshots of separate atomics can differ briefly during
concurrent updates; assess consistent trends rather than requiring exact equality
in every row.

Queue wait spans accepted enqueue to worker/title claim. Creation latency spans
pipeline processing, including translation and driver calls; translation work and
translation dependency wait are separate cumulative durations. Driver timings
include cached-blob refusals and final compile attempts. A rejected blob followed
by a successful compile is a cache miss, not a failed pipeline. Driver and pipeline
durations overlap and must not be summed. Counts, totals and maxima let the
analyzer report average and maximum latency without storing an unbounded sample
history. Worker occupancy is sampled busy workers divided by started workers;
it is not CPU scheduling time. Completed busy/idle durations exclude work still
in progress. Compare them with external process CPU and disk measurements.
