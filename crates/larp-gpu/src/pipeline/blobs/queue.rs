//! Bounded blob publication, adapted from VODKA v0.5.2 `pipeline/blobs.rs`
//! (skuza-oss/vodka, 9ce1d887, GPL-3.0-or-later).
//!
//! A reservation travels with its job, so failed sends, dropped receivers and
//! writer unwinding all return capacity. No cache-map lock is held while waiting.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub(super) const MAX_BYTES: u64 = 256 << 20;
const MIN_BYTES: u64 = 16 << 20;
const MAX_ENTRIES: usize = 4096;

pub(super) fn cap(headroom: Option<u64>) -> u64 {
    headroom.map_or(MAX_BYTES, |bytes| (bytes / 8).clamp(MIN_BYTES, MAX_BYTES))
}

#[derive(Debug)]
pub(super) struct Budget {
    state: Mutex<State>,
    room: Condvar,
}

#[derive(Debug)]
struct State {
    bytes: u64,
    entries: usize,
}

impl Budget {
    pub(super) const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                bytes: 0,
                entries: 0,
            }),
            room: Condvar::new(),
        }
    }

    /// Oversized blobs go alone. Foreground callers pass zero patience and
    /// immediately keep rendering if the writers cannot keep up.
    pub(super) fn acquire(
        &self,
        len: u64,
        cap: u64,
        patience: Duration,
    ) -> Option<Reservation<'_>> {
        let began = Instant::now();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(next) = state.bytes.checked_add(len)
                && state.entries < MAX_ENTRIES
                && (state.entries == 0 || next <= cap)
            {
                state.bytes = next;
                state.entries += 1;
                return Some(Reservation { budget: self, len });
            }
            let left = patience.saturating_sub(began.elapsed());
            if left.is_zero() {
                return None;
            }
            state = self
                .room
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    pub(super) fn queued(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).bytes
    }

    /// The writer owns reservations through the end of each disk operation.
    /// Pair the wait with their account rather than polling an unrelated
    /// counter; a zero-byte job and a write failure both complete correctly.
    pub(super) fn wait_empty(&self, patience: Duration) -> bool {
        let began = Instant::now();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while state.entries != 0 {
            let left = patience.saturating_sub(began.elapsed());
            if left.is_zero() {
                return false;
            }
            state = self
                .room
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }
}

#[derive(Debug)]
pub(super) struct Reservation<'a> {
    budget: &'a Budget,
    len: u64,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut state = self.budget.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bytes -= self.len;
        state.entries -= 1;
        drop(state);
        self.budget.room.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier, mpsc};

    #[test]
    fn foreground_never_waits_and_oversized_blobs_go_alone() {
        let budget = Budget::new();
        let large = budget.acquire(500, 100, Duration::ZERO).unwrap();
        assert!(budget.acquire(1, 100, Duration::ZERO).is_none());
        assert_eq!(budget.queued(), 500);
        drop(large);
        assert!(budget.acquire(100, 100, Duration::ZERO).is_some());
        assert_eq!(budget.queued(), 0);
    }

    #[test]
    fn waiting_producer_resumes_when_the_writer_releases_room() {
        let budget = Budget::new();
        let first = budget.acquire(60, 100, Duration::ZERO).unwrap();
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            let budget = &budget;
            scope.spawn(move || {
                let reservation = budget.acquire(60, 100, Duration::from_secs(3)).unwrap();
                tx.send(budget.queued()).unwrap();
                drop(reservation);
            });
            assert!(rx.recv_timeout(Duration::from_millis(30)).is_err());
            drop(first);
            assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok(60));
        });
        assert_eq!(budget.queued(), 0);
    }

    #[test]
    fn failed_send_and_dropped_receiver_return_reservations() {
        let budget = Budget::new();
        let (tx, rx) = mpsc::channel();
        tx.send(budget.acquire(60, 100, Duration::ZERO).unwrap())
            .unwrap();
        assert_eq!(budget.queued(), 60);
        drop(rx);
        assert_eq!(budget.queued(), 0);
        let job = budget.acquire(70, 100, Duration::ZERO).unwrap();
        assert!(tx.send(job).is_err());
        assert_eq!(budget.queued(), 0);
    }

    #[test]
    fn concurrent_producers_remain_bounded() {
        let budget = Budget::new();
        let start = Arc::new(Barrier::new(8));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let (budget, start) = (&budget, start.clone());
                scope.spawn(move || {
                    start.wait();
                    for _ in 0..100 {
                        let job = budget.acquire(1024, 4096, Duration::from_secs(3)).unwrap();
                        assert!(budget.queued() <= 4096);
                        std::thread::yield_now();
                        drop(job);
                    }
                });
            }
        });
        assert_eq!(budget.queued(), 0);
    }

    #[test]
    fn timeout_and_arithmetic_overflow_do_not_consume_capacity() {
        let budget = Budget::new();
        let all = budget.acquire(u64::MAX, 100, Duration::ZERO).unwrap();
        assert!(
            budget
                .acquire(1, u64::MAX, Duration::from_millis(2))
                .is_none()
        );
        assert_eq!(budget.queued(), u64::MAX);
        drop(all);
        assert_eq!(budget.queued(), 0);
    }

    #[test]
    fn commit_headroom_adjusts_the_queue_bound() {
        assert_eq!(cap(None), MAX_BYTES);
        assert_eq!(cap(Some(0)), MIN_BYTES);
        assert_eq!(cap(Some(1 << 30)), 128 << 20);
        assert_eq!(cap(Some(64 << 30)), MAX_BYTES);
    }

    #[test]
    fn tiny_or_empty_blobs_cannot_create_an_unbounded_writer_backlog() {
        let budget = Budget::new();
        let jobs: Vec<_> = (0..MAX_ENTRIES)
            .map(|_| budget.acquire(0, 100, Duration::ZERO).unwrap())
            .collect();
        assert!(budget.acquire(0, 100, Duration::ZERO).is_none());
        assert_eq!(budget.queued(), 0);
        assert!(!budget.wait_empty(Duration::ZERO));
        drop(jobs);
        assert!(budget.wait_empty(Duration::ZERO));
    }

    #[test]
    fn empty_waiter_wakes_only_after_every_publication_releases_its_reservation() {
        let budget = Budget::new();
        let first = budget.acquire(20, 100, Duration::ZERO).unwrap();
        let last = budget.acquire(30, 100, Duration::ZERO).unwrap();
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            let budget = &budget;
            scope.spawn(move || tx.send(budget.wait_empty(Duration::from_secs(3))).unwrap());
            drop(first);
            assert!(rx.recv_timeout(Duration::from_millis(10)).is_err());
            drop(last);
            assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok(true));
        });
    }

    #[test]
    fn a_stalled_writer_preserves_the_flush_deadline_and_its_live_reservations() {
        let budget = Budget::new();
        let job = budget.acquire(10, 100, Duration::ZERO).unwrap();
        let began = Instant::now();
        assert!(!budget.wait_empty(Duration::from_millis(5)));
        assert!(began.elapsed() >= Duration::from_millis(5));
        assert!(began.elapsed() < Duration::from_secs(3));
        assert_eq!(budget.queued(), 10);
        drop(job);
        assert!(budget.wait_empty(Duration::ZERO));
    }
}
