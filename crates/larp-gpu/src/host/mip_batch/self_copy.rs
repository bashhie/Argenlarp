//! Adjacent copies within one texture share transitions only while no copy
//! reads a previous destination or overwrites an earlier source. The first 64
//! subresources use masks; high array/plane indices use sparse storage.

use super::{DEST, FastMap, SOURCE};
use windows::Win32::Graphics::Direct3D12::*;

pub(in crate::host) fn copy_subresources(
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
    state: D3D12_RESOURCE_STATES,
    pairs: &[(u32, u32)],
    scratch: &mut Subresources,
    before: &mut Vec<D3D12_RESOURCE_BARRIER>,
    after: &mut Vec<D3D12_RESOURCE_BARRIER>,
) {
    scratch.record(pairs, |range, states| {
        before.clear();
        after.clear();
        for &(sub, access) in states {
            let needed = if access == SOURCE {
                D3D12_RESOURCE_STATE_COPY_SOURCE
            } else {
                D3D12_RESOURCE_STATE_COPY_DEST
            };
            if needed == state {
                continue;
            }
            let mut there = crate::host::transition(texture, state, needed);
            let mut back = crate::host::transition(texture, needed, state);
            // SAFETY: transition() initializes the Transition union.
            unsafe {
                (*there.Anonymous.Transition).Subresource = sub;
                (*back.Anonymous.Transition).Subresource = sub;
            }
            before.push(there);
            after.push(back);
        }
        // SAFETY: each subresource has one nonconflicting role in this wave;
        // the caller owns a live texture and an open native list.
        unsafe {
            if !before.is_empty() {
                list.ResourceBarrier(before);
            }
            for &(source, destination) in &pairs[range] {
                if source == destination {
                    continue;
                }
                let location = |subresource| D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: subresource,
                    },
                };
                list.CopyTextureRegion(&location(destination), 0, 0, 0, &location(source), None);
            }
            if !after.is_empty() {
                list.ResourceBarrier(after);
            }
        }
    });
}

#[derive(Default)]
pub(in crate::host) struct Subresources {
    reads: u64,
    writes: u64,
    high: FastMap<u32, u8>,
    touched: Vec<(u32, u8)>,
}

impl Subresources {
    pub(in crate::host) fn keep_capacity(&self) -> bool {
        self.high.capacity() <= 8192 && self.touched.capacity() <= 8192
    }

    fn state(&self, sub: u32) -> u8 {
        if sub < 64 {
            if self.reads >> sub & 1 != 0 {
                SOURCE
            } else if self.writes >> sub & 1 != 0 {
                DEST
            } else {
                0
            }
        } else {
            self.high.get(&sub).copied().unwrap_or(0)
        }
    }

    fn set(&mut self, sub: u32, state: u8) {
        if self.state(sub) != 0 {
            return;
        }
        if sub < 64 {
            if state == SOURCE {
                self.reads |= 1 << sub;
            } else {
                self.writes |= 1 << sub;
            }
        } else {
            self.high.insert(sub, state);
        }
        self.touched.push((sub, state));
    }

    fn push(&mut self, source: u32, dest: u32) -> bool {
        if source == dest {
            return true;
        } // A no-op, never a native copy.
        if self.state(dest) == SOURCE || self.state(source) == DEST {
            return false;
        }
        self.set(source, SOURCE);
        self.set(dest, DEST);
        true
    }

    fn clear(&mut self) {
        self.reads = 0;
        self.writes = 0;
        self.high.clear();
        self.touched.clear();
    }

    pub(in crate::host) fn record(
        &mut self,
        pairs: &[(u32, u32)],
        mut emit: impl FnMut(std::ops::Range<usize>, &[(u32, u8)]),
    ) {
        self.clear();
        let mut start = 0;
        for (i, &(source, dest)) in pairs.iter().enumerate() {
            if !self.push(source, dest) {
                emit(start..i, &self.touched);
                self.clear();
                start = i;
                assert!(self.push(source, dest));
            }
        }
        if !self.touched.is_empty() {
            emit(start..pairs.len(), &self.touched);
        }
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_mips_and_arrays_share_their_transitions() {
        let pairs = [(0, 1), (0, 2), (64, 100_000), (0, 0), (100_001, u32::MAX)];
        let mut scratch = Subresources::default();
        let mut waves = 0;
        scratch.record(&pairs, |range, states| {
            waves += 1;
            assert_eq!(range, 0..pairs.len());
            assert_eq!(
                states,
                [
                    (0, SOURCE),
                    (1, DEST),
                    (2, DEST),
                    (64, SOURCE),
                    (100_000, DEST),
                    (100_001, SOURCE),
                    (u32::MAX, DEST)
                ]
            );
        });
        assert_eq!(waves, 1);
        assert!(scratch.high.is_empty() && scratch.touched.is_empty());
    }

    #[test]
    fn producers_consumers_and_overwrites_keep_their_copy_order() {
        let pairs = [(0, 1), (1, 2), (3, 0), (2, 4), (4, 3)];
        let mut scratch = Subresources::default();
        let mut ranges = Vec::new();
        scratch.record(&pairs, |range, _| ranges.push(range));
        assert_eq!(ranges, [0..1, 1..3, 3..4, 4..5]);
    }

    #[test]
    fn all_short_copy_sequences_have_valid_states_and_identical_results() {
        let choices = [(0, 1), (1, 0), (1, 2), (2, 1), (0, 0), (64, 1000)];
        let mut scratch = Subresources::default();
        for code in 0..6usize.pow(6) {
            let mut code = code;
            let pairs: Vec<_> = (0..6)
                .map(|_| {
                    let p = choices[code % 6];
                    code /= 6;
                    p
                })
                .collect();
            let mut sequential = FastMap::default();
            for i in [0, 1, 2, 64, 1000] {
                sequential.insert(i, i);
            }
            let mut batched = sequential.clone();
            for &(s, d) in &pairs {
                sequential.insert(d, sequential[&s]);
            }
            scratch.record(&pairs, |range, states| {
                for &(s, d) in &pairs[range] {
                    if s == d {
                        continue;
                    }
                    assert!(states.contains(&(s, SOURCE)));
                    assert!(states.contains(&(d, DEST)));
                    assert!(!states.contains(&(s, DEST)) && !states.contains(&(d, SOURCE)));
                    batched.insert(d, batched[&s]);
                }
            });
            assert_eq!(batched, sequential);
        }
    }

    #[test]
    fn repeated_reads_cut_barrier_calls_and_deduplicate_source_transitions() {
        let mut scratch = Subresources::default();
        let pairs: Vec<_> = (1..33).map(|i| (0, i)).collect();
        let (mut calls, mut transitions) = (0, 0);
        scratch.record(&pairs, |_, states| {
            calls += 2;
            transitions += 2 * states.len();
        });
        assert_eq!(calls, 2);
        assert_eq!(transitions, 66);
        assert_eq!(
            4 * pairs.len(),
            128,
            "previous one-call-per-transition path"
        );
    }

    #[test]
    fn one_large_array_copy_does_not_permanently_pin_peak_metadata() {
        let mut scratch = Subresources::default();
        let pairs: Vec<_> = (64..16_448).map(|i| (0, i)).collect();
        scratch.record(&pairs, |_, _| {});
        assert!(scratch.touched.is_empty() && scratch.high.is_empty());
        assert!(
            !scratch.keep_capacity(),
            "the outer scratch lease must release this peak"
        );
    }
}

#[cfg(test)]
mod hardware_test;
