//! Optional time-based CSV sampling. Disk I/O and OS memory queries happen on
//! one sampler thread, including before the first frame and during long loads.
//! Adapted from the local asynchronous profiler; unknown ownership stays unknown.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

static ENABLED: AtomicBool = AtomicBool::new(false);
static ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Bounded histogram for title-frame presentation intervals. The 250 us bins
/// preserve useful tail resolution without retaining per-frame samples.
const FRAME_BUCKET_NS: u64 = 250_000;
const FRAME_BUCKETS: usize = 512;
const FRAME_OVERFLOW: usize = FRAME_BUCKETS;

struct FrameCounters {
    frames: AtomicU64,
    intervals: AtomicU64,
    interval_ns: AtomicU64,
    max_interval_ns: AtomicU64,
    histogram: [AtomicU64; FRAME_BUCKETS + 1],
}

impl FrameCounters {
    const fn new() -> Self {
        Self {
            frames: AtomicU64::new(0),
            intervals: AtomicU64::new(0),
            interval_ns: AtomicU64::new(0),
            max_interval_ns: AtomicU64::new(0),
            histogram: [const { AtomicU64::new(0) }; FRAME_BUCKETS + 1],
        }
    }

    fn record(&self, interval_ns: Option<u64>) {
        self.frames.fetch_add(1, Relaxed);
        let Some(ns) = interval_ns.filter(|ns| *ns != 0) else {
            return;
        };
        self.intervals.fetch_add(1, Relaxed);
        self.interval_ns.fetch_add(ns, Relaxed);
        self.max_interval_ns.fetch_max(ns, Relaxed);
        let bucket = (ns / FRAME_BUCKET_NS) as usize;
        self.histogram[bucket.min(FRAME_OVERFLOW)].fetch_add(1, Relaxed);
    }

    fn take(&self, elapsed: Duration, multiplier: Option<u32>) -> FrameSample {
        let frames = self.frames.swap(0, Relaxed);
        let intervals = self.intervals.swap(0, Relaxed);
        let interval_ns = self.interval_ns.swap(0, Relaxed);
        let max_interval_ns = self.max_interval_ns.swap(0, Relaxed);
        let histogram: [u64; FRAME_BUCKETS + 1] =
            std::array::from_fn(|i| self.histogram[i].swap(0, Relaxed));
        let elapsed_ns = elapsed.as_nanos();
        let rate = |count: u64| {
            (elapsed_ns >= 100_000_000).then(|| {
                (u128::from(count) * 1_000_000_000_000 / elapsed_ns).min(u128::from(u64::MAX))
                    as u64
            })
        };
        let native_fps_milli = rate(frames);
        let generated_fps_milli = multiplier
            .filter(|n| *n > 1)
            .and_then(|n| rate(frames.saturating_mul(u64::from(n - 1))));
        let displayed_fps_milli =
            multiplier.and_then(|n| rate(frames.saturating_mul(u64::from(n))));
        let percentile = |numerator: u64| {
            if intervals == 0 {
                return None;
            }
            let rank = intervals.saturating_mul(numerator).div_ceil(100).max(1);
            let mut accumulated = 0u64;
            for (bucket, count) in histogram.iter().enumerate() {
                accumulated = accumulated.saturating_add(*count);
                if accumulated >= rank {
                    return Some(if bucket == FRAME_OVERFLOW {
                        max_interval_ns
                    } else {
                        ((bucket as u64 + 1) * FRAME_BUCKET_NS).min(max_interval_ns)
                    });
                }
            }
            Some(max_interval_ns)
        };
        FrameSample {
            frames,
            multiplier,
            native_fps_milli,
            generated_fps_milli,
            displayed_fps_milli,
            mean_interval_us: (intervals != 0).then(|| interval_ns / intervals / 1_000),
            p95_interval_us: percentile(95).map(|ns| ns / 1_000),
            p99_interval_us: percentile(99).map(|ns| ns / 1_000),
            max_interval_us: (intervals != 0).then_some(max_interval_ns / 1_000),
        }
    }
}

static FRAME_COUNTERS: FrameCounters = FrameCounters::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FrameSample {
    frames: u64,
    multiplier: Option<u32>,
    native_fps_milli: Option<u64>,
    generated_fps_milli: Option<u64>,
    displayed_fps_milli: Option<u64>,
    mean_interval_us: Option<u64>,
    p95_interval_us: Option<u64>,
    p99_interval_us: Option<u64>,
    max_interval_us: Option<u64>,
}

/// Record a title frame at the presentation meter. This is a single atomic
/// update per frame only while the opt-in CSV sampler is active.
pub(crate) fn presented_frame(interval: Option<Duration>) {
    if enabled() {
        FRAME_COUNTERS.record(interval.map(|d| d.as_nanos().min(u64::MAX as u128) as u64));
    }
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub(crate) fn now_ns() -> u64 {
    ORIGIN
        .get_or_init(Instant::now)
        .elapsed()
        .as_nanos()
        .min(u64::MAX as u128) as u64
}

pub(crate) struct Timing([AtomicU64; 3]);

impl Timing {
    pub(crate) const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; 3])
    }
    pub(crate) fn add(&self, duration: Duration) {
        let ns = duration.as_nanos().min(u64::MAX as u128) as u64;
        self.0[0].fetch_add(1, Relaxed);
        self.0[1].fetch_add(ns, Relaxed);
        self.0[2].fetch_max(ns, Relaxed);
    }
    pub(crate) fn values(&self) -> [u64; 3] {
        std::array::from_fn(|i| self.0[i].load(Relaxed))
    }
}

pub(crate) struct Sample(Vec<(&'static str, Option<u64>)>);

impl Sample {
    pub(crate) fn set(&mut self, name: &'static str, value: u64) {
        self.0.push((name, Some(value)));
    }
    pub(crate) fn optional(&mut self, name: &'static str, value: Option<u64>) {
        self.0.push((name, value));
    }
    pub(crate) fn timing(&mut self, names: [&'static str; 3], timing: &Timing) {
        for (name, value) in names.into_iter().zip(timing.values()) {
            self.set(name, value);
        }
    }
}

/// Stops and joins the sampler when a command returns normally. ExitProcess and
/// crashes can bypass Drop; every sample is flushed independently for that case.
pub struct Recorder(Sender<()>, Option<std::thread::JoinHandle<()>>);

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.send(());
        if let Some(thread) = self.1.take() {
            let _ = thread.join();
        }
        ENABLED.store(false, Relaxed);
    }
}

/// Enable `LARP_PROFILE_CSV` at command start, with a read-only DirectStorage
/// snapshot callback: staging reservation bytes, active reads and waiting reads.
/// The flag is retained from the local profiler; it is diagnostic-only and may
/// become a regular profiling command once the CSV schema is stable.
pub fn start(storage: fn() -> [u64; 3]) -> Option<Recorder> {
    let path = std::path::PathBuf::from(std::env::var_os("LARP_PROFILE_CSV")?);
    let opened = (|| -> anyhow::Result<std::fs::File> {
        larp_core::ensure_outside_repo(&path)?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        // Recheck after creating parent directories so a path that resolves
        // through a symlink cannot place telemetry inside a source tree.
        larp_core::ensure_outside_repo(&path)?;
        Ok(std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?)
    })();
    let file = match opened {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(%error, "profile CSV not opened");
            return None;
        }
    };
    ORIGIN.get_or_init(Instant::now);
    let (sender, stop) = channel();
    ENABLED.store(true, Relaxed);
    let worker = std::thread::Builder::new()
        .name("larp-profile-csv".into())
        .spawn(move || {
            let began = Instant::now();
            let mut previous_sample = began;
            let mut output = std::io::BufWriter::new(file);
            let mut header = None;
            loop {
                let sample_at = Instant::now();
                let elapsed = sample_at.saturating_duration_since(previous_sample);
                previous_sample = sample_at;
                let sample = snapshot(began, elapsed, storage);
                let columns: Vec<_> = sample.0.iter().map(|(name, _)| *name).collect();
                let result = (|| -> std::io::Result<()> {
                    if header.is_none() {
                        writeln!(output, "{}", columns.join(","))?;
                        header = Some(columns.clone());
                    }
                    debug_assert_eq!(header.as_ref(), Some(&columns));
                    let values: Vec<_> = sample
                        .0
                        .iter()
                        .map(|(_, n)| n.map_or(String::new(), |n| n.to_string()))
                        .collect();
                    writeln!(output, "{}", values.join(","))?;
                    output.flush()
                })();
                if let Err(error) = result {
                    tracing::warn!(%error, "profile CSV write failed");
                    break;
                }
                match stop.recv_timeout(Duration::from_millis(500)) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
        });
    match worker {
        Ok(worker) => {
            tracing::info!(path = %path.display(), "time-based profile CSV started");
            Some(Recorder(sender, Some(worker)))
        }
        Err(error) => {
            ENABLED.store(false, Relaxed);
            // This path was created with `create_new` above, so removing it
            // cannot delete a pre-existing user report.
            let _ = std::fs::remove_file(&path);
            tracing::warn!(%error, "profile sampler not started");
            None
        }
    }
}

fn snapshot(began: Instant, elapsed: Duration, storage: fn() -> [u64; 3]) -> Sample {
    let mut s = Sample(Vec::with_capacity(80));
    s.set("elapsed_ms", began.elapsed().as_millis() as u64);
    let frame = FRAME_COUNTERS.take(elapsed, crate::overlay::perf::generation_multiplier());
    s.set("native_frames", frame.frames);
    s.optional(
        "frame_generation_multiplier",
        frame.multiplier.map(u64::from),
    );
    s.optional("native_fps_milli", frame.native_fps_milli);
    s.optional("generated_fps_estimate_milli", frame.generated_fps_milli);
    s.optional("displayed_fps_estimate_milli", frame.displayed_fps_milli);
    s.optional("native_frame_interval_mean_us", frame.mean_interval_us);
    s.optional("native_frame_interval_p95_us", frame.p95_interval_us);
    s.optional("native_frame_interval_p99_us", frame.p99_interval_us);
    s.optional("native_frame_interval_max_us", frame.max_interval_us);
    // The current runtime has no per-frame CPU-time or GPU-timestamp sample in
    // this path. Empty means unavailable; it must never be reported as zero.
    s.optional("cpu_frame_time_us", None);
    s.optional("gpu_frame_time_us", None);
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: a sized output structure and the current process's pseudo handle.
    let filled = unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut memory).cast(), memory.cb)
    } != 0;
    s.optional(
        "private_committed_bytes",
        filled.then_some(memory.PrivateUsage as u64),
    );
    s.optional(
        "working_set_bytes",
        filled.then_some(memory.WorkingSetSize as u64),
    );
    let groups = crate::host::host_if_initialized().and_then(|h| h.video_memory_groups());
    s.optional("gpu_dedicated_used_bytes", groups.map(|g| g[0][1]));
    s.optional("gpu_dedicated_budget_bytes", groups.map(|g| g[0][0]));
    s.optional("gpu_shared_used_bytes", groups.map(|g| g[1][1]));
    let account = crate::hostmem::now();
    for (name, pool) in [
        ("upload_staging_pc_bytes", crate::hostmem::Pool::Upload),
        ("bind_scratch_pc_bytes", crate::hostmem::Pool::Bind),
        ("readback_pc_bytes", crate::hostmem::Pool::ReadBack),
    ] {
        s.set(
            name,
            account.pools[pool as usize][crate::hostmem::Place::Pc as usize],
        );
    }
    s.set(
        "gpu_named_card_bytes",
        account.total(crate::hostmem::Place::Card),
    );
    s.set(
        "gpu_named_pc_bytes",
        account.total(crate::hostmem::Place::Pc),
    );
    for (name, pool) in [
        ("gpu_alias_pool_card_bytes", crate::hostmem::Pool::AliasPool),
        (
            "gpu_texture_objects_card_bytes",
            crate::hostmem::Pool::Textures,
        ),
        (
            "gpu_frame_generation_card_bytes",
            crate::hostmem::Pool::FrameGen,
        ),
        ("gpu_title_copies_card_bytes", crate::hostmem::Pool::Copies),
        ("gpu_fed_heap_card_bytes", crate::hostmem::Pool::FedHeap),
        ("gpu_binding_card_bytes", crate::hostmem::Pool::Bind),
    ] {
        s.set(
            name,
            account.pools[pool as usize][crate::hostmem::Place::Card as usize],
        );
    }
    s.set("gpu_kept_mip_bytes", crate::mips::kept_bytes());
    s.set(
        "gpu_retired_objects_waiting",
        crate::host::retired_waiting() as u64,
    );
    crate::dlss::profile(&mut s);
    let [containers, container_bytes, translations, dxil_bytes] = crate::pipeline::kept();
    for (name, value) in [
        ("shader_containers", containers),
        ("shader_container_bytes", container_bytes),
        ("shader_translations", translations),
        ("shader_dxil_bytes", dxil_bytes),
    ] {
        s.set(name, value);
    }
    // These require allocator/driver attribution; private bytes do not identify
    // their owner. Empty values are deliberately different from measured zero.
    s.optional("shader_translation_temporary_bytes", None);
    s.optional("pipeline_worker_cpu_scratch_bytes", None);
    s.optional("driver_private_allocation_bytes", None);
    s.optional("texture_decode_intermediate_bytes", None);
    let [staging, running, waiting] = storage();
    s.set("dstorage_staging_reserved_bytes", staging);
    s.set("dstorage_running", running);
    s.set("dstorage_waiting", waiting);
    let (hits, misses) = crate::shader_cache::counts();
    s.set("shader_cache_hits", hits);
    s.set("shader_cache_misses", misses);
    s.set(
        "translation_work_ns",
        crate::pipeline::TRANSLATION_NS[0].load(Relaxed),
    );
    s.set(
        "translation_dependency_wait_ns",
        crate::pipeline::TRANSLATION_NS[1].load(Relaxed),
    );
    crate::pipeline::profile(&mut s);
    crate::cardmem::profile(&mut s);
    crate::list::profile(&mut s);
    crate::shadow::worker_profile(&mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_window_reports_native_and_generated_rates_separately() {
        let counters = FrameCounters::new();
        for interval in [Some(16_000_000), Some(17_000_000), Some(40_000_000)] {
            counters.record(interval);
        }
        let sample = counters.take(Duration::from_secs(1), Some(2));
        assert_eq!(sample.frames, 3);
        assert_eq!(sample.native_fps_milli, Some(3_000));
        assert_eq!(sample.generated_fps_milli, Some(3_000));
        assert_eq!(sample.displayed_fps_milli, Some(6_000));
        assert_eq!(sample.mean_interval_us, Some(24_333));
        assert_eq!(sample.p95_interval_us, Some(40_000));
        assert_eq!(sample.p99_interval_us, Some(40_000));
        assert_eq!(sample.max_interval_us, Some(40_000));
    }

    #[test]
    fn frame_rates_are_unavailable_for_short_windows_and_unknown_generation() {
        let counters = FrameCounters::new();
        counters.record(None);
        assert_eq!(
            counters.take(Duration::from_millis(10), None),
            FrameSample {
                frames: 1,
                multiplier: None,
                ..FrameSample::default()
            }
        );
    }

    #[test]
    fn telemetry_csv_row_has_the_same_number_of_fields_as_its_header() {
        let mut sample = Sample(Vec::new());
        sample.set("frame_count", 4);
        sample.optional("gpu_frame_time_us", None);
        let header = sample
            .0
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(",");
        let row = sample
            .0
            .iter()
            .map(|(_, value)| value.map_or(String::new(), |value| value.to_string()))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(header.split(',').count(), row.split(',').count());
        assert_eq!(row, "4,");
    }
    #[test]
    fn timings_keep_total_and_maximum_independently() {
        let timing = Timing::new();
        std::thread::scope(|scope| {
            for ns in [3, 9, 7, 2] {
                let timing = &timing;
                scope.spawn(move || timing.add(Duration::from_nanos(ns)));
            }
        });
        assert_eq!(timing.values(), [4, 21, 9]);
    }
}
