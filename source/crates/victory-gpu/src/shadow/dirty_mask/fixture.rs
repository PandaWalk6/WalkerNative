use super::*;
use crate::shadow::{append_page_ranges, word_runs};
use std::hint::black_box;
use std::time::Instant;

// Production comparison, exact run stores and publication as absolute
// half-open intervals. No page guards, journal locks or GPU work in either arm.
fn ranges_put(first: usize, title: &[u8], mirror: &mut [u8]) -> Vec<(usize, usize)> {
    let mut runs = word_runs(first, title, mirror);
    for (at, len) in &mut runs {
        mirror[*at..*at + *len].copy_from_slice(&title[*at..*at + *len]);
        *at += first;
        *len += *at;
    }
    let mut published = Vec::new();
    append_page_ranges(&mut published, &runs);
    published
}

fn check(first: usize, old: &[u8], new: &[u8]) {
    let mut baseline = old.to_vec();
    let runs = ranges_put(first, new, &mut baseline);
    let expected_relative = word_runs(first, new, old);
    let mut copy = old.to_vec();
    assert_eq!(
        DirtyPage::put(first, new, &mut copy).ranges(),
        expected_relative
    );
    if first % 4 == 0 && old.len() % 4 == 0 {
        use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
        let budget = AtomicI64::new(0);
        let mut copy = old.to_vec();
        assert!(budgeted_ranges(first, new, &mut copy, &budget).is_none());
        assert_eq!(copy, old);
        assert_eq!(budget.load(Relaxed), 0);
        budget.store(4096, Relaxed);
        assert_eq!(
            budgeted_ranges(first, new, &mut copy, &budget).unwrap(),
            expected_relative
        );
        assert_eq!(copy, baseline);
        assert_eq!(
            budget.load(Relaxed),
            4096 - expected_relative.iter().filter(|(_, n)| *n > 256).count() as i64
        );
    }
    let mut oracle = [0u32; PAGE_BYTES / GROUP_BYTES];
    let mut staged = vec![0xa7; PAGE_BYTES];
    for (i, (&a, &b)) in old.iter().zip(new).enumerate() {
        if a != b {
            let pos = first + i;
            oracle[pos / GROUP_BYTES] |= 1 << ((pos / 4) % 32);
        }
    }
    for (i, &b) in new.iter().enumerate() {
        let pos = first + i;
        let dirty = oracle[pos / GROUP_BYTES] & (1 << ((pos / 4) % 32)) != 0;
        if dirty {
            staged[pos] = b;
        }
    }
    let mut from_runs = [0u32; PAGE_BYTES / GROUP_BYTES];
    let mut previous = None;
    for &(a, b) in &runs {
        assert!(a < b && a >= first && b <= first + old.len());
        assert!(previous.is_none_or(|end| end < a));
        assert!(a == first || a % 4 == 0);
        assert!(b == first + old.len() || b % 4 == 0);
        for w in a / 4..b.div_ceil(4) {
            from_runs[w / 32] |= 1 << (w % 32);
        }
        previous = Some(b);
    }
    assert_eq!(oracle, from_runs);
    for simd in [false, true] {
        // The disjoint mirror has a deliberately unrelated initial value.
        // An erroneous full-vector store would visibly overwrite unchanged lanes.
        let mut independent = vec![0xa7; PAGE_BYTES];
        let result = unsafe {
            compare(
                first,
                new,
                old.as_ptr(),
                independent.as_mut_ptr().add(first),
                simd,
            )
        };
        assert_eq!(result.masks, oracle);
        assert_eq!((result.first, result.end), (first, first + new.len()));
        assert_eq!(independent, staged);
    }
    let mut mirror = old.to_vec();
    assert_eq!(DirtyPage::put(first, new, &mut mirror).masks, oracle);
    assert_eq!(mirror, baseline);
    assert_eq!(mirror, new);
}

#[test]
fn dirty_bitmap_matches_clipped_sparse_and_tail_words() {
    for (first, len) in [
        (0, 0),
        (1, 0),
        (1, 1),
        (2, 2),
        (3, 6),
        (4, 31),
        (123, 270),
        (128, 129),
        (129, 515),
        (65523, 13),
    ] {
        let old: Vec<_> = (0..len).map(|i| (i * 53) as u8).collect();
        check(first, &old, &old);
        let mut new = old.clone();
        for (i, v) in new.iter_mut().enumerate() {
            if i == 0 || i + 1 == len || i % 33 == 4 {
                *v ^= 0x42;
            }
        }
        check(first, &old, &new);
        let all: Vec<_> = old.iter().map(|v| v ^ 0xff).collect();
        check(first, &old, &all);
    }
}

fn timed_mask(old: &[u8], new: &[u8], mirror: &mut [u8]) -> u128 {
    mirror.copy_from_slice(old);
    let begin = Instant::now();
    let m = DirtyPage::put(0, black_box(new), black_box(mirror));
    black_box(&m);
    begin.elapsed().as_nanos()
}

fn timed_runs(old: &[u8], new: &[u8], mirror: &mut [u8]) -> u128 {
    mirror.copy_from_slice(old);
    let begin = Instant::now();
    let p = ranges_put(0, black_box(new), black_box(mirror));
    black_box(&p);
    begin.elapsed().as_nanos()
}

fn timed_expanded(old: &[u8], new: &[u8], mirror: &mut [u8]) -> u128 {
    mirror.copy_from_slice(old);
    let budget = std::sync::atomic::AtomicI64::new(4096);
    let begin = Instant::now();
    let mut ranges = budgeted_ranges(0, black_box(new), black_box(mirror), &budget).unwrap();
    for (a, len) in &mut ranges {
        *len += *a;
    }
    let mut published = Vec::new();
    append_page_ranges(&mut published, &ranges);
    black_box(&published);
    black_box(&budget);
    begin.elapsed().as_nanos()
}

fn median(v: &mut [i128]) -> f64 {
    v.sort_unstable();
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) as f64 / 2000.0
}

#[test]
#[ignore = "headless benchmark: set VICTORY_NATIVE_PAGE_CASES to the eight captured room pairs"]
fn benchmark_native_dirty_mask_room_cases() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("VICTORY_NATIVE_PAGE_CASES").expect("capture directory"),
    );
    let mut cases = Vec::new();
    let mut mirrors = Vec::new();
    for i in 0..8 {
        let old = std::fs::read(dir.join(format!("case-{i:02}.before.bin"))).unwrap();
        let new = std::fs::read(dir.join(format!("case-{i:02}.after.bin"))).unwrap();
        assert_eq!((old.len(), new.len()), (PAGE_BYTES, PAGE_BYTES));
        check(0, &old, &new);
        let mut shadow = old.clone();
        let ranges = ranges_put(0, &new, &mut shadow);
        let runs = ranges.len();
        let mask = DirtyPage::put(0, &new, &mut old.clone());
        let occupied = mask.masks.iter().filter(|m| **m != 0).count();
        eprintln!(
            "case-{i:02}: {runs} canonical ranges, {occupied}/512 occupied 32-word groups, {} interval payload bytes vs {} bitmap bytes (plus page/clip metadata)",
            runs * std::mem::size_of::<(usize, usize)>(),
            std::mem::size_of_val(&mask.masks)
        );
        cases.push((old, new));
        mirrors.push(vec![0; PAGE_BYTES]);
    }
    let mut times: Vec<[Vec<i128>; 5]> = (0..8)
        .map(|_| std::array::from_fn(|_| Vec::new()))
        .collect();
    let mut totals: [Vec<i128>; 5] = std::array::from_fn(|_| Vec::new());
    let orders = [
        [0, 1, 2],
        [2, 1, 0],
        [1, 2, 0],
        [0, 2, 1],
        [2, 0, 1],
        [1, 0, 2],
    ];
    for round in 0..138 {
        let mut batch = [0i128; 5];
        for k in 0..8 {
            let i = (round + k) % 8;
            let (old, new) = &cases[i];
            let mirror = &mut mirrors[i];
            let mut ns = [0i128; 3];
            for arm in orders[(round + i) % 6] {
                ns[arm] = match arm {
                    0 => timed_runs(old, new, mirror),
                    1 => timed_mask(old, new, mirror),
                    _ => timed_expanded(old, new, mirror),
                } as i128;
            }
            if round >= 6 {
                let [a, b, c] = ns;
                for (arm, time) in [a, b, c, a - b, a - c].into_iter().enumerate() {
                    times[i][arm].push(time);
                    batch[arm] += time;
                }
            }
        }
        if round >= 6 {
            for i in 0..5 {
                totals[i].push(batch[i]);
            }
        }
    }
    for (i, t) in times.iter_mut().enumerate() {
        let [a, b, c, db, dc] = t.each_mut().map(|v| median(v));
        eprintln!(
            "case-{i:02}: legacy {a:.3} us, mask {b:.3} us, expanded {c:.3} us; paired savings {db:.3}/{dc:.3} us"
        );
    }
    let [a, b, c, db, dc] = totals.each_mut().map(|v| median(v));
    eprintln!(
        "8 pages, medians of 132 counterbalanced paired batches: legacy {a:.3} us, mask {b:.3} us, expanded with budget {c:.3} us; paired savings mask {db:.3} us, expanded {dc:.3} us. Hot comparison, precise staging writes and ownership publication only; excludes input/reset, locks, rehash, packet values, GPU and presentation."
    );
}
