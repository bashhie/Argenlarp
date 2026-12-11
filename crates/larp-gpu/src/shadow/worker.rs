//! Batched snapshot/merge work. One completion account per call, no second
//! boxed closure per job, and at most four jobs under each queue acquisition.

use std::any::Any;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, OnceLock};
use std::time::Instant;

pub(super) type Job = Box<dyn FnOnce() + Send>;
type Panic = Box<dyn Any + Send>;
const CLAIM: usize = 4;
const MAX_BATCHES: usize = 64;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Completion {
    left: AtomicUsize,
    failure: Mutex<Option<Panic>>,
    done: Condvar,
}

impl Completion {
    fn new(jobs: usize) -> Self {
        Self {
            left: AtomicUsize::new(jobs),
            failure: Mutex::new(None),
            done: Condvar::new(),
        }
    }

    fn failed(&self, panic: Panic) {
        lock(&self.failure).get_or_insert(panic);
    }

    fn finish(&self, count: usize) {
        if self.left.fetch_sub(count, AcqRel) == count {
            // Pair the predicate change with the waiter's mutex: the last
            // completion cannot notify between its predicate check and sleep.
            let _held = lock(&self.failure);
            self.done.notify_all();
        }
    }

    fn wait(&self) {
        let mut failure = lock(&self.failure);
        let _noted = crate::stall::doing(
            crate::stall::Doing::WideWait,
            self.left.load(Acquire) as u64,
        );
        while self.left.load(Acquire) != 0 {
            failure = self.done.wait(failure).unwrap_or_else(|e| e.into_inner());
        }
        let panic = failure.take();
        drop(failure);
        if let Some(panic) = panic {
            resume_unwind(panic);
        }
    }
}

struct Batch {
    id: u64,
    jobs: std::vec::IntoIter<Job>,
    completion: Arc<Completion>,
}

impl Drop for Batch {
    fn drop(&mut self) {
        let skipped = self.jobs.len();
        if skipped != 0 {
            self.jobs.by_ref().for_each(drop);
            self.completion.failed(Box::new(
                "the refresh queue closed before its batch was claimed",
            ));
            self.completion.finish(skipped);
        }
    }
}

struct Chunk {
    jobs: [Option<Job>; CLAIM],
    completion: Arc<Completion>,
}

impl Chunk {
    fn run(mut self) {
        let _zone = larp_tracy::zone!("refresh job batch");
        for slot in &mut self.jobs {
            if let Some(job) = slot.take() {
                if let Err(panic) = catch_unwind(AssertUnwindSafe(job)) {
                    self.completion.failed(panic);
                }
                self.completion.finish(1);
            }
        }
    }
}

impl Drop for Chunk {
    fn drop(&mut self) {
        let skipped = self.jobs.iter().filter(|j| j.is_some()).count();
        if skipped != 0 {
            for slot in &mut self.jobs {
                drop(slot.take());
            }
            self.completion
                .failed(Box::new("a claimed refresh batch was abandoned"));
            self.completion.finish(skipped);
        }
    }
}

#[derive(Default)]
struct Queue(VecDeque<Batch>);

impl Queue {
    fn take(&mut self, own: Option<u64>) -> Option<Chunk> {
        let at = match own {
            Some(id) => self.0.iter().position(|b| b.id == id)?,
            None => 0,
        };
        let mut batch = self.0.remove(at)?;
        let chunk = Chunk {
            jobs: std::array::from_fn(|_| batch.jobs.next()),
            completion: batch.completion.clone(),
        };
        if crate::performance::enabled() {
            COUNTS[7].fetch_add(1, Relaxed);
            COUNTS[8].fetch_add(
                chunk.jobs.iter().filter(|j| j.is_some()).count() as u64,
                Relaxed,
            );
        }
        if batch.jobs.len() != 0 {
            // Round robin at the claim boundary: a large merge cannot keep
            // every worker ahead of a newly submitted snapshot batch.
            self.0.push_back(batch);
        }
        Some(chunk)
    }
}

struct Workers {
    jobs: Mutex<Queue>,
    more: Condvar,
}

fn workers() -> &'static Workers {
    static WORKERS: OnceLock<Workers> = OnceLock::new();
    static STARTED: Once = Once::new();
    let workers = WORKERS.get_or_init(|| Workers {
        jobs: Mutex::default(),
        more: Condvar::new(),
    });
    STARTED.call_once(|| {
        let n = std::thread::available_parallelism().map_or(4, |n| n.get() / 4).clamp(2, 6);
        for i in 0..n {
            if let Err(error) = std::thread::Builder::new()
                .name(format!("larp-wide-{i}"))
                .spawn(move || {
                    crate::host::frame_thread();
                    loop {
                        let chunk = {
                            let mut jobs = lock(&workers.jobs);
                            let _noted = crate::stall::doing(crate::stall::Doing::Idle, 0);
                            loop {
                                if let Some(chunk) = jobs.take(None) {
                                    break chunk;
                                }
                                jobs = workers.more.wait(jobs).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        chunk.run();
                    }
                })
            {
                tracing::warn!(%error, "refresh worker not started; callers also execute their batches");
            }
        }
    });
    workers
}

thread_local! {
    static BEHIND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static COUNTS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

pub(crate) fn profile(sample: &mut crate::performance::Sample) {
    sample.set("refresh_work_claims", COUNTS[7].load(Relaxed));
    sample.set("refresh_claimed_jobs", COUNTS[8].load(Relaxed));
}

pub(crate) fn wide_behind() {
    BEHIND.set(true);
}

#[cfg(feature = "diagnostics")]
pub(crate) fn wide_stats() -> [u64; 7] {
    std::array::from_fn(|i| COUNTS[i].swap(0, Relaxed))
}

pub(crate) fn run(jobs: Vec<Job>) {
    let _zone = larp_tracy::zone!("refreshes spread over threads");
    if jobs.len() < 2 {
        for job in jobs {
            job();
        }
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let id = CALLS.fetch_add(1, Relaxed);
    let began = Instant::now();
    let workers = workers();
    let completion = Arc::new(Completion::new(jobs.len()));
    let mut queue = lock(&workers.jobs);
    if queue.0.len() >= MAX_BATCHES {
        drop(queue);
        for job in jobs {
            job();
        }
        return;
    }
    queue.0.push_back(Batch {
        id,
        jobs: jobs.into_iter(),
        completion: completion.clone(),
    });
    drop(queue);
    workers.more.notify_all();
    // Help only this call. The old caller drained unrelated batches after
    // its own jobs finished, extending submission latency without a dependency.
    loop {
        let chunk = lock(&workers.jobs).take(Some(id));
        let Some(chunk) = chunk else { break };
        chunk.run();
    }
    let ran = began.elapsed();
    completion.wait();
    let at = if BEHIND.get() { 3 } else { 0 };
    COUNTS[at].fetch_add(1, Relaxed);
    COUNTS[at + 1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    COUNTS[at + 2].fetch_add(
        began.elapsed().saturating_sub(ran).as_micros() as u64,
        Relaxed,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(id: u64, count: usize, into: &Arc<Mutex<Vec<u64>>>) -> Batch {
        let jobs = (0..count)
            .map(|_| {
                let into = into.clone();
                Box::new(move || lock(&into).push(id)) as Job
            })
            .collect::<Vec<_>>();
        Batch {
            id,
            jobs: jobs.into_iter(),
            completion: Arc::new(Completion::new(count)),
        }
    }

    #[test]
    fn workers_rotate_batches_and_callers_claim_only_their_own() {
        let into = Arc::new(Mutex::new(Vec::new()));
        let mut queue = Queue::default();
        queue.0.push_back(batch(1, CLAIM * 3, &into));
        queue.0.push_back(batch(2, CLAIM, &into));
        queue.take(None).unwrap().run();
        queue.take(None).unwrap().run();
        assert_eq!(&lock(&into)[CLAIM..], &[2; CLAIM]);
        assert!(queue.take(Some(2)).is_none());
        assert_eq!(queue.0.len(), 1);
        while let Some(chunk) = queue.take(Some(1)) {
            chunk.run();
        }
        assert_eq!(lock(&into).len(), CLAIM * 4);
    }

    #[test]
    fn a_panicking_job_is_reported_to_its_caller_without_stranding_the_batch() {
        let into = Arc::new(Mutex::new(Vec::new()));
        let mut b = batch(1, 9, &into);
        let mut jobs = std::mem::replace(&mut b.jobs, Vec::new().into_iter()).collect::<Vec<_>>();
        jobs[3] = Box::new(|| panic!("expected worker failure"));
        b.jobs = jobs.into_iter();
        let completion = b.completion.clone();
        let mut queue = Queue::default();
        queue.0.push_back(b);
        while let Some(chunk) = queue.take(None) {
            chunk.run();
        }
        assert_eq!(completion.left.load(Acquire), 0);
        assert_eq!(lock(&into).len(), 8);
        assert!(catch_unwind(AssertUnwindSafe(|| completion.wait())).is_err());
    }

    #[test]
    fn dropping_a_claim_reports_failure_and_releases_its_completion() {
        let into = Arc::new(Mutex::new(Vec::new()));
        let b = batch(1, CLAIM, &into);
        let completion = b.completion.clone();
        let mut queue = Queue::default();
        queue.0.push_back(b);
        drop(queue.take(None).unwrap());
        assert_eq!(completion.left.load(Acquire), 0);
        assert!(catch_unwind(AssertUnwindSafe(|| completion.wait())).is_err());
    }

    #[test]
    fn closing_a_queue_cancels_unclaimed_jobs_without_stranding_a_waiter() {
        let into = Arc::new(Mutex::new(Vec::new()));
        let b = batch(1, 12, &into);
        let completion = b.completion.clone();
        let mut queue = Queue::default();
        queue.0.push_back(b);
        let first = queue.take(None).unwrap();
        drop(queue);
        first.run();
        assert_eq!(completion.left.load(Acquire), 0);
        assert!(catch_unwind(AssertUnwindSafe(|| completion.wait())).is_err());
        assert_eq!(lock(&into).len(), CLAIM);
    }

    #[test]
    fn concurrent_callers_execute_every_job_once_and_observe_all_writes() {
        let counts = Arc::new((0..1024).map(|_| AtomicUsize::new(0)).collect::<Vec<_>>());
        std::thread::scope(|s| {
            for caller in 0..8 {
                let counts = counts.clone();
                s.spawn(move || {
                    run((0..128)
                        .map(|i| {
                            let counts = counts.clone();
                            Box::new(move || {
                                counts[caller * 128 + i].fetch_add(1, Relaxed);
                            }) as Job
                        })
                        .collect());
                    assert!(
                        counts[caller * 128..(caller + 1) * 128]
                            .iter()
                            .all(|c| c.load(Relaxed) == 1)
                    );
                });
            }
        });
        assert!(counts.iter().all(|c| c.load(Relaxed) == 1));
    }

    #[test]
    fn the_final_completion_wakes_a_blocking_waiter() {
        let completion = Arc::new(Completion::new(2));
        std::thread::scope(|s| {
            let waiting = completion.clone();
            let waiter = s.spawn(move || waiting.wait());
            completion.finish(1);
            assert_eq!(completion.left.load(Acquire), 1);
            completion.finish(1);
            waiter.join().unwrap();
        });
    }
}
