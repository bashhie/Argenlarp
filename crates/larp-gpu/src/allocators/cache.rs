//! Idle command allocator cache. Only unleased, reset allocators enter here;
//! the cache never decides whether GPU work has finished. Recently returned
//! allocators are taken first, keeping a small working set hot while older
//! command storage expires. Values extracted by trim are destroyed by its caller.

const IDLE_MS: u64 = 5_000;
const PRESSURE_IDLE_MS: u64 = 250;

struct Entry<T> {
    value: T,
    returned: u64,
}

pub(super) struct Cache<T> {
    kinds: [Vec<Entry<T>>; 2],
}
impl<T> Cache<T> {
    pub(super) const fn new() -> Self {
        Self {
            kinds: [Vec::new(), Vec::new()],
        }
    }

    pub(super) fn put(&mut self, kind: usize, value: T, returned: u64) {
        self.kinds[kind].push(Entry { value, returned });
    }

    pub(super) fn take(&mut self, kind: usize) -> Option<T> {
        self.kinds[kind].pop().map(|e| e.value)
    }

    pub(super) fn len(&self) -> usize {
        self.kinds.iter().map(Vec::len).sum()
    }

    pub(super) fn trim(&mut self, now: u64, pressure: bool) -> Vec<T> {
        let age = if pressure { PRESSURE_IDLE_MS } else { IDLE_MS };
        let mut released = Vec::new();
        for kind in &mut self.kinds {
            // Preserve LIFO reuse order. No timestamp order is assumed: a
            // returning thread may be preempted before it takes the cache lock.
            released.extend(
                kind.extract_if(.., |e| now.saturating_sub(e.returned) >= age)
                    .map(|e| e.value),
            );
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn pressure_keeps_recent_working_set_and_normal_expiration_releases_load_peaks() {
        let mut c = Cache::new();
        for i in 0..128 {
            c.put(i % 2, i, 10);
        }
        c.put(0, 900, 4900);
        assert!(c.trim(4999, false).is_empty());
        assert_eq!(c.trim(5010, false).len(), 128);
        assert_eq!(c.take(0), Some(900));
        assert_eq!(c.len(), 0);
        c.put(1, 1, 6000);
        assert!(c.trim(6249, true).is_empty());
        assert_eq!(c.trim(6250, true), [1]);
    }

    #[test]
    fn out_of_order_returns_preserve_kind_and_lifo_order_of_survivors() {
        let mut c = Cache::new();
        c.put(0, "a", 1000);
        c.put(0, "b", 3000);
        c.put(0, "c", 2000);
        c.put(1, "copy", 3001);
        assert_eq!(c.trim(7000, false), ["a", "c"]);
        assert_eq!(c.take(0), Some("b"));
        assert_eq!(c.take(1), Some("copy"));
        assert!(c.take(0).is_none());
    }

    #[test]
    fn taken_or_leased_values_are_never_reclaimed_and_trim_does_not_run_destructors() {
        struct Value(Arc<AtomicUsize>);
        impl Drop for Value {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let drops = Arc::new(AtomicUsize::new(0));
        let leased = Value(drops.clone());
        let mut c = Cache::new();
        c.put(0, Value(drops.clone()), 0);
        c.put(0, Value(drops.clone()), 0);
        let taken = c.take(0).unwrap();
        let released = c.trim(u64::MAX, true);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            0,
            "cache extraction must not call COM under its lock"
        );
        assert_eq!(released.len(), 1);
        drop(released);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        drop((taken, leased));
        assert_eq!(drops.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn earlier_clock_does_not_expire_fresh_values() {
        let mut c = Cache::new();
        c.put(0, 1, 1000);
        assert!(c.trim(0, true).is_empty());
        assert_eq!(c.take(0), Some(1));
    }
}
