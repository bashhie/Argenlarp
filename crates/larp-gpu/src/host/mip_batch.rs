//! Ordered copy waves, adapted from VODKA v0.5.2's `Host::mips_send`
//! (skuza-oss/vodka, 9ce1d887, GPL-3.0-or-later).
//! A wave moves barriers ahead of copies only while resource access agrees.

use super::FastMap;
use crate::texevents::Hosted;
use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_STATES, ID3D12Resource,
};

pub(super) const SOURCE: u8 = 1;
pub(super) const DEST: u8 = 2;

mod self_copy;
pub(super) use self_copy::{Subresources, copy_subresources};

pub(super) struct Wave {
    states: Vec<u8>,
    touched: Vec<usize>,
}

impl Wave {
    pub(super) fn new(resources: usize) -> Self {
        Self {
            states: vec![0; resources],
            touched: Vec::new(),
        }
    }

    pub(super) fn prepare(&mut self, resources: usize) {
        // Also handles abandonment before finish: no previous submission's
        // access can leak into the next user's dependency waves.
        for i in self.touched.drain(..) {
            self.states[i] = 0;
        }
        self.states.resize(resources, 0);
    }

    /// Refuse without modifying the wave. A resource copying to itself needs
    /// subresource transitions and is handled separately by the recorder.
    pub(super) fn push(&mut self, source: Option<usize>, dest: usize) -> bool {
        if source == Some(dest)
            || self.states[dest] == SOURCE
            || source.is_some_and(|s| self.states[s] == DEST)
        {
            return false;
        }
        if let Some(source) = source {
            self.set(source, SOURCE);
        }
        self.set(dest, DEST);
        true
    }

    fn set(&mut self, index: usize, state: u8) {
        if self.states[index] == 0 {
            self.states[index] = state;
            self.touched.push(index);
        }
    }

    pub(super) fn finish(&mut self, mut transition: impl FnMut(usize, u8)) {
        for i in self.touched.drain(..) {
            transition(i, self.states[i]);
            self.states[i] = 0;
        }
    }
}

pub(super) struct Seen {
    pub(super) hosted: Arc<Hosted>,
    pub(super) texture: ID3D12Resource,
    pub(super) state: D3D12_RESOURCE_STATES,
}

pub(super) struct Scratch {
    pub(super) seen: Vec<Seen>,
    pub(super) index: FastMap<usize, usize>,
    pub(super) shows: Vec<(u64, Arc<Hosted>)>,
    pub(super) buffers: Vec<ID3D12Resource>,
    pub(super) resolved: Vec<(usize, Option<usize>, usize)>,
    pub(super) barriers: Vec<D3D12_RESOURCE_BARRIER>,
    pub(super) wave: Wave,
    pub(super) self_copies: Subresources,
    pub(super) self_before: Vec<D3D12_RESOURCE_BARRIER>,
    pub(super) self_after: Vec<D3D12_RESOURCE_BARRIER>,
}

impl Scratch {
    fn new() -> Self {
        Self {
            seen: Vec::new(),
            index: FastMap::default(),
            shows: Vec::new(),
            buffers: Vec::new(),
            resolved: Vec::new(),
            barriers: Vec::new(),
            wave: Wave::new(0),
            self_copies: Subresources::default(),
            self_before: Vec::new(),
            self_after: Vec::new(),
        }
    }

    pub(super) fn take() -> Lease {
        Lease(Some(
            SPARE
                .try_with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()))
                .ok()
                .flatten()
                .unwrap_or_else(Self::new),
        ))
    }
}

thread_local! {
    static SPARE: RefCell<Option<Scratch>> = const { RefCell::new(None) };
}

/// Thread-local capacity only. Native resources and Hosted owners are cleared
/// before the scratch is cached. Reentrant calls get independent storage.
pub(super) struct Lease(Option<Scratch>);
impl Deref for Lease {
    type Target = Scratch;
    fn deref(&self) -> &Scratch {
        self.0.as_ref().unwrap()
    }
}
impl DerefMut for Lease {
    fn deref_mut(&mut self) -> &mut Scratch {
        self.0.as_mut().unwrap()
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let Some(mut scratch) = self.0.take() else {
            return;
        };
        scratch.barriers.clear();
        scratch.self_before.clear();
        scratch.self_after.clear();
        scratch.seen.clear();
        scratch.shows.clear();
        scratch.buffers.clear();
        scratch.index.clear();
        scratch.resolved.clear();
        scratch.wave.prepare(0);
        // Large loading bursts do not permanently pin their peak capacities.
        if scratch.seen.capacity() > 4096
            || scratch.index.capacity() > 8192
            || scratch.shows.capacity() > 4096
            || scratch.buffers.capacity() > 8192
            || scratch.resolved.capacity() > 16384
            || scratch.barriers.capacity() > 8192
            || scratch.self_before.capacity() > 8192
            || scratch.self_after.capacity() > 8192
            || !scratch.self_copies.keep_capacity()
        {
            return;
        }
        let _ = SPARE.try_with(|s| {
            if let Ok(mut spare) = s.try_borrow_mut()
                && spare.is_none()
            {
                *spare = Some(scratch);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploads_and_independent_copies_share_one_wave() {
        let mut wave = Wave::new(5);
        assert!(wave.push(None, 0));
        assert!(wave.push(None, 0));
        assert!(wave.push(Some(1), 2));
        assert!(wave.push(Some(1), 3));
        let mut states = Vec::new();
        wave.finish(|i, state| states.push((i, state)));
        assert_eq!(states, [(0, DEST), (1, SOURCE), (2, DEST), (3, DEST)]);
        assert!(wave.states.iter().all(|&s| s == 0));
    }

    #[test]
    fn a_copy_chain_keeps_the_producer_before_its_transition_to_source() {
        let mut wave = Wave::new(3);
        assert!(wave.push(None, 0));
        assert!(!wave.push(Some(0), 1));
        assert_eq!(
            wave.touched,
            [0],
            "failed admission must leave no destination behind"
        );
        wave.finish(|_, _| {});
        assert!(wave.push(Some(0), 1));
        assert!(!wave.push(Some(1), 2));
        wave.finish(|_, _| {});
        assert!(wave.push(Some(1), 2));
    }

    #[test]
    fn a_source_cannot_be_overwritten_before_its_copy() {
        let mut wave = Wave::new(3);
        assert!(wave.push(Some(0), 1));
        assert!(!wave.push(None, 0));
        assert!(!wave.push(Some(2), 0));
        wave.finish(|_, _| {});
        assert!(wave.push(None, 0));
        assert!(!wave.push(Some(2), 2));
    }

    #[test]
    fn reused_wave_capacity_does_not_preserve_abandoned_dependencies() {
        let mut wave = Wave::new(64);
        assert!(wave.push(Some(1), 2));
        let allocation = wave.states.as_ptr();
        wave.prepare(32);
        assert_eq!(wave.states.as_ptr(), allocation);
        assert!(wave.push(Some(2), 1));
        let mut states = Vec::new();
        wave.finish(|i, s| states.push((i, s)));
        assert_eq!(states, [(2, SOURCE), (1, DEST)]);
    }

    #[test]
    fn scratch_reuses_empty_metadata_without_sharing_reentrant_storage() {
        let mut first = Scratch::take();
        first.resolved.reserve(256);
        first.resolved.push((0, None, 1));
        let address = first.resolved.as_ptr();
        let mut nested = Scratch::take();
        nested.resolved.reserve(128);
        assert_ne!(address, nested.resolved.as_ptr());
        drop(first);
        let reused = Scratch::take();
        assert!(reused.resolved.is_empty());
        assert_eq!(reused.resolved.as_ptr(), address);
    }

    #[test]
    fn all_short_copy_sequences_have_no_conflicting_access_in_a_wave() {
        let choices = [(None, 0), (None, 1), (Some(0), 1), (Some(1), 0)];
        for code in 0..4096usize {
            let mut code = code;
            let mut wave = Wave::new(2);
            let mut reference = [0u8; 2];
            for _ in 0..6 {
                let (source, dest) = choices[code & 3];
                code >>= 2;
                let compatible =
                    reference[dest] != SOURCE && source.is_none_or(|s| reference[s] != DEST);
                assert_eq!(wave.push(source, dest), compatible);
                if !compatible {
                    wave.finish(|_, _| {});
                    reference = [0; 2];
                    assert!(wave.push(source, dest));
                }
                reference[dest] = DEST;
                if let Some(source) = source {
                    reference[source] = SOURCE;
                }
            }
        }
    }
}
