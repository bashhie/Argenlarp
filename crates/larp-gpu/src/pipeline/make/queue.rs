//! Compact FIFO lanes with generation-checked tickets. Normal work remains a
//! contiguous push/pop path; promotion and an urgent bump add at most two
//! tickets per pipeline. Claims compact dead tickets amortized over removals.
//! All state changes and ticket checks happen under the existing QUEUE lock.

use super::{Arc, MAKING, NOT_QUEUED, Ordering, Pending, QUEUED, REQUESTED};
use std::collections::VecDeque;

const REQUEST: usize = 0;
const COMPUTE: usize = 1;
const GRAPHICS: usize = 2;
const STALE_SLACK: usize = 64;

struct Ticket {
    pipeline: Arc<Pending>,
    epoch: u64,
}
impl Ticket {
    fn new(pipeline: &Arc<Pending>) -> Self {
        Self {
            pipeline: pipeline.clone(),
            epoch: pipeline.queue_epoch.load(Ordering::Relaxed),
        }
    }
    fn live(&self, priority: u8) -> bool {
        self.pipeline.queue_state.load(Ordering::Relaxed) == priority
            && self.pipeline.queue_epoch.load(Ordering::Relaxed) == self.epoch
    }
}

pub(super) struct Queue {
    lanes: [VecDeque<Ticket>; 3],
    live: [usize; 3],
}
impl Queue {
    pub(super) const fn new() -> Self {
        Self {
            lanes: [VecDeque::new(), VecDeque::new(), VecDeque::new()],
            live: [0; 3],
        }
    }

    fn lane(p: &Pending, priority: u8) -> usize {
        if priority == REQUESTED {
            REQUEST
        } else if p.computes() {
            COMPUTE
        } else {
            GRAPHICS
        }
    }

    fn compact(&mut self, lane: usize) {
        let live = self.live[lane];
        let queue = &mut self.lanes[lane];
        // A promoted/bumped request legitimately has two tickets. A factor of
        // four leaves room for those while making scans geometrically spaced
        // as work drains; scanning at twice live would recur every 64 pops.
        if queue.len() > live.saturating_mul(4).saturating_add(STALE_SLACK) {
            let priority = if lane == REQUEST { REQUESTED } else { QUEUED };
            queue.retain(|t| t.live(priority));
        }
        if live == 0 && queue.capacity() > 4096 {
            queue.clear();
            queue.shrink_to(STALE_SLACK);
        }
    }

    pub(super) fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        if prev == NOT_QUEUED {
            let epoch = p
                .queue_epoch
                .load(Ordering::Relaxed)
                .checked_add(1)
                .expect("pipeline scheduler generation exhausted");
            p.queue_epoch.store(epoch, Ordering::Relaxed);
            p.queue_bumped.store(false, Ordering::Relaxed);
            if crate::performance::enabled() {
                p.profile_queued_ns.store(
                    crate::performance::now_ns().saturating_add(1),
                    Ordering::Relaxed,
                );
            }
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        let lane = Self::lane(p, priority);
        self.lanes[lane].push_back(Ticket::new(p));
        self.live[lane] += 1;
        if prev != NOT_QUEUED {
            let old = Self::lane(p, prev);
            self.live[old] -= 1;
            self.compact(old);
        }
        Some(prev == NOT_QUEUED)
    }

    /// One urgent token per generation prevents repeated waits from growing
    /// the queue indefinitely. Repeated bumps leave the urgent order intact.
    pub(super) fn bump(&mut self, p: &Arc<Pending>) {
        if p.queue_state.load(Ordering::Relaxed) == REQUESTED
            && !p.queue_bumped.load(Ordering::Relaxed)
        {
            p.queue_bumped.store(true, Ordering::Relaxed);
            self.lanes[REQUEST].push_front(Ticket::new(p));
        }
    }

    pub(super) fn claim(&mut self, p: &Pending) -> bool {
        let priority = p.queue_state.load(Ordering::Relaxed);
        if !matches!(priority, QUEUED | REQUESTED) {
            return false;
        }
        p.queue_state.store(MAKING, Ordering::Relaxed);
        // A departing warmup worker may still hold its Making guard.
        p.maker.store(0, Ordering::Release);
        let lane = Self::lane(p, priority);
        self.live[lane] -= 1;
        self.compact(lane);
        super::profile_claim(p);
        true
    }

    fn pop_lane(&mut self, lane: usize, worker: usize) -> Option<Arc<Pending>> {
        let priority = if lane == REQUEST { REQUESTED } else { QUEUED };
        while let Some(ticket) = self.lanes[lane].pop_front() {
            if !ticket.live(priority) {
                continue;
            }
            let p = ticket.pipeline;
            p.queue_state.store(MAKING, Ordering::Relaxed);
            p.maker.store(super::worker_id(worker), Ordering::Release);
            self.live[lane] -= 1;
            self.compact(lane);
            super::profile_claim(&p);
            return Some(p);
        }
        None
    }

    pub(super) fn pop_requested(&mut self, worker: usize) -> Option<Arc<Pending>> {
        self.pop_lane(REQUEST, worker)
    }
    pub(super) fn pop(&mut self, worker: usize) -> Option<Arc<Pending>> {
        self.pop_requested(worker)
            .or_else(|| self.pop_lane(COMPUTE, worker))
            .or_else(|| self.pop_lane(GRAPHICS, worker))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{drained, pending};
    use super::*;

    #[test]
    fn thousands_of_bumps_cannot_grow_past_two_requested_tickets() {
        let mut q = Queue::new();
        let a = pending("compute", "a");
        let b = pending("pixel", "b");
        q.push(&a, QUEUED);
        q.push(&b, REQUESTED);
        q.push(&a, REQUESTED);
        for _ in 0..10_000 {
            q.bump(&a);
            q.bump(&b);
        }
        assert_eq!(q.lanes[REQUEST].len(), 4);
        assert_eq!(q.live[REQUEST], 2);
        assert_eq!(drained(&mut q), ["b", "a"]);
        assert_eq!(Arc::strong_count(&a), 1);
    }

    #[test]
    fn old_generation_cannot_claim_a_requeued_pipeline_ahead_of_fifo_work() {
        let mut q = Queue::new();
        let a = pending("pixel", "a");
        let b = pending("pixel", "b");
        q.push(&a, QUEUED);
        assert!(q.claim(&a));
        a.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        q.push(&b, QUEUED);
        q.push(&a, QUEUED);
        assert_eq!(drained(&mut q), ["b", "a"]);
    }

    #[test]
    fn foreground_claims_compact_abandoned_tickets_and_return_loading_peak_storage() {
        let mut q = Queue::new();
        let ps: Vec<_> = (0..8192)
            .map(|i| pending("compute", &i.to_string()))
            .collect();
        for p in &ps {
            q.push(p, QUEUED);
        }
        for p in &ps {
            assert!(q.claim(p));
            assert!(!q.claim(p));
        }
        assert!(q.lanes[COMPUTE].len() <= STALE_SLACK);
        assert!(q.lanes[COMPUTE].capacity() <= 4096);
        assert_eq!(q.live, [0; 3]);
        assert!(q.pop(0).is_none());
    }

    #[test]
    fn pressure_only_pops_requested_work_and_keeps_background_fifo() {
        let mut q = Queue::new();
        let a = pending("compute", "background");
        let b = pending("pixel", "requested");
        q.push(&a, QUEUED);
        assert!(q.pop_requested(3).is_none());
        q.push(&b, REQUESTED);
        assert!(Arc::ptr_eq(&q.pop_requested(3).unwrap(), &b));
        assert_eq!(b.maker.load(Ordering::Acquire), 4);
        assert_eq!(drained(&mut q), ["background"]);
    }

    #[test]
    fn concurrent_workers_and_foreground_claim_exactly_one_owner() {
        let p = pending("compute", "concurrent");
        let q = std::sync::Mutex::new(Queue::new());
        q.lock().unwrap().push(&p, QUEUED);
        let start = std::sync::Barrier::new(16);
        let claims = std::thread::scope(|scope| {
            let ts: Vec<_> = (0..16)
                .map(|worker| {
                    let (p, q, start) = (&p, &q, &start);
                    scope.spawn(move || {
                        start.wait();
                        let mut q = q.lock().unwrap();
                        if worker & 1 == 0 {
                            usize::from(q.claim(p))
                        } else {
                            usize::from(q.pop(worker).is_some())
                        }
                    })
                })
                .collect();
            ts.into_iter().map(|t| t.join().unwrap()).sum::<usize>()
        });
        assert_eq!(claims, 1);
        assert_eq!(p.queue_state.load(Ordering::Relaxed), MAKING);
        assert!(q.lock().unwrap().pop(0).is_none());
    }

    #[test]
    fn foreground_successor_does_not_keep_a_departing_workers_priority_identity() {
        let mut q = Queue::new();
        let p = pending("pixel", "warmed");
        q.push(&p, QUEUED);
        q.pop(3).unwrap();
        assert_eq!(p.maker.load(Ordering::Acquire), 4);
        p.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        q.push(&p, REQUESTED);
        assert!(q.claim(&p));
        drop(super::super::Making::new(&p.maker, 4));
        assert_eq!(p.maker.load(Ordering::Acquire), 0);
    }
}
