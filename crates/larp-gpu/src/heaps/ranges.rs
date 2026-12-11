//! One free range stays inline. Fragmented heaps use an address map for
//! coalescing, adding a size index only after eight holes. This keeps the common
//! allocate/return cycle allocation-free while bounding fragmented searches.

use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Ranges {
    address: BTreeMap<u64, u64>,
    size: BTreeSet<(u64, u64)>,
    bytes: u64,
    capacity: u64,
    single: Option<(u64, u64)>,
    indexed: bool,
}

impl Ranges {
    pub(super) fn new(capacity: u64) -> Self {
        Self {
            address: BTreeMap::new(),
            size: BTreeSet::new(),
            bytes: capacity,
            capacity,
            single: (capacity != 0).then_some((0, capacity)),
            indexed: false,
        }
    }

    pub(super) fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(super) fn fits(&self, bytes: u64) -> bool {
        if bytes == 0 {
            return false;
        }
        if let Some((_, len)) = self.single {
            return len >= bytes;
        }
        if self.indexed {
            self.size.last().is_some_and(|&(len, _)| len >= bytes)
        } else {
            self.address.values().any(|&len| len >= bytes)
        }
    }

    pub(super) fn take(&mut self, bytes: u64) -> Option<u64> {
        if bytes == 0 {
            return None;
        }
        if let Some((at, len)) = self.single {
            if len < bytes {
                return None;
            }
            self.single = (len > bytes).then_some((at + bytes, len - bytes));
            self.bytes -= bytes;
            return Some(at);
        }
        let (len, at) = if self.indexed {
            *self.size.range((bytes, 0)..).next()?
        } else {
            let (&at, &len) = self.address.iter().find(|&(_, &len)| len >= bytes)?;
            (len, at)
        };
        self.remove(at, len);
        if len > bytes {
            self.insert(at + bytes, len - bytes);
        }
        self.bytes -= bytes;
        self.compact();
        Some(at)
    }

    /// Reject duplicate, overlapping or out-of-heap returns without mutation.
    /// This is also safe for a private-data Release callback: no assertion or
    /// panic is needed to avoid handing the same GPU memory to two resources.
    pub(super) fn put(&mut self, at: u64, bytes: u64) -> bool {
        let Some(end) = at.checked_add(bytes) else {
            return false;
        };
        if bytes == 0 || end > self.capacity {
            return false;
        }
        if let Some((a, n)) = self.single {
            if at < a + n && end > a {
                return false;
            }
            if end == a {
                self.single = Some((at, bytes + n));
            } else if a + n == at {
                self.single = Some((a, n + bytes));
            } else {
                self.single = None;
                self.insert(a, n);
                self.insert(at, bytes);
            }
            self.bytes += bytes;
            return true;
        }
        if self.address.is_empty() {
            self.single = Some((at, bytes));
            self.bytes += bytes;
            return true;
        }
        let before = self.address.range(..=at).next_back().map(|(&a, &n)| (a, n));
        let after = self.address.range(at..).next().map(|(&a, &n)| (a, n));
        if before.is_some_and(|(a, n)| a + n > at) || after.is_some_and(|(a, _)| end > a) {
            return false;
        }
        let (mut begin, mut len) = (at, bytes);
        if let Some((a, n)) = before
            && a + n == at
        {
            self.remove(a, n);
            begin = a;
            len += n;
        }
        if let Some((a, n)) = after
            && a == end
        {
            self.remove(a, n);
            len += n;
        }
        self.insert(begin, len);
        self.bytes += bytes;
        self.compact();
        true
    }

    fn insert(&mut self, at: u64, len: u64) {
        self.address.insert(at, len);
        if self.indexed {
            self.size.insert((len, at));
        }
    }

    fn remove(&mut self, at: u64, len: u64) {
        self.address.remove(&at);
        if self.indexed {
            self.size.remove(&(len, at));
        }
    }

    fn compact(&mut self) {
        if self.address.len() <= 1 {
            self.single = self.address.pop_first();
            self.size.clear();
            self.indexed = false;
        } else if !self.indexed && self.address.len() >= 8 {
            self.size
                .extend(self.address.iter().map(|(&at, &len)| (len, at)));
            self.indexed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn consistent(r: &Ranges) {
        if let Some((at, len)) = r.single {
            assert!(r.address.is_empty() && r.size.is_empty());
            assert_eq!(r.bytes, len);
            assert!(len != 0 && at + len <= r.capacity);
            return;
        }
        if r.indexed {
            assert_eq!(r.address.len(), r.size.len());
        } else {
            assert!(r.size.is_empty());
        }
        assert_eq!(r.bytes, r.address.values().sum::<u64>());
        let mut end = 0;
        for (&at, &len) in &r.address {
            assert!(at >= end && len != 0 && at + len <= r.capacity);
            if r.indexed {
                assert!(r.size.contains(&(len, at)));
            }
            end = at + len;
        }
    }

    #[test]
    fn best_fit_preserves_larger_holes_and_coalesces_both_neighbors() {
        let mut ranges = Ranges::new(128);
        let a = ranges.take(40).unwrap();
        let b = ranges.take(8).unwrap();
        let c = ranges.take(16).unwrap();
        assert!(ranges.put(a, 40));
        assert!(ranges.put(c, 16));
        assert_eq!(ranges.take(32), Some(0));
        assert_eq!(ranges.take(8), Some(32));
        assert!(ranges.put(0, 32));
        assert!(ranges.put(32, 8));
        assert!(ranges.put(b, 8));
        assert_eq!(ranges.single, Some((0, 128)));
        consistent(&ranges);
    }

    #[test]
    fn invalid_returns_leave_both_indices_and_the_account_unchanged() {
        let mut ranges = Ranges::new(128);
        assert_eq!(ranges.take(64), Some(0));
        for (at, len) in [(0, 0), (32, 64), (64, 1), (127, 2), (u64::MAX, 2)] {
            assert!(!ranges.put(at, len));
            assert_eq!(ranges.bytes(), 64);
            consistent(&ranges);
        }
        assert!(ranges.put(0, 64));
        assert!(!ranges.put(0, 64));
        assert_eq!(ranges.take(0), None);
    }

    #[test]
    fn randomized_allocation_histories_never_overlap_live_pieces() {
        for seed in 0..64u64 {
            let mut random = seed + 1;
            let mut ranges = Ranges::new(256);
            let mut live = Vec::new();
            let mut occupied = [false; 256];
            for _ in 0..2000 {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                if random & 3 == 0 && !live.is_empty() {
                    let (at, len) = live.swap_remove(random as usize % live.len());
                    assert!(ranges.put(at, len));
                    occupied[at as usize..(at + len) as usize].fill(false);
                } else {
                    let len = random % 32 + 1;
                    let available = occupied
                        .windows(len as usize)
                        .any(|w| w.iter().all(|&v| !v));
                    assert_eq!(ranges.fits(len), available);
                    if let Some(at) = ranges.take(len) {
                        assert!(
                            occupied[at as usize..(at + len) as usize]
                                .iter()
                                .all(|&v| !v)
                        );
                        occupied[at as usize..(at + len) as usize].fill(true);
                        live.push((at, len));
                    } else {
                        assert!(!available);
                    }
                }
                assert_eq!(
                    ranges.bytes() as usize,
                    occupied.iter().filter(|&&v| !v).count()
                );
                consistent(&ranges);
            }
            for (at, len) in live {
                assert!(ranges.put(at, len));
            }
            assert_eq!(ranges.bytes(), 256);
            assert_eq!(ranges.single, Some((0, 256)));
        }
    }
}
