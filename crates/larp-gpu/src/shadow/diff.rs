//! Compare each byte once, then enumerate exact changed runs from bit masks.
//! The merge visitor avoids building a second vector of the same ranges.

#[cfg(test)]
pub(super) fn changed_runs(now: &[u8], was: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    changed_runs_into(now, was, &mut out);
    out
}

/// Fills caller-owned range storage, retaining its capacity for the next page.
/// This is used by sequential page merges, where allocating a fresh vector per
/// page is pure allocator churn.
pub(super) fn changed_runs_into(now: &[u8], was: &[u8], out: &mut Vec<(usize, usize)>) {
    out.clear();
    visit_changed_runs(now, was, |at, len| out.push((at, len)));
}

pub(super) fn visit_changed_runs(now: &[u8], was: &[u8], emit: impl FnMut(usize, usize)) {
    let len = now.len().min(was.len());
    #[cfg(target_arch = "x86_64")]
    if len >= 32 {
        // Rust's cached detector includes the OS's support for saving AVX state.
        // Dispatch is outside both the block loop and the run loop.
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: AVX2 and OS support were detected above.
            unsafe { visit_avx2(now, was, emit) };
        } else {
            // SSE2 is mandatory on x86-64, including baseline Windows 10 CPUs.
            visit_sse2(now, was, emit);
        }
        return;
    }
    visit_scalar(now, was, emit);
}

fn visit_scalar(now: &[u8], was: &[u8], mut emit: impl FnMut(usize, usize)) {
    let n = now.len().min(was.len());
    let mut i = 0;
    while i < n {
        while i + 8 <= n && now[i..i + 8] == was[i..i + 8] {
            i += 8;
        }
        while i < n && now[i] == was[i] {
            i += 1;
        }
        let first = i;
        while i < n && now[i] != was[i] {
            i += 1;
        }
        if i != first {
            emit(first, i - first);
        }
    }
}

#[cfg(test)]
pub(super) fn changed_runs_scalar(now: &[u8], was: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    visit_scalar(now, was, |at, len| out.push((at, len)));
    out
}

/// One mask per disjoint block, including for alternating equal/changed bytes.
/// An open run crosses block boundaries and the scalar tail without splitting.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn visit_masked(
    now: &[u8],
    was: &[u8],
    mask: impl Fn(&[u8; 32], &[u8; 32]) -> u32,
    mut emit: impl FnMut(usize, usize),
) {
    let len = now.len().min(was.len());
    let (now_chunks, now_tail) = now[..len].as_chunks::<32>();
    let (was_chunks, was_tail) = was[..len].as_chunks::<32>();
    let blocks = now_chunks.len().min(was_chunks.len());
    let mut open = None;
    let mut block = 0;
    'blocks: while block < blocks {
        let mut bits = mask(&now_chunks[block], &was_chunks[block]);
        // Keep uniform stretches in tight loops, without per-block run state.
        while bits == 0 {
            block += 1;
            if block >= blocks {
                break 'blocks;
            }
            bits = mask(&now_chunks[block], &was_chunks[block]);
        }
        loop {
            let first = bits.trailing_zeros();
            let start = block * 32 + first as usize;
            let mut end = first + (bits >> first).trailing_ones();
            if end == 32 {
                loop {
                    block += 1;
                    if block >= blocks {
                        open = Some(start);
                        break 'blocks;
                    }
                    bits = mask(&now_chunks[block], &was_chunks[block]);
                    if bits != u32::MAX {
                        break;
                    }
                }
                end = bits.trailing_ones();
            }
            emit(start, block * 32 + end as usize - start);
            bits &= u32::MAX << end;
            if bits == 0 {
                block += 1;
                break;
            }
        }
    }
    let tail_at = len - now_tail.len();
    for (i, (a, b)) in now_tail.iter().zip(was_tail).enumerate() {
        let at = tail_at + i;
        if a != b {
            open.get_or_insert(at);
        } else if let Some(start) = open.take() {
            emit(start, at - start);
        }
    }
    if let Some(start) = open {
        emit(start, len - start);
    }
}

#[cfg(target_arch = "x86_64")]
fn visit_sse2(now: &[u8], was: &[u8], emit: impl FnMut(usize, usize)) {
    use std::arch::x86_64::{_mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8};
    visit_masked(
        now,
        was,
        |a, b| {
            // SAFETY: each array holds 32 bytes; SSE2 loads permit unaligned input.
            unsafe {
                let lo = _mm_movemask_epi8(_mm_cmpeq_epi8(
                    _mm_loadu_si128(a.as_ptr().cast()),
                    _mm_loadu_si128(b.as_ptr().cast()),
                )) as u32;
                let hi = _mm_movemask_epi8(_mm_cmpeq_epi8(
                    _mm_loadu_si128(a.as_ptr().add(16).cast()),
                    _mm_loadu_si128(b.as_ptr().add(16).cast()),
                )) as u32;
                !(lo | hi << 16)
            }
        },
        emit,
    );
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn visit_avx2(now: &[u8], was: &[u8], emit: impl FnMut(usize, usize)) {
    use std::arch::x86_64::{_mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8};
    visit_masked(
        now,
        was,
        |a, b| {
            // SAFETY: full arrays, unaligned loads, and AVX2 required by this function.
            unsafe {
                !(_mm256_movemask_epi8(_mm256_cmpeq_epi8(
                    _mm256_loadu_si256(a.as_ptr().cast()),
                    _mm256_loadu_si256(b.as_ptr().cast()),
                )) as u32)
            }
        },
        emit,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(a: &[u8], b: &[u8]) {
        let expected = changed_runs_scalar(a, b);
        assert_eq!(changed_runs(a, b), expected, "runtime dispatch");
        #[cfg(target_arch = "x86_64")]
        {
            let mut actual = Vec::new();
            visit_sse2(a, b, |at, len| actual.push((at, len)));
            assert_eq!(actual, expected, "SSE2");
            if std::arch::is_x86_feature_detected!("avx2") {
                actual.clear();
                // SAFETY: the runtime check above also checks OS AVX support.
                unsafe { visit_avx2(a, b, |at, len| actual.push((at, len))) };
                assert_eq!(actual, expected, "AVX2");
            }
        }
    }

    #[test]
    fn specialized_scans_match_scalar_for_unaligned_inputs_and_every_boundary() {
        for a_offset in 0..32 {
            for b_offset in 0..32 {
                for len in [0, 1, 15, 16, 31, 32, 33, 63, 64, 65, 129] {
                    let a = vec![7; a_offset + len];
                    let mut b = vec![7; b_offset + len + 3];
                    for mode in 0..4 {
                        for i in 0..len {
                            b[b_offset + i] = if match mode {
                                0 => false,
                                1 => true,
                                2 => i % 2 == 0,
                                _ => i >= 15 && i + 1 < len,
                            } {
                                9
                            } else {
                                7
                            };
                        }
                        check(&a[a_offset..], &b[b_offset..]);
                        check(&b[b_offset..], &a[a_offset..]);
                    }
                }
            }
        }
    }

    #[test]
    fn every_short_change_mask_and_cross_block_run_is_exact() {
        let a = [0; 96];
        for mask in 0..=u16::MAX {
            let mut b = a;
            for bit in 0..16 {
                b[24 + bit] = ((mask >> bit) & 1) as u8;
            }
            check(&a, &b);
        }
        for start in 0..96 {
            for end in start..=96 {
                let mut b = a;
                b[start..end].fill(1);
                check(&a, &b);
            }
        }
    }

    #[test]
    fn changed_runs_into_clears_stale_ranges_without_reallocating() {
        let before = [0u8; 96];
        let mut after = before;
        after[3..7].fill(1);
        after[65..70].fill(2);
        let mut runs = Vec::with_capacity(8);
        let capacity = runs.capacity();

        changed_runs_into(&after, &before, &mut runs);
        assert_eq!(runs, [(3, 4), (65, 5)]);
        assert_eq!(runs.capacity(), capacity);

        changed_runs_into(&before, &before, &mut runs);
        assert!(runs.is_empty());
        assert_eq!(runs.capacity(), capacity);
    }
}
