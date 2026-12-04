// (Round 15, `VICTORY_TOLD_VIEWS`) The told views' store stubs: machine code that marks, in two bitmaps of
// ours, the 4 KiB part and the 64 KiB block of the streaming CPU view an instance-record store of the title's
// just wrote. No call, no stack, no lock unless a bit is new: it runs where the title's own code returns, so it
// uses only `r10`, `r11` and the flags (dead at a `ret`), and leaves `rsp` as it found it (an unwind there sees
// the leaf it replaces: the return address at `[rsp]`).
//
// Included by `told.rs` and, unchanged, by the native test in the round's scratchpad: no crate items here.

/// The words the stubs read, by index on the words page: the view's start, its length (0: mark nothing), the
/// part bitmap's address, the block bitmap's address.
pub(crate) const RS_LO: usize = 8;
pub(crate) const RS_LEN: usize = 9;
pub(crate) const RS_PARTS: usize = 10;
pub(crate) const RS_BLOCKS: usize = 11;

/// What a stub marks: the address `lea r10, [..]` makes (its bytes), before which it replays `replay`.
pub(crate) struct StoreSite {
    pub(crate) replay: &'static [u8],
    pub(crate) marks: &'static [&'static [u8]],
}

/// The matrix leaf 0x144f14830 at its `ret` (0x144f1486b): it stored 0x30 bytes at `rcx`.
pub(crate) const SITE_MATRIX: StoreSite = StoreSite {
    replay: &[],
    marks: &[
        &[0x4c, 0x8d, 0x11],       // lea r10, [rcx]
        &[0x4c, 0x8d, 0x51, 0x2f], // lea r10, [rcx+0x2f]
    ],
};
/// The hide offset's atomic add 0x140a124e0 at its `ret` (0x140a12573): `lock cmpxchg [rcx+0xc]`. (Its early
/// returns come here with another `rcx`: a page of theirs may be marked for nothing, which costs a copy's look.)
pub(crate) const SITE_HIDE: StoreSite = StoreSite { replay: &[], marks: &[&[0x4c, 0x8d, 0x51, 0x0c]] }; // lea r10, [rcx+0xc]
/// The half-float store 0x1455c76f0 at 0x1455c7736: `vcvtps2ph xmm0, xmm0, 3; vpextrw [rdx+rax+0x3c], xmm0, 0`,
/// then its `jmp` to the function's `ret`: replayed, marked, returned.
pub(crate) const SITE_HALF: StoreSite = StoreSite {
    replay: &[0xc4, 0xe3, 0x79, 0x1d, 0xc0, 0x03, 0xc4, 0xe3, 0x79, 0x15, 0x44, 0x02, 0x3c, 0x00],
    marks: &[&[0x4c, 0x8d, 0x54, 0x02, 0x3c]], // lea r10, [rdx+rax+0x3c]
};

/// The stub for `site`, placed `at` (absolute) with its words at `words` (absolute), ending in `ret`.
pub(crate) fn store_stub(site: &StoreSite, at: usize, words: usize) -> Vec<u8> {
    let mut c: Vec<u8> = site.replay.to_vec();
    // A rip-relative operand whose disp32 ends the instruction: patched to word `w`.
    let rip = |c: &mut Vec<u8>, head: &[u8], w: usize| {
        c.extend_from_slice(head);
        let next = c.len() + 4;
        let d = (words + 8 * w) as i64 - (at + next) as i64;
        c.extend_from_slice(&(d as i32).to_le_bytes());
    };
    for lea in site.marks {
        c.extend_from_slice(lea);
        rip(&mut c, &[0x4c, 0x2b, 0x15], RS_LO); // sub r10, [rip+lo]
        rip(&mut c, &[0x4c, 0x3b, 0x15], RS_LEN); // cmp r10, [rip+len]
        c.extend_from_slice(&[0x73, 0]); // jae next
        let jae = c.len();
        c.extend_from_slice(&[0x49, 0xc1, 0xea, 0x0c]); // shr r10, 12: the 4 KiB part
        rip(&mut c, &[0x4c, 0x8b, 0x1d], RS_PARTS); // mov r11, [rip+parts]
        c.extend_from_slice(&[0x4d, 0x0f, 0xa3, 0x13]); // bt [r11], r10
        c.extend_from_slice(&[0x72, 0x05]); // jc +5 (the part is marked: the block is, or is being taken)
        c.extend_from_slice(&[0xf0, 0x4d, 0x0f, 0xab, 0x13]); // lock bts [r11], r10
        c.extend_from_slice(&[0x49, 0xc1, 0xea, 0x04]); // shr r10, 4: the 64 KiB block
        rip(&mut c, &[0x4c, 0x8b, 0x1d], RS_BLOCKS); // mov r11, [rip+blocks]
        c.extend_from_slice(&[0x4d, 0x0f, 0xa3, 0x13]); // bt [r11], r10
        c.extend_from_slice(&[0x72, 0x05]); // jc +5
        c.extend_from_slice(&[0xf0, 0x4d, 0x0f, 0xab, 0x13]); // lock bts [r11], r10
        c[jae - 1] = (c.len() - jae) as u8;
    }
    c.push(0xc3); // ret
    c
}
