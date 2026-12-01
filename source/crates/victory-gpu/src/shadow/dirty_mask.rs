//! A sample of the intake operation in merge_page_under_writes. Publication
//! owns one bit per guest DWORD, with exact byte clipping at the two ends.
//! Each u32 can directly serve as the 32-lane scatter packet's presence mask.
//! Publication has submission-local lifetime: it does not certify later writes.
const PAGE_BYTES: usize = 65536;
const GROUP_BYTES: usize = 32 * 4;

#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy)]
struct EdgePositions {
    offsets: [u16; 8],
    count: u8,
}

#[cfg(target_arch = "x86_64")]
static EDGE_POSITIONS: [EdgePositions; 256] = {
    let mut result = [EdgePositions { offsets: [0; 8], count: 0 }; 256];
    let mut value = 0;
    while value < result.len() {
        let mut bits = value as u8;
        while bits != 0 {
            let row = &mut result[value];
            row.offsets[row.count as usize] = bits.trailing_zeros() as u16;
            row.count += 1;
            bits &= bits - 1;
        }
        value += 1;
    }
    result
};

struct DirtyPage {
    first: usize,
    end: usize,
    masks: [u32; PAGE_BYTES / GROUP_BYTES],
}

impl DirtyPage {
    fn empty(first: usize, bytes: usize) -> Self {
        assert!(first <= PAGE_BYTES && bytes <= PAGE_BYTES - first);
        Self {
            first,
            end: first + bytes,
            masks: [0; PAGE_BYTES / GROUP_BYTES],
        }
    }

    fn mark(&mut self, byte: usize) {
        self.masks[byte / GROUP_BYTES] |= 1 << ((byte / 4) % 32);
    }

    /// Ordered (interval-relative offset, length) pairs, exactly as word_runs.
    fn ranges(&self) -> Vec<(usize, usize)> {
        #[cfg(target_arch = "x86_64")]
        if self.first == 0 && self.end == PAGE_BYTES {
            return self.full_page_ranges();
        }
        self.clipped_ranges()
    }

    fn clipped_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for g in self.first / GROUP_BYTES..self.end.div_ceil(GROUP_BYTES) {
            let mut bits = self.masks[g];
            while bits != 0 {
                let lo = bits.trailing_zeros();
                let n = (bits >> lo).trailing_ones();
                let a = (g * GROUP_BYTES + lo as usize * 4).max(self.first) - self.first;
                let b = (g * GROUP_BYTES + (lo + n) as usize * 4).min(self.end) - self.first;
                if let Some(last) = ranges.last_mut().filter(|last| last.0 + last.1 == a) {
                    last.1 = b - last.0;
                } else {
                    ranges.push((a, b - a));
                }
                bits &= !((u32::MAX >> (32 - n)) << lo);
            }
        }
        ranges
    }

    #[cfg(target_arch = "x86_64")]
    fn full_page_ranges(&self) -> Vec<(usize, usize)> {
        use std::arch::x86_64::*;
        use std::cell::RefCell;
        const WORDS: usize = PAGE_BYTES / 4;
        // Eight extra entries allow a full vector store at the last valid position.
        thread_local! {
            static EDGES: RefCell<Vec<u16>> = RefCell::new(vec![0; WORDS + 8]);
        }
        EDGES.with_borrow_mut(|edges| {
            let mut n = 0;
            let mut previous = 0;
            for (group, &mask) in self.masks.iter().enumerate() {
                let changes = mask ^ ((mask << 1) | previous);
                previous = mask >> 31;
                if changes == 0 { continue; }
                for (byte, value) in changes.to_le_bytes().into_iter().enumerate() {
                    if value == 0 { continue; }
                    let row = &EDGE_POSITIONS[value as usize];
                    let base = (group * 32 + byte * 8) as i16;
                    // SSE2 is part of the x86-64 baseline. All eight lanes go to
                    // private scratch, and only row.count of them are consumed.
                    unsafe {
                        let offsets = _mm_loadu_si128(row.offsets.as_ptr().cast());
                        let indices = _mm_add_epi16(_mm_set1_epi16(base), offsets);
                        _mm_storeu_si128(edges.as_mut_ptr().add(n).cast(), indices);
                    }
                    n += row.count as usize;
                }
            }
            if previous != 0 {
                edges[n] = WORDS as u16;
                n += 1;
            }
            debug_assert_eq!(n % 2, 0);
            edges[..n].chunks_exact(2).map(|pair| {
                let begin = pair[0] as usize;
                let end = pair[1] as usize;
                (begin * 4, (end - begin) * 4)
            }).collect()
        })
    }

    /// Mirror is both the comparison reference and the destination. Each
    /// store covers only a changed guest DWORD within this interval.
    fn put(first: usize, title: &[u8], mirror: &mut [u8]) -> Self {
        assert_eq!(title.len(), mirror.len());
        let dst = mirror.as_mut_ptr();
        let prior = dst.cast_const();
        // SAFETY: live slices of equal length. No references to the mirror
        // are used during the call. Each source lane is read before its store.
        unsafe { compare(first, title, prior, dst, true) }
    }
}

/// Canonical interval-relative (offset, length) pairs, with precise staging stores.
/// The entire interval must lie in one guest 64 KiB page.
pub(super) fn word_ranges_put(
    absolute_source_start: usize,
    title: &[u8],
    held: &mut [u8],
) -> Vec<(usize, usize)> {
    DirtyPage::put(absolute_source_start % PAGE_BYTES, title, held).ranges()
}

const SWITCH: &str = "VICTORY_NATIVE_DIRTY_PAGES";
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

static PAGES: AtomicU64 = AtomicU64::new(0);
static CHANGED: AtomicU64 = AtomicU64::new(0);
static RUNS: AtomicU64 = AtomicU64::new(0);
static BUDGET_FALLBACK: AtomicU64 = AtomicU64::new(0);

pub(super) fn enabled() -> bool {
    static BIT: OnceLock<Option<u32>> = OnceLock::new();
    static FIXED: OnceLock<bool> = OnceLock::new();
    BIT.get_or_init(|| crate::ab::bit(SWITCH)).map_or_else(
        || *FIXED.get_or_init(|| crate::switch::on(SWITCH)),
        crate::ab::on,
    )
}

pub(super) fn measured_ranges(title: &[u8], held: &mut [u8], left: &std::sync::atomic::AtomicI64)
    -> Option<Vec<(usize, usize)>>
{
    let Some(runs) = budgeted_ranges(0, title, held, left) else {
        BUDGET_FALLBACK.fetch_add(1, Relaxed);
        return None;
    };
    PAGES.fetch_add(1, Relaxed);
    if !runs.is_empty() {
        CHANGED.fetch_add(1, Relaxed);
        RUNS.fetch_add(runs.len() as u64, Relaxed);
    }
    Some(runs)
}

pub(super) fn report() {
    let pages = PAGES.swap(0, Relaxed);
    let changed = CHANGED.swap(0, Relaxed);
    let runs = RUNS.swap(0, Relaxed);
    let budget_fallback = BUDGET_FALLBACK.swap(0, Relaxed);
    if pages | budget_fallback != 0 {
        tracing::info!(pages, changed, runs, budget_fallback, "native dirty-page comparison");
    }
}

/// Only for the normal words-under path with short aligned runs (<=256 bytes)
/// sent as DWORDs. Returning None leaves staging and the budget untouched.
pub(super) fn budgeted_ranges(
    first: usize,
    title: &[u8],
    held: &mut [u8],
    left: &std::sync::atomic::AtomicI64,
) -> Option<Vec<(usize, usize)>> {
    use std::sync::atomic::Ordering::Relaxed;
    if first % 4 != 0
        || title.len() % 4 != 0
        || title.len() != held.len()
        || first > PAGE_BYTES
        || title.len() > PAGE_BYTES - first
    {
        return None;
    }
    let most = (title.len() / 260 + 1) as i64;
    left.fetch_update(Relaxed, Relaxed, |n| (n >= most).then(|| n - most))
        .ok()?;
    let runs = word_ranges_put(first, title, held);
    let long = runs.iter().filter(|(_, len)| *len > 256).count() as i64;
    debug_assert!(long <= most);
    left.fetch_add(most - long, Relaxed);
    Some(runs)
}

/// Source and destination may coincide exactly, or be disjoint, and must
/// respectively cover title.len() readable/writable bytes. Byte slices are
/// not made over both pointers because an in-place mirror is the usual case.
unsafe fn compare(
    first: usize,
    title: &[u8],
    prior: *const u8,
    dst: *mut u8,
    simd: bool,
) -> DirtyPage {
    let mut page = DirtyPage::empty(first, title.len());
    let mut i = 0;
    #[cfg(target_arch = "x86_64")]
    if simd && std::arch::is_x86_feature_detected!("avx2") {
        // Once aligned to a bitmap group, each 8-lane vector fits within
        // one u32 mask. The scalar prefix handles the exact first byte.
        let prefix = (GROUP_BYTES - first % GROUP_BYTES) % GROUP_BYTES;
        let prefix = prefix.min(title.len());
        unsafe {
            scalar(&mut page, title, prior, dst, 0, prefix);
        }
        i = prefix;
        if i < title.len() {
            i = unsafe { vectors(&mut page, title, prior, dst, i) };
        }
    }
    let _ = simd;
    unsafe {
        scalar(&mut page, title, prior, dst, i, title.len());
    }
    page
}

unsafe fn scalar(
    page: &mut DirtyPage,
    title: &[u8],
    prior: *const u8,
    dst: *mut u8,
    mut i: usize,
    end: usize,
) {
    while i < end {
        let n = (4 - (page.first + i) % 4).min(end - i);
        let changed = unsafe { std::slice::from_raw_parts(prior.add(i), n) != &title[i..i + n] };
        if changed {
            page.mark(page.first + i);
            unsafe {
                std::ptr::copy_nonoverlapping(title.as_ptr().add(i), dst.add(i), n);
            }
        }
        i += n;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn vectors(
    page: &mut DirtyPage,
    title: &[u8],
    prior: *const u8,
    dst: *mut u8,
    mut i: usize,
) -> usize {
    use std::arch::x86_64::*;
    while i + 32 <= title.len() {
        unsafe {
            let a = _mm256_loadu_si256(title.as_ptr().add(i).cast());
            let b = _mm256_loadu_si256(prior.add(i).cast());
            let equal = _mm256_cmpeq_epi32(a, b);
            let dirty = (!_mm256_movemask_ps(_mm256_castsi256_ps(equal))) as u8;
            if dirty != 0 {
                let pos = page.first + i;
                page.masks[pos / GROUP_BYTES] |= u32::from(dirty) << ((pos / 4) % 32);
                if dirty == 0xff {
                    _mm256_storeu_si256(dst.add(i).cast(), a);
                } else {
                    _mm256_maskstore_epi32(
                        dst.add(i).cast(),
                        _mm256_xor_si256(equal, _mm256_set1_epi32(-1)),
                        a,
                    );
                }
            }
        }
        i += 32;
    }
    i
}

#[cfg(test)]
mod fixture;


#[cfg(all(test, target_arch = "x86_64"))]
#[test]
fn native_dirty_edges_preserve_begin_end_pairs_and_full_page_tails() {
    for mode in 0..8 {
        let mut page = DirtyPage::empty(0, PAGE_BYTES);
        for (i, mask) in page.masks.iter_mut().enumerate() {
            let b = i as u8;
            *mask = match mode {
                0 => 0, 1 => u32::MAX, 2 => (i & 1) as u32 * u32::MAX,
                3 => 0xaaaa_aaaa, 4 => 0x5555_5555,
                5 => u32::from_le_bytes([b, !b, b.rotate_left(1), b.rotate_right(3)]),
                6 => u32::from(i == 0) | (u32::from(i == 511) << 31),
                _ => (i as u32).wrapping_mul(0x9e3779b9).rotate_right((i % 31) as u32),
            };
        }
        assert_eq!(page.full_page_ranges(), page.clipped_ranges(), "pattern {mode}");
    }
}
