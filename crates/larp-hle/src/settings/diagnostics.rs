//! Cached developer pages. One bounded request/reply worker samples existing
//! providers; UI drawing reads only owned strings and a bounded frame history.

use std::sync::mpsc::{Receiver, SyncSender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum Page {
    Overview,
    Performance,
    Shaders,
    Pipelines,
    Resources,
    Streaming,
    Events,
    Memory,
}

#[derive(Clone)]
pub(super) struct Readout {
    pub label: String,
    pub value: String,
    pub detail: String,
}

#[derive(Default)]
pub(super) struct Report {
    pub pages: [Vec<Readout>; 8],
    pub history: Vec<f32>,
    pub generation: u64,
    updated: u16,
}

#[derive(Default)]
pub(super) struct Inspector {
    worker: Option<(SyncSender<u16>, Receiver<Report>)>,
    requested: Option<Instant>,
    waiting: bool,
    visible: u16,
    pub report: Report,
    pub error: Option<String>,
}

impl Inspector {
    pub(super) fn poll(&mut self, visible: u16) -> bool {
        if self.visible != visible {
            self.visible = visible;
            self.requested = None;
        }
        if self.worker.is_none() {
            if self
                .requested
                .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
            {
                return false;
            }
            let (send, receive) = std::sync::mpsc::sync_channel(1);
            let (reply, result) = std::sync::mpsc::sync_channel(1);
            let worker = std::thread::Builder::new()
                .name("argenlarp-inspection".into())
                .spawn(move || {
                    let mut generation = 0;
                    while let Ok(visible) = receive.recv() {
                        generation += 1;
                        let mut report = collect_visible(visible);
                        report.generation = generation;
                        if reply.send(report).is_err() {
                            break;
                        }
                    }
                });
            match worker {
                Ok(_) => self.worker = Some((send, result)),
                Err(error) => {
                    self.error = Some(error.to_string());
                    self.requested = Some(Instant::now());
                    return true;
                }
            }
        }
        let Some((send, receive)) = &self.worker else {
            return false;
        };
        let mut changed = false;
        match receive.try_recv() {
            Ok(mut report) => {
                for (index, page) in report.pages.iter_mut().enumerate() {
                    if report.updated & (1 << index) != 0 {
                        self.report.pages[index] = std::mem::take(page);
                    }
                }
                if report.updated & (1 << Page::Performance as usize) != 0 {
                    self.report.history = report.history;
                }
                self.report.generation = report.generation;
                self.waiting = false;
                self.error = None;
                changed = true;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.error = Some("Diagnostic provider stopped.".into());
                self.worker = None;
                self.waiting = false;
                self.requested = Some(Instant::now());
                return true;
            }
            Err(_) => {}
        }
        if !self.waiting
            && self
                .requested
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
            && send.try_send(visible).is_ok()
        {
            self.requested = Some(Instant::now());
            self.waiting = true;
        }
        changed
    }

    pub(super) fn refresh(&mut self) {
        self.requested = None;
    }

    pub(super) fn stop(&mut self) {
        // Dropping both ends wakes the idle worker or releases a pending reply.
        self.worker = None;
        self.requested = None;
        self.waiting = false;
        self.visible = 0;
    }

    pub(super) fn export(&self) -> String {
        let mut text = format!(
            "ARGENLARP diagnostic snapshot v1\nSample generation: {}\nPages retain their last visible sample. Unvisited pages are empty. Counters are sampled independently, not an atomic GPU transaction.\n\n",
            self.report.generation
        );
        for (name, page) in [
            "Overview",
            "Performance",
            "Shaders",
            "Pipelines",
            "Resources",
            "Streaming",
            "Events",
            "Memory",
        ]
        .iter()
        .zip(&self.report.pages)
        {
            text.push_str(&format!("[{name}]\n"));
            for row in page {
                text.push_str(&format!(
                    "{} = {}\n  {}\n",
                    row.label,
                    row.value,
                    row.detail.replace('\n', " ")
                ));
            }
            text.push('\n');
        }
        text
    }
}

fn row(label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) -> Readout {
    Readout {
        label: label.into(),
        value: value.into(),
        detail: detail.into(),
    }
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
}

fn support(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Supported",
        Some(false) => "Unsupported",
        None => "Unknown",
    }
}

pub(super) fn collect() -> Report {
    collect_visible(u16::MAX)
}

fn collect_visible(visible: u16) -> Report {
    let mut report = Report::default();
    report.updated = visible;
    let wanted = |page: Page| visible & (1 << page as usize) != 0;
    let gpu = larp_gpu::inspection::snapshot();
    if wanted(Page::Overview) {
        let overview = &mut report.pages[Page::Overview as usize];
        overview.push(row("ARGENLARP runtime", env!("CARGO_PKG_VERSION"), "Unified settings and developer suite. Build commit is not embedded in this base; no commit is inferred from the current directory."));
        overview.push(row(
            "Build",
            if cfg!(feature = "diagnostics") {
                "Diagnostics"
            } else if cfg!(debug_assertions) {
                "Debug"
            } else {
                "Release"
            },
            "Diagnostics instrumentation is a Cargo feature, independent of debug assertions.",
        ));
        overview.push(row(
            "Commit identifier",
            "Unknown",
            "This build does not embed a source commit identifier.",
        ));
        overview.push(row(
            "Runtime mode",
            crate::console::current().name(),
            "Console model selected by the runner.",
        ));
        overview.push(row(
            "D3D12 device",
            if gpu.initialized {
                "Initialized"
            } else {
                "Unavailable"
            },
            "Inspection never initializes a graphics device. Missing providers remain unavailable.",
        ));
        overview.push(row("Rendering backend", if gpu.initialized { "Direct3D 12" } else { "Unavailable" }, "Backend of the initialized host renderer. This build has no alternate live backend selector."));
        if let Ok(held) = super::STATE.try_lock() {
            if let Some(state) = held.as_ref() {
                for key in [
                    "resolution",
                    "upscaler",
                    "upscaler_mode",
                    "frame_generation",
                    "frame_generator",
                ] {
                    if let Some(opt) = state.opts.iter().find(|o| o.def.key == key) {
                        let value = opt.observed.map(|v| opt.number(v)).unwrap_or_else(|| {
                            opt.env
                                .as_ref()
                                .map(|v| v.0.clone())
                                .unwrap_or_else(|| opt.text(opt.running))
                        });
                        overview.push(row(
                            format!("{} · this run", opt.def.label),
                            value,
                            if opt.observed.is_some() {
                                "Last value observed at the title's settings apply boundary."
                            } else {
                                "Running request; provider activity is reported separately below."
                            },
                        ));
                    }
                }
            }
        }
        if let Some((adapter, driver)) = &gpu.adapter {
            overview.push(row(
                "Active adapter",
                adapter,
                "DXGI description of the adapter actually selected by D3D12.",
            ));
            overview.push(row(
                "Adapter driver",
                driver.map_or_else(
                    || "Unknown".into(),
                    |d| {
                        format!(
                            "{}.{}.{}.{}",
                            d >> 48,
                            (d >> 32) & 65535,
                            (d >> 16) & 65535,
                            d & 65535
                        )
                    },
                ),
                "Driver package version returned by the selected DXGI adapter.",
            ));
        }
        overview.push(row("Mesh shader capability", support(gpu.mesh_supported), "Hardware and shader-model capability. This does not mean the title is currently using a mesh pipeline."));
        overview.push(row(
            "DXR capability",
            gpu.raytracing_tier.map_or_else(
                || "Unknown".into(),
                |t| format!("Tier {}.{}", t / 10, t % 10),
            ),
            "D3D12 raytracing tier; capability does not prove a ray-traced effect is active.",
        ));
        overview.push(row(
            "Device status",
            gpu.device_removed.map_or_else(
                || "Unknown".into(),
                |hr| {
                    if hr == 0 {
                        "Available".into()
                    } else {
                        format!("Removed: 0x{:08X}", hr as u32)
                    }
                },
            ),
            "Actual D3D12 GetDeviceRemovedReason result.",
        ));
        overview.push(row("Upscaler runtime", &gpu.upscaler, "Actual provider status. A requested settings value is separate from initialized or active rendering."));
        overview.push(row("Frame generation runtime", &gpu.frame_generation, "Actual generation provider status and fallback/error information; requested multiplier alone is not activity evidence."));
        overview.push(row(
            "Reflex runtime",
            &gpu.reflex,
            "Actual low-latency provider status.",
        ));
        overview.push(row(
        "HDR presentation",
        if larp_gpu::hdr::hdr_active() {
            "Active"
        } else {
            "Inactive"
        },
        "Actual swap-chain HDR state. Live HDR reconfiguration is not exposed by this interface.",
    ));
    }
    if wanted(Page::Performance) || wanted(Page::Memory) {
        let performance = &mut report.pages[Page::Performance as usize];
        if let Some(frame) = larp_gpu::overlay::perf::snapshot() {
            performance.push(row("Native frame interval", frame.mean_ms.map_or_else(|| "Collecting".into(), |ms| format!("{ms:.2} ms / {:.1} FPS", 1000.0 / ms.max(0.001))), "Host arrival interval of title frames, not isolated CPU execution or GPU timestamp time. Medium/hidden sampler: up to the last second; compact HUD: up to 120 recent frames."));
            performance.push(row("Frame sample age", format!("{} ms", frame.age_ms), "If the title stalls, frame metrics become stale. Background diagnostic sampling can continue."));
            performance.push(row("Presented FPS · includes generated frames", frame.presented_fps.map_or_else(|| "Unavailable".into(), |fps| format!("{fps:.1} FPS")), "Measured swap-chain present count over the sample window. Includes native and generated pictures; not simulation FPS. Streamline-owned presents are not observable here and remain unavailable."));
            if let Some([one, tenth, worst]) = frame.lows_ms {
                performance.push(row("Slowest 1% mean", format!("{one:.2} ms"), "Mean of the slowest 1% of retained title-frame intervals. Up to 60 seconds or 16,384 frames. This is not P99."));
                performance.push(row(
                    "Slowest 0.1% mean",
                    format!("{tenth:.2} ms"),
                    "Mean of the slowest 0.1%; not P99.9.",
                ));
                performance.push(row(
                    "Longest retained frame",
                    format!("{worst:.2} ms"),
                    "Maximum retained native frame interval.",
                ));
            }
            report.history = frame.history;
        } else {
            performance.push(row("Native frame history", "Collecting", "History uses the existing F9 sampler. It becomes available after title frames are presented."));
        }
        performance.push(row(
            "Process private commit",
            mib(gpu.private_committed_bytes),
            "Private committed virtual memory. This is not resident physical RAM.",
        ));
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: current process pseudo handle and a correctly sized output structure.
        if unsafe {
            K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut memory).cast(), memory.cb)
        } != 0
        {
            performance.push(row(
                "Process working set",
                mib(memory.WorkingSetSize as u64),
                "Resident process pages including shared pages. Not private commit.",
            ));
        }
        if let Some([card, shared]) = gpu.memory {
            performance.push(row(
                "Dedicated GPU memory",
                format!("{} / {}", mib(card[1]), mib(card[0])),
                "DXGI process usage / current budget; budget is not total physical VRAM.",
            ));
            performance.push(row(
                "Shared GPU memory",
                format!("{} / {}", mib(shared[1]), mib(shared[0])),
                "DXGI non-local process usage / budget.",
            ));
        }
        performance.push(row("CPU/GPU execution time", "Unavailable", "No isolated per-frame CPU/GPU duration is retained by this provider. Native arrival intervals are shown separately."));

        report.pages[Page::Memory as usize] = performance
            .iter()
            .filter(|r| r.label.contains("memory") || r.label.starts_with("Process"))
            .cloned()
            .collect();
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut physical = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: a correctly sized, writable system-memory query structure.
        if unsafe { GlobalMemoryStatusEx(&raw mut physical) } != 0 {
            report.pages[Page::Memory as usize].push(row("System physical RAM", format!("{} available / {} total", mib(physical.ullAvailPhys), mib(physical.ullTotalPhys)), "Actual Windows physical-memory availability; includes all processes, distinct from this process's working set and private commit."));
        }
        report.pages[Page::Memory as usize].push(row(
        "Retained shader containers / DXIL",
        format!(
            "{} / {}",
            mib(gpu.shaders_kept[1]),
            mib(gpu.shaders_kept[3])
        ),
        "Accounted in-memory shader bytes. This is not on-disk cache size or texture residency.",
    ));
        report.pages[Page::Memory as usize].push(row(
            "Shader cache lookups",
            format!(
                "{} hits / {} misses",
                gpu.shader_cache.0, gpu.shader_cache.1
            ),
            "Actual cumulative lookup counters; inspection does not scan disk caches.",
        ));
    }
    if wanted(Page::Shaders) {
        let shaders = &mut report.pages[Page::Shaders as usize];
        let [containers, bytes, translated, dxil] = gpu.shaders_kept;
        shaders.push(row(
            "Retained shaders",
            format!("{containers} / {translated} translated"),
            format!(
                "Container bytes: {}; retained DXIL: {}. Counters are cumulative retained objects.",
                mib(bytes),
                mib(dxil)
            ),
        ));
        shaders.push(row(
            "Translation cache",
            format!(
                "{} hits / {} misses",
                gpu.shader_cache.0, gpu.shader_cache.1
            ),
            "Cumulative cache lookups. Inspection does not read or decompress cache entries.",
        ));
        match larp_gpu::inspection::shaders() {
            None => shaders.push(row(
                "Shader table",
                "Busy",
                "Provider lock was busy; no wait or forced compilation.",
            )),
            Some(table) => {
                shaders.push(row("Sample coverage", format!("{} / {}", table.records.len(), table.total), "Bounded sample of at most 128 retained shaders. Search filters this sample, not the entire cache."));
                for shader in table.records {
                    let state = match shader.translated {
                        Some(true) => "translated",
                        Some(false) => "failed",
                        None => "not completed",
                    };
                    shaders.push(row(format!("{} {}", shader.stage, shader.hash), state, format!("Container: {} bytes. DXIL: {}. Replacement: {}. Per-shader duration and cache-publication state are not retained.", shader.container_bytes, shader.dxil_bytes.map_or_else(|| "unavailable".into(), |b| format!("{b} bytes")), shader.replacement.map_or("unknown", |r| if r { "yes" } else { "no" }))));
                }
            }
        }
    }
    if wanted(Page::Pipelines) {
        let pipelines = &mut report.pages[Page::Pipelines as usize];
        let [made, loaded, active, pending] = gpu.pipelines;
        pipelines.push(row(
            "Driver-created PSOs",
            made.to_string(),
            "Cumulative driver compilation count.",
        ));
        pipelines.push(row(
            "Blob-loaded PSOs",
            loaded.to_string(),
            "Cumulative pipeline library/blob load count; not proof each object remains resident.",
        ));
        pipelines.push(row(
            "Active / pending",
            format!("{active} / {pending}"),
            "Pending includes active workers. Counts are sampled independently.",
        ));
        match larp_gpu::inspection::pipelines() {
            None => pipelines.push(row(
                "Pipeline table",
                "Busy",
                "No wait for table locks or pending PSOs.",
            )),
            Some(table) => {
                pipelines.push(row("Sample coverage", format!("{} / {}", table.records.len(), table.total), "At most 128 shared retained entries. Search by key, graphics/compute, queued, active, ready, failed, requested or prewarmed."));
                for pipeline in table.records {
                    pipelines.push(row(format!("{} {}", pipeline.kind, pipeline.key), pipeline.state, format!("Key: {}. Asked by draw/dispatch: {}. Prewarmed and released: {}. No PSO is forced to complete by this view.", pipeline.key, pipeline.requested, pipeline.prewarmed)));
                }
            }
        }
    }
    if wanted(Page::Resources) || wanted(Page::Memory) {
        let mut resources = Vec::new();
        for pool in gpu.pools {
            let pool_row = row(
                pool.name,
                mib(pool.card_bytes),
                format!(
                    "Accounted card allocation: {}. Accounted system allocation: {}. Pool attribution can be incomplete; this is not an individual resource/residency registry.",
                    mib(pool.card_bytes),
                    mib(pool.system_bytes)
                ),
            );
            report.pages[Page::Memory as usize].push(pool_row.clone());
            resources.push(pool_row);
        }
        report.pages[Page::Resources as usize] = resources;
    }
    if wanted(Page::Streaming) {
        let [staged, running, waiting] = crate::modules::dstorage::memory_profile();
        report.pages[Page::Streaming as usize] = vec![
            row(
                "DirectStorage running",
                running.to_string(),
                "Existing scheduler's active read requests. Inspection never starts the scheduler.",
            ),
            row(
                "DirectStorage waiting",
                waiting.to_string(),
                "Existing scheduler's queued reads; sampled with running/staging under its existing lock on the inspection worker.",
            ),
            row(
                "Staging reservation",
                mib(staged),
                "Reserved staging bytes, not upload throughput or decoded-texture residency.",
            ),
            row(
                "Decode phase timing",
                if cfg!(feature = "diagnostics") {
                    "Diagnostics log"
                } else {
                    "Unavailable in release"
                },
                "Detailed BCPack/inflate phase timing uses the existing diagnostic log. Worker thread-time totals are not elapsed wall time.",
            ),
        ];
    }
    if wanted(Page::Events) {
        let events = &mut report.pages[Page::Events as usize];
        events.push(row("Event retention", format!("Newest {}", larp_core::events::CAPACITY), format!("Info, warning and error events, bounded text; {} events skipped while the provider was busy. Search by severity or subsystem.", larp_core::events::dropped())));
        match larp_core::events::snapshot() {
            None => events.push(row(
                "Event provider",
                "Busy",
                "Refresh after the provider is available.",
            )),
            Some(records) => {
                for event in records {
                    let seconds = event
                        .at
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    events.push(row(
                        format!("{} {}", event.level, event.target),
                        &event.text,
                        format!(
                            "Unix timestamp {seconds}. {} {}: {}",
                            event.level, event.target, event.text
                        ),
                    ));
                }
            }
        }
    }
    report
}

pub(super) fn matches(row: &Readout, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query = query.to_ascii_lowercase();
    row.label.to_ascii_lowercase().contains(&query)
        || row.value.to_ascii_lowercase().contains(&query)
        || row.detail.to_ascii_lowercase().contains(&query)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_search_matches_severity_subsystem_and_state() {
        let row = row("WARN pipeline::make", "queued", "key 123abc");
        for query in ["warn", "PIPELINE", "queued", "123abc", ""] {
            assert!(matches(&row, query));
        }
        assert!(!matches(&row, "ready"));
    }

    #[test]
    fn memory_inspection_never_walks_invisible_shader_pipeline_or_event_tables() {
        let report = collect_visible(1 << Page::Memory as usize);
        assert!(!report.pages[Page::Memory as usize].is_empty());
        for page in [
            Page::Shaders,
            Page::Pipelines,
            Page::Events,
            Page::Streaming,
            Page::Overview,
        ] {
            assert!(report.pages[page as usize].is_empty());
        }
    }
}
