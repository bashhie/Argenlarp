//! Presentation discontinuities invalidate each upscaler context independently.
use std::sync::atomic::{AtomicU64, Ordering};

static GENERATION: AtomicU64 = AtomicU64::new(1);

pub fn presentation_changed() {
    GENERATION.fetch_add(1, Ordering::Release);
}

#[derive(Default)]
pub(crate) struct HistoryGeneration(AtomicU64);

impl HistoryGeneration {
    pub(crate) fn changed(&self) -> bool {
        self.at(GENERATION.load(Ordering::Acquire))
    }

    pub(crate) fn invalidate(&self) {
        self.0.store(0, Ordering::Release);
    }

    fn at(&self, generation: u64) -> bool {
        self.0.swap(generation, Ordering::AcqRel) != generation
    }
}

#[cfg(test)]
#[test]
fn restoration_resets_each_context_once_even_without_a_title_reset() {
    let first = HistoryGeneration::default();
    let second = HistoryGeneration::default();
    assert!(first.at(1));
    assert!(!first.at(1));
    assert!(second.at(1));
    assert!(first.at(4)); // minimize, resize, restore before another dispatch
    assert!(second.at(4));
    assert!(!first.at(4));
    assert!(!second.at(4));
    first.invalidate();
    assert!(first.at(4)); // failed dispatch must not consume the reset
}
