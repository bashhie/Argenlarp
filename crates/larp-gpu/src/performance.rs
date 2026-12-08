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
    fn optional(&mut self, name: &'static str, value: Option<u64>) {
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
            let mut output = std::io::BufWriter::new(file);
            let mut header = None;
            loop {
                let sample = snapshot(began, storage);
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
            tracing::warn!(%error, "profile sampler not started");
            None
        }
    }
}

fn snapshot(began: Instant, storage: fn() -> [u64; 3]) -> Sample {
    let mut s = Sample(Vec::with_capacity(80));
    s.set("elapsed_ms", began.elapsed().as_millis() as u64);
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
    s
}

#[cfg(test)]
mod tests {
    use super::*;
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
