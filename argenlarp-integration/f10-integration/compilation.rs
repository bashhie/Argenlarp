//! Read-only compiler snapshots. No queue locks, device creation or compilation.
use super::{Band, Panel, Row, Span, Tone};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub submitted: u64,
    pub completed: u64,
    pub pending: u64,
    pub active: u64,
    pub compiled: u64,
    pub cached: u64,
    pub failed: u64,
    pub shader_hits: u64,
    pub shader_misses: u64,
    pub waiting_for_input: bool,
    pub render_wait: bool,
    pub enumerated: bool,
    pub stopping: bool,
}

/// Multi-writer publication without a compiler/render-thread mutex. Readers
/// skip a racing sample instead of spinning or publishing torn job counts.
#[derive(Default)]
pub(crate) struct Telemetry {
    writers: AtomicU64,
    revision: AtomicU64,
    submitted: AtomicU64,
    pending: AtomicU64,
    active: AtomicU64,
    completed: AtomicU64,
    failed: AtomicU64,
}
pub(crate) static TELEMETRY: std::sync::LazyLock<Telemetry> =
    std::sync::LazyLock::new(Telemetry::default);
pub(crate) static PROGRESS_THREAD: std::sync::OnceLock<std::thread::Thread> =
    std::sync::OnceLock::new();
pub(crate) fn wake_progress() {
    if let Some(thread) = PROGRESS_THREAD.get() {
        thread.unpark();
    }
}
impl Telemetry {
    fn update(&self, change: impl FnOnce()) {
        self.writers.fetch_add(1, SeqCst);
        change();
        self.revision.fetch_add(1, SeqCst);
        self.writers.fetch_sub(1, SeqCst);
    }
    pub(crate) fn queued(&self) {
        self.update(|| {
            self.submitted.fetch_add(1, SeqCst);
            if self.pending.fetch_add(1, SeqCst) == 0 {
                wake_progress();
            }
        });
    }
    pub(crate) fn attempt(&self) -> Attempt<'_> {
        self.update(|| {
            self.active.fetch_add(1, SeqCst);
        });
        Attempt {
            telemetry: self,
            failed: false,
        }
    }
    fn read(&self) -> Option<Snapshot> {
        let revision = self.revision.load(SeqCst);
        if self.writers.load(SeqCst) != 0 {
            return None;
        }
        let sample = Snapshot {
            submitted: self.submitted.load(SeqCst),
            pending: self.pending.load(SeqCst),
            active: self.active.load(SeqCst),
            completed: self.completed.load(SeqCst),
            failed: self.failed.load(SeqCst),
            ..Snapshot::default()
        };
        (self.writers.load(SeqCst) == 0 && revision == self.revision.load(SeqCst)).then_some(sample)
    }
}
pub(crate) struct Attempt<'a> {
    telemetry: &'a Telemetry,
    pub failed: bool,
}
impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        let t = self.telemetry;
        t.update(|| {
            t.active.fetch_sub(1, SeqCst);
            t.pending.fetch_sub(1, SeqCst);
            if self.failed || std::thread::panicking() {
                &t.failed
            } else {
                &t.completed
            }
            .fetch_add(1, SeqCst);
        });
    }
}

pub fn snapshot() -> Option<Snapshot> {
    let flags = crate::pipeline::compilation_observation();
    let mut sample = TELEMETRY.read()?;
    let [compiled, cached, _, _] = crate::pipeline::host_counts();
    let (shader_hits, shader_misses) = crate::shader_cache::stats();
    if flags != crate::pipeline::compilation_observation() {
        return None;
    }
    (
        sample.waiting_for_input,
        sample.render_wait,
        sample.enumerated,
    ) = flags;
    sample.compiled = compiled;
    sample.cached = cached;
    sample.shader_hits = shader_hits;
    sample.shader_misses = shader_misses;
    sample.stopping = super::ui_ending();
    Some(sample)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Unavailable,
    Starting,
    Idle,
    Queued,
    Compiling,
    Completed,
    Failed,
    Stopping,
}
#[derive(Debug)]
pub struct Batch {
    pub phase: Phase,
    pub start: u64,
    pub failures: u64,
    pub done: u64,
    pub total: Option<u64>,
    pub revision: u64,
    pub changed: Instant,
    observed_completed: u64,
    observed_failed: u64,
}
impl Batch {
    pub fn new(now: Instant) -> Self {
        Self {
            phase: Phase::Unavailable,
            start: 0,
            failures: 0,
            done: 0,
            total: None,
            revision: 0,
            changed: now,
            observed_completed: 0,
            observed_failed: 0,
        }
    }
    pub fn update(&mut self, s: Snapshot, now: Instant) {
        let active = s.pending > 0;
        if active && !matches!(self.phase, Phase::Queued | Phase::Compiling) {
            self.start = self.observed_completed;
            self.failures = self.observed_failed;
            self.revision += 1;
        }
        self.done = s.completed.saturating_sub(self.start);
        // The producer can still enumerate new work. Never call this an exact game percentage.
        self.total = s.enumerated.then_some(
            self.done
                .saturating_add(s.failed.saturating_sub(self.failures))
                .saturating_add(s.pending),
        );
        let next = if s.stopping {
            Phase::Stopping
        } else if s.waiting_for_input && !s.enumerated && !active {
            Phase::Starting
        } else if active {
            if s.active > 0 {
                Phase::Compiling
            } else {
                Phase::Queued
            }
        } else if s.failed > self.failures {
            Phase::Failed
        } else if self.done > 0 {
            Phase::Completed
        } else {
            Phase::Idle
        };
        if next != self.phase {
            self.phase = next;
            self.changed = now;
        }
        self.observed_completed = s.completed;
        self.observed_failed = s.failed;
    }
    pub fn banner(&self, now: Instant) -> bool {
        matches!(
            self.phase,
            Phase::Starting | Phase::Compiling | Phase::Queued
        ) || matches!(self.phase, Phase::Completed | Phase::Failed)
            && now.saturating_duration_since(self.changed) < Duration::from_secs(2)
    }
}
pub fn row(label: &str, value: impl Into<String>, tone: Tone) -> Row {
    let value = value.into();
    Row {
        band: Band::Plain,
        spans: vec![
            Span {
                column: 0,
                text: label.into(),
                tone: Tone::Dim,
            },
            Span {
                column: 42u16.saturating_sub(value.chars().count() as u16),
                text: value,
                tone,
            },
        ],
    }
}
pub fn panel(batch: &Batch, s: Snapshot, phase: f32) -> Panel {
    let moving = matches!(
        batch.phase,
        Phase::Starting | Phase::Queued | Phase::Compiling
    );
    let progress = batch
        .total
        .filter(|&n| n > 0)
        .map(|n| (batch.done as f32 / n as f32).clamp(0.0, 1.0));
    VISUAL.store(
        if moving {
            progress.map_or(1, |p| 2 + ((p * 65535.0).round() as u64))
        } else {
            0
        },
        SeqCst,
    );
    let status = match batch.phase {
        Phase::Queued => "QUEUED",
        Phase::Starting => "STARTING",
        Phase::Compiling => "COMPILING",
        Phase::Completed => "COMPLETE",
        Phase::Failed => "FAILED",
        Phase::Idle => "IDLE",
        Phase::Unavailable => "UNAVAILABLE",
        Phase::Stopping => "STOPPING",
    };
    let mut rows = vec![
        Row {
            band: Band::Title,
            spans: vec![Span {
                column: 0,
                text: "ARGENLARP  /  PIPELINES".into(),
                tone: Tone::Heading,
            }],
        },
        row(
            "Compiler",
            status,
            if s.failed > batch.failures {
                Tone::Fixed
            } else {
                Tone::Value
            },
        ),
        row("Completed", batch.done.to_string(), Tone::Text),
        row(
            "Pending / active",
            format!("{} / {}", s.pending, s.active),
            Tone::Text,
        ),
    ];
    let parts = match batch.total.filter(|n| *n > 0) {
        Some(total) => vec![(
            ((batch.done as u128 * u16::MAX as u128) / total as u128).min(u16::MAX as u128) as u16,
            super::accent_rgb(),
        )],
        None => vec![
            (
                (phase.clamp(0.0, 1.0) * (u16::MAX - 8000) as f32) as u16,
                super::free_rgb(),
            ),
            (8000, super::accent_rgb()),
        ],
    };
    rows.push(Row {
        band: Band::Meter {
            parts,
            mark: None,
            thick: 4,
        },
        spans: vec![],
    });
    rows.push(row(
        if batch.total.is_some() {
            "Scope"
        } else {
            "Discovering work"
        },
        if batch.total.is_some() {
            "Current queued batch"
        } else {
            "Total unknown"
        },
        Tone::Dim,
    ));
    rows.push(row(
        "Runtime",
        if s.waiting_for_input {
            "Waiting at menu"
        } else if s.render_wait {
            "Waiting for render phases"
        } else {
            "Running"
        },
        Tone::Text,
    ));
    if s.failed > batch.failures {
        rows.push(row(
            "Failed attempts",
            (s.failed - batch.failures).to_string(),
            Tone::Fixed,
        ));
    }
    Panel { columns: 42, rows }
}
static VISUAL: AtomicU64 = AtomicU64::new(0);
/// Sampled by the actual present/copy path; elapsed wall time, independent of FPS.
pub(crate) fn animation() -> Option<(f32, Option<f32>)> {
    let visual = VISUAL.load(SeqCst);
    static REDUCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if visual == 0 || *REDUCED.get_or_init(super::argenlarp::motion::reduced) {
        return None;
    }
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let phase = (START.get_or_init(Instant::now).elapsed().as_secs_f32() / 1.4).fract();
    Some((
        phase,
        if visual == 1 {
            None
        } else {
            Some((visual - 2) as f32 / 65535.0)
        },
    ))
}
static TRANSITION: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
pub(crate) fn state_transition(state: &str) {
    *TRANSITION.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((Instant::now(), state == "COMPLETE"));
}
pub(crate) fn completion() -> Option<f32> {
    let transition = TRANSITION.lock().unwrap_or_else(|e| e.into_inner());
    let &(at, finished) = transition.as_ref()?;
    if !finished {
        return None;
    }
    Some((at.elapsed().as_secs_f32() / 0.25).min(1.0))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dynamic_batches_errors_and_unknown_totals_are_honest() {
        let now = Instant::now();
        let mut b = Batch::new(now);
        let mut s = Snapshot::default();
        b.update(s, now);
        assert_eq!(b.phase, Phase::Idle);
        assert!(!b.banner(now));
        s.pending = 4;
        b.update(s, now);
        assert_eq!(b.phase, Phase::Queued);
        assert_eq!(b.total, None);
        s.active = 2;
        s.completed = 2;
        s.pending = 7;
        s.enumerated = true;
        b.update(s, now);
        assert_eq!(b.total, Some(9));
        assert_eq!(b.phase, Phase::Compiling);
        s.pending = 0;
        s.active = 0;
        s.completed = 9;
        b.update(s, now);
        assert_eq!(b.phase, Phase::Completed);
        assert!(!b.banner(now + Duration::from_secs(3)));
        s.pending = 3;
        b.update(s, now);
        assert_eq!(b.done, 0);
        assert_eq!(b.revision, 2);
        s.pending = 0;
        s.failed = 1;
        s.completed = 12;
        b.update(s, now);
        assert_eq!(b.phase, Phase::Failed);
    }
    #[test]
    fn concurrent_runtime_events_never_publish_torn_job_counts() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let telemetry = Arc::new(Telemetry::default());
        let done = Arc::new(AtomicBool::new(false));
        let reader = {
            let telemetry = telemetry.clone();
            let done = done.clone();
            std::thread::spawn(move || {
                let mut accepted = 0;
                while !done.load(Ordering::Acquire) {
                    if let Some(s) = telemetry.read() {
                        assert_eq!(s.submitted, s.pending + s.completed + s.failed);
                        assert!(s.active <= s.pending);
                        accepted += 1;
                    }
                }
                accepted
            })
        };
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for i in 0..1000 {
                        telemetry.queued();
                        let mut attempt = telemetry.attempt();
                        attempt.failed = i % 7 == 0;
                        std::hint::black_box(&attempt);
                    }
                });
            }
        });
        done.store(true, Ordering::Release);
        let accepted = reader.join().unwrap();
        let s = telemetry.read().unwrap();
        assert_eq!(s.submitted, 8000);
        assert_eq!(s.pending, 0);
        assert_eq!(s.active, 0);
        assert_eq!(s.completed + s.failed, 8000);
        println!("coherent telemetry: 8000 jobs, {accepted} accepted concurrent snapshots");
    }
    #[test]
    fn starting_fast_completion_shutdown_and_unknown_total_states() {
        let now = Instant::now();
        let mut b = Batch::new(now);
        let mut s = Snapshot {
            waiting_for_input: true,
            ..Snapshot::default()
        };
        b.update(s, now);
        assert_eq!(b.phase, Phase::Starting);
        assert!(b.banner(now));
        s.pending = 1;
        s.active = 1;
        b.update(s, now);
        assert_eq!(b.phase, Phase::Compiling);
        assert!(b.total.is_none());
        let p = panel(&b, s, 1.0);
        assert!(
            p.rows
                .iter()
                .flat_map(|r| &r.spans)
                .any(|s| s.text == "Total unknown")
        );
        assert!(
            !p.rows
                .iter()
                .flat_map(|r| &r.spans)
                .any(|s| s.text.contains('%'))
        );
        s.stopping = true;
        b.update(s, now);
        assert_eq!(b.phase, Phase::Stopping);
        assert!(!b.banner(now));
        // A whole job can finish between two telemetry samples.
        let mut b = Batch::new(now);
        b.update(Snapshot::default(), now);
        b.update(
            Snapshot {
                completed: 1,
                ..Snapshot::default()
            },
            now,
        );
        assert_eq!(b.phase, Phase::Completed);
        assert_eq!(b.done, 1);
    }
}
