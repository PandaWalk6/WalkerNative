//! (RT3, hardware ray tracing step 1c; `fault-sites\ray-tracing-work.md` H7) A trace program's walks
//! lifted onto the host's inline ray queries (DXR 1.1), behind `VICTORY_HW_RT_TRACE` (default off),
//! a child module of the lowering so it shares the emitter's state.
//!
//! A walk is one of the title's traversal loops around `image_bvh64_intersect_ray` (its own stack in
//! LDS, instance transforms, box sorting, its own triangle tests). For a program recognised EXACTLY
//! (its code's tag, [`super::super::code_tag`], names it in [`KNOWN`], and every fact the table
//! states is found in its IR), each such loop gets, at the end of its preheader, a branch on a
//! user-data dword the host sets per dispatch ([`USER_HW_TLAS`]): 1 takes a block of ours that traces
//! the same ray (the loop's initial extent, origin and direction, its minimum distance) through the
//! host's top level ([`SLOT_TLAS`]) with an inline ray query and joins the loop's exit with the one
//! value the code after the loop reads of it (the walk's hit: nonzero for a hit, as the walk
//! leaves it); 0 runs the title's walk as before. Everything else of the program is the title's own
//! code, lowered as always: what decides which rays are traced, the second trace after a first that
//! missed, the store of the result.
//!
//! Exactness rules (else the program is translated as before, without the lift, and the reason is
//! kept: [`lift_report`]):
//! - the loop has one way in (a jump from its preheader) and one way out (one edge, into a block
//!   with no other predecessor);
//! - every value of the loop that code running on the hardware path reads after it is the hit
//!   register named in the table; anything else read there (a value, a lane mask, a flag) refuses
//!   the lift (checked while lowering: [`Lower::lift_val`]);
//! - the table's facts hold at their code offsets: the node test, the minimum-distance compare
//!   (its other operand defined outside the loop), the culling factor (an inline 0: no culling; 1:
//!   back faces culled as the instance flags say, DXR's `CULL_BACK_FACING_TRIANGLES`), the instance
//!   mask bit tested (bit 31 of an instance node's dword 12, the instance desc's mask bit 7: ray
//!   mask 0x80; bit 30: 0x40), and the descriptor load of the top level (its table and byte).
//!
//! The walk of this program treats every triangle as opaque (no alpha test in its loop) and ends at
//! the first one accepted: the query uses `FORCE_OPAQUE | ACCEPT_FIRST_HIT_AND_END_SEARCH |
//! SKIP_PROCEDURAL_PRIMITIVES`. Idea of lifting whole loops when every live-out is accounted for:
//! Darner's `emit\rayquery.rs` "Template A" (read-only reference, GPL-3.0); written anew here.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::super::shader::{SLOT_TLAS, TLAS_SLOTS, USER_HW_TLAS};
use super::{Attr, Bin, Cast, Lower, Parts, Term, V, Val, Why, pred};
use crate::gfx10::{Fields, Operand};
use crate::ir::{Program, Reg, Value};
use crate::native::RootType;
use crate::structure::LaneExit;

/// DXR ray flags.
const FORCE_OPAQUE: u32 = 0x1;
const ACCEPT_FIRST_HIT_AND_END_SEARCH: u32 = 0x4;
const CULL_BACK_FACING_TRIANGLES: u32 = 0x10;
const SKIP_PROCEDURAL_PRIMITIVES: u32 = 0x200;

/// `VICTORY_HW_RT_TRACE`: set (and not `0`): programs in [`KNOWN`] are translated with their walks
/// lifted (both paths in one program); the host decides per dispatch (`victory-gpu`'s `hwrt`).
/// Part of the translation: the shader cache keys on it.
pub fn lift_switch() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_LIFT.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_HW_RT_TRACE").is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0"))
}

/// (RT4) `VICTORY_HW_RT_TRACE_VERIFY=1` (with [`lift_switch`]): the compare mode. A lifted
/// program's walks are NOT replaced: on a dispatch the host lets trace on hardware, each walk's
/// ray is first traced through the host's top level (as lifted, and in variants: other culling,
/// other instance masks, a wider extent, the closest hit's distance), then the title's walk runs
/// as always and gives the result; at the walk's exit each lane that took the walk compares the
/// walk's hit with ours and the counts go to the [`super::super::shader::SLOT_RT_VERIFY`] buffer
/// (`victory-gpu`'s `hwrt::verify` line). The picture is the title's walk's. Part of the
/// translation: the shader cache keys on it.
pub fn verify_switch() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_VERIFY.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_HW_RT_TRACE_VERIFY").is_ok_and(|v| v.trim() == "1"))
}

/// (RT4) For the host's compare line: per program of [`KNOWN`] (by its place, the counters'
/// order), its name and per walk its label, instance mask, culling as lifted and top level (its
/// `k`: the host word `USER_HW_TLAS + k`, the slot `SLOT_TLAS - k`).
pub fn verify_layout() -> Vec<(&'static str, Vec<(&'static str, u32, u8, usize)>)> {
    KNOWN
        .iter()
        .map(|k| (k.name, k.loops.iter().map(|l| (l.label, 1u32 << (l.mask_shift.1 - 24), l.cull.1, l.tlas)).collect()))
        .collect()
}

#[cfg(test)]
thread_local! {
    static TEST_LIFT: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static TEST_VERIFY: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// [`verify_switch`] as `on` for `f`, on this thread (tests).
#[cfg(test)]
pub(crate) fn with_verify<R>(on: bool, f: impl FnOnce() -> R) -> R {
    TEST_VERIFY.set(Some(on));
    let r = f();
    TEST_VERIFY.set(None);
    r
}

/// [`lift_switch`] as `on` for `f`, on this thread (tests).
#[cfg(test)]
pub(crate) fn with_lift<R>(on: bool, f: impl FnOnce() -> R) -> R {
    TEST_LIFT.set(Some(on));
    let r = f();
    TEST_LIFT.set(None);
    r
}

static LIFTED: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static LAST: Mutex<Option<(&'static str, Why)>> = Mutex::new(None);

thread_local! {
    static OUTCOME: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// Programs translated with their walks lifted and programs of [`KNOWN`] refused since the start,
/// and the last refusal (program, reason).
pub fn lift_report() -> (u64, u64, Option<(&'static str, Why)>) {
    let last = *LAST.lock().unwrap_or_else(|e| e.into_inner());
    (LIFTED.load(Ordering::Relaxed), REFUSED.load(Ordering::Relaxed), last)
}

/// What became of the last program of [`KNOWN`] translated on this thread (tests).
#[cfg(test)]
pub(crate) fn last_outcome() -> &'static str {
    OUTCOME.get()
}

fn outcome(name: &'static str, why: Option<Why>) {
    match why {
        None => {
            LIFTED.fetch_add(1, Ordering::Relaxed);
            OUTCOME.set("lifted");
        }
        Some(w) => {
            REFUSED.fetch_add(1, Ordering::Relaxed);
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((name, w));
            OUTCOME.set(w);
        }
    }
}

/// One walk of a known program, by the code offsets of its instructions.
struct KnownLoop {
    /// What the notes call it (the compare line).
    label: &'static str,
    /// `image_bvh64_intersect_ray`.
    node_test: usize,
    /// `v_cmp_lt_f32` of the hit distance with the minimum distance.
    tmin_cmp: usize,
    /// `v_mul_i32_i24` of the instance's culling bits with the ray's factor (an inline constant).
    cull: (usize, u8),
    /// `v_lshrrev_b32` of an instance node's dword 12 by the mask bit tested (an inline constant).
    mask_shift: (usize, u8),
    /// Index in [`Known::tlas`].
    tlas: usize,
    /// The VGPR the code after the loop reads the hit from.
    live: u8,
}

/// A program whose walks lift: its code's tag, its name, its top levels as (root parameter slot,
/// table dword, offset of the `s_load` of the descriptor, its byte in the table), its walks.
struct Known {
    tag: u64,
    name: &'static str,
    tlas: &'static [(u8, u32, usize, u32)],
    loops: &'static [KnownLoop],
}

/// Read in the native code (`rays-12\victory.exe shader-info --disasm`; H7 of the work notes).
const KNOWN: [Known; 1] = [Known {
    tag: 0x0022_57ff_1290_96eb,
    name: "CS_RaytraceShadows_Mixed 0873f80dd84a3c5c",
    // The second top level (table dword 32) is traced first; the first (dword 8) after a miss,
    // or alone when root constant s9 is 0.
    tlas: &[(1, 32, 0x62c, 0x80), (1, 8, 0x5dc, 0x20)],
    loops: &[
        // First trace: no culling, instances with mask bit 7.
        KnownLoop { label: "A", node_test: 0x930, tmin_cmp: 0xc80, cull: (0xbe8, 0), mask_shift: (0xa78, 31), tlas: 0, live: 15 },
        // Second trace after a miss: back faces culled, mask bit 6.
        KnownLoop { label: "B1", node_test: 0x18b0, tmin_cmp: 0x1c10, cull: (0x1b78, 1), mask_shift: (0x19f8, 30), tlas: 1, live: 14 },
        // The trace alone (s9 = 0): likewise.
        KnownLoop { label: "B0", node_test: 0x1180, tmin_cmp: 0x14d0, cull: (0x1438, 1), mask_shift: (0x12c8, 30), tlas: 1, live: 14 },
    ],
}];

/// A walk to lift, as found in the IR.
#[derive(Clone, Debug)]
pub(super) struct LoopPlan {
    pre: usize,
    header: usize,
    exit_from: usize,
    exit: usize,
    /// The hit as the code after the loop reads it, and its value at the preheader's end.
    live: Value,
    pre_live: Value,
    /// Extent (the maximum distance), origin xyz, direction xyz at the preheader's end.
    ray: [Value; 7],
    tmin: Value,
    tlas: usize,
    flags: u32,
    mask: u32,
    /// The preheader's last vector instruction: its guard says which lanes take the walk.
    guard_at: Option<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub(super) struct Plan {
    name: &'static str,
    /// Its place in [`KNOWN`] (the compare counters').
    index: usize,
    loops: Vec<LoopPlan>,
    tlas: Vec<(u8, u32)>,
    /// Per IR block: the walk it belongs to.
    in_loop: Vec<Option<usize>>,
    /// Values defined in a walk, by walk.
    def_loop: HashMap<Value, usize>,
    /// Values with no meaning on the hardware path: a walk's values but its hit, and joins after
    /// the walks of such values. Code that runs on the hardware path must not read them.
    taint: HashSet<Value>,
}

/// The lift of `parts`' program: `None` if it is not one of [`KNOWN`] (or the switch is off).
pub(super) fn plan(parts: &Parts) -> Option<Result<Plan, (&'static str, Why)>> {
    if !lift_switch() {
        return None;
    }
    let tag = super::super::code_tag(&parts.native.code);
    let index = KNOWN.iter().position(|k| k.tag == tag)?;
    let known = &KNOWN[index];
    Some(find(parts, known).map(|mut p| {
        p.index = index;
        p
    }).map_err(|w| (known.name, w)))
}

/// Records the outcome of a known program's translation.
pub(super) fn note(name: &'static str, why: Option<Why>) {
    outcome(name, why);
}

impl Plan {
    pub(super) fn name(&self) -> &'static str {
        self.name
    }
}

/// The instruction at code offset `at`: (block, index); it must be there exactly once.
fn site(p: &Program, at: usize) -> Result<(usize, usize), Why> {
    let mut found = None;
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            if inst.machine.offset == at {
                if found.is_some() {
                    return Err("an instruction of the walk copied in the IR");
                }
                found = Some((b, i));
            }
        }
    }
    found.ok_or("an instruction of the walk not found")
}

/// The natural loops of `p`: (header, blocks), loops with one header merged.
fn loops(p: &Program) -> Vec<(usize, Vec<bool>)> {
    let order = crate::ir::reverse_postorder(&p.blocks);
    let mut rpo = vec![usize::MAX; p.blocks.len()];
    for (n, &b) in order.iter().enumerate() {
        rpo[b] = n;
    }
    let mut out: Vec<(usize, Vec<bool>)> = Vec::new();
    for &b in &order {
        for h in p.blocks[b].exit.successors() {
            if rpo[h] > rpo[b] {
                continue;
            }
            let mut body = vec![false; p.blocks.len()];
            body[h] = true;
            let mut work = vec![b];
            while let Some(x) = work.pop() {
                if body[x] || rpo[x] == usize::MAX {
                    continue;
                }
                body[x] = true;
                work.extend(p.blocks[x].preds.iter().copied());
            }
            match out.iter_mut().find(|l| l.0 == h) {
                Some(l) => l.1.iter_mut().zip(&body).for_each(|(a, b)| *a |= *b),
                None => out.push((h, body)),
            }
        }
    }
    out
}

fn inline(op: &Operand) -> Option<u8> {
    match *op {
        Operand::Const(c) if (128..=192).contains(&c) => Some(c - 128),
        _ => None,
    }
}

fn valu_src(p: &Program, at: (usize, usize), name: &str) -> Result<Vec<Operand>, Why> {
    let inst = &p.blocks[at.0].insts[at.1];
    if inst.name() != name {
        return Err("an instruction of the walk is not the one the table names");
    }
    match &inst.fields {
        Fields::Valu(v) => Ok(v.src.clone()),
        _ => Err("an instruction of the walk is not a vector ALU one"),
    }
}

fn find(parts: &Parts, known: &Known) -> Result<Plan, Why> {
    let p = parts.p;
    let st = parts.st;
    if known.tlas.len() > TLAS_SLOTS as usize {
        return Err("more top levels than slots");
    }
    if known.loops.len() > 4 {
        return Err("more walks than the compare counters have room for");
    }
    // The top levels' descriptors: loaded from the table the table names, at its byte.
    for &(slot, dword, load, byte) in known.tlas {
        let at = site(p, load)?;
        let a = parts
            .res
            .scalar
            .iter()
            .find(|(s, _)| *s == at)
            .map(|(_, a)| a)
            .ok_or("a top level's descriptor load not tracked")?;
        let rp = parts.native.layout.get(a.param).ok_or("a top level's descriptor from no parameter")?;
        if rp.root != RootType::Table || rp.slot != slot || a.offset != byte || a.dynamic.is_some() || dword * 4 != byte {
            return Err("a top level's descriptor not where the table says");
        }
    }
    let all = loops(p);
    let mut in_loop = vec![None; p.blocks.len()];
    let mut def_loop = HashMap::new();
    let mut plans = Vec::new();
    for (n, k) in known.loops.iter().enumerate() {
        let nt = site(p, k.node_test)?;
        let inst = &p.blocks[nt.0].insts[nt.1];
        if inst.name() != "image_bvh64_intersect_ray" {
            return Err("the walk's node test is not where the table says");
        }
        // The innermost loop holding the node test.
        let (header, body) = all
            .iter()
            .filter(|l| l.1[nt.0])
            .min_by_key(|l| l.1.iter().filter(|&&x| x).count())
            .cloned()
            .ok_or("the node test is in no loop")?;
        if body.iter().enumerate().any(|(b, &x)| x && in_loop[b].is_some()) {
            return Err("two walks share blocks");
        }
        let blocks: Vec<usize> = (0..p.blocks.len()).filter(|&b| body[b]).collect();
        // Exactly one node test in the walk.
        let tests = blocks
            .iter()
            .flat_map(|&b| &p.blocks[b].insts)
            .filter(|i| i.name().starts_with("image_bvh"))
            .count();
        if tests != 1 {
            return Err("a walk with more than one node test");
        }
        // One way in: a jump from the preheader.
        let outside: Vec<usize> = p.blocks[header].preds.iter().copied().filter(|&q| !body[q]).collect();
        let [pre] = outside[..] else {
            return Err("a walk entered from more than one block");
        };
        if !matches!(st.exits[pre], LaneExit::Jump(t) if t == header) {
            return Err("a walk's preheader does not jump to it");
        }
        // One way out, into a block of its own.
        let mut exits = Vec::new();
        for &b in &blocks {
            for s in p.blocks[b].exit.successors() {
                if !body[s] {
                    exits.push((b, s));
                }
            }
        }
        let [(exit_from, exit)] = exits[..] else {
            return Err("a walk left by more than one edge");
        };
        if p.blocks[exit].preds.iter().any(|&q| q != exit_from) || p.blocks[exit].preds.len() != 1 {
            return Err("a walk's exit block entered from elsewhere");
        }
        if !matches!(st.exits[exit_from], LaneExit::Branch { .. }) {
            return Err("a walk not left by a branch");
        }
        let defs: HashSet<Value> = blocks
            .iter()
            .flat_map(|&b| {
                let block = &p.blocks[b];
                block.phis.iter().map(|ph| ph.value).chain(block.insts.iter().flat_map(|i| i.writes.iter().map(|w| w.1)))
            })
            .collect();
        // The header's phi of a register: its value at the preheader's end.
        let pre_at = p.blocks[header].preds.iter().position(|&q| q == pre).ok_or("no preheader edge")?;
        let at_pre = |r: u8| -> Result<Value, Why> {
            p.blocks[header]
                .phis
                .iter()
                .find(|ph| ph.reg == Reg::V(r))
                .map(|ph| ph.args[pre_at])
                .ok_or("a ray register the walk does not carry round")
        };
        // The ray: the node test's operands 2-8 (extent, origin, direction).
        let Fields::Image { addr, .. } = &inst.fields else {
            return Err("the node test's fields");
        };
        let mut regs = Vec::new();
        for a in addr {
            if let Operand::Vector { reg, dwords } = *a {
                regs.extend((0..dwords).map(|d| reg + d));
            }
        }
        if regs.len() != 12 {
            return Err("the node test's operands");
        }
        let mut ray = [Value(0); 7];
        for (j, r) in regs[2..9].iter().enumerate() {
            ray[j] = at_pre(*r)?;
        }
        // The minimum distance: the compare's operand from outside the walk.
        let tc = site(p, k.tmin_cmp)?;
        if !body[tc.0] {
            return Err("the minimum-distance compare outside the walk");
        }
        let src = valu_src(p, tc, "v_cmp_lt_f32")?;
        let cmp = &p.blocks[tc.0].insts[tc.1];
        let from_outside: Vec<Value> = src
            .iter()
            .filter_map(|o| match *o {
                Operand::Vector { reg, .. } => cmp.read(Reg::V(reg)),
                _ => None,
            })
            .filter(|v| !defs.contains(v))
            .collect();
        let [tmin] = from_outside[..] else {
            return Err("the minimum distance not one value from outside the walk");
        };
        // Culling and the instance mask.
        let cs = site(p, k.cull.0)?;
        let csrc = valu_src(p, cs, "v_mul_i32_i24")?;
        if !body[cs.0] || csrc.first().and_then(inline) != Some(k.cull.1) {
            return Err("the walk's culling factor is not the table's");
        }
        let ms = site(p, k.mask_shift.0)?;
        let msrc = valu_src(p, ms, "v_lshrrev_b32")?;
        if !body[ms.0] || msrc.first().and_then(inline) != Some(k.mask_shift.1) || !(24..32).contains(&k.mask_shift.1) {
            return Err("the walk's instance mask bit is not the table's");
        }
        let flags = FORCE_OPAQUE
            | ACCEPT_FIRST_HIT_AND_END_SEARCH
            | SKIP_PROCEDURAL_PRIMITIVES
            | match k.cull.1 {
                0 => 0,
                1 => CULL_BACK_FACING_TRIANGLES,
                _ => return Err("a culling factor other than 0 and 1"),
            };
        let mask = 1u32 << (k.mask_shift.1 - 24);
        // The hit: what the exit block reads of the live register first.
        let live = p.blocks[exit]
            .insts
            .iter()
            .find_map(|i| i.read(Reg::V(k.live)))
            .ok_or("the exit block does not read the hit")?;
        if !defs.contains(&live) {
            return Err("the hit is not the walk's");
        }
        let pre_live = at_pre(k.live)?;
        let guard_at = p.blocks[pre]
            .insts
            .iter()
            .rposition(|i| i.name().starts_with("v_"))
            .map(|i| (pre, i));
        for &b in &blocks {
            in_loop[b] = Some(n);
        }
        for v in defs {
            def_loop.insert(v, n);
        }
        plans.push(LoopPlan { pre, header, exit_from, exit, live, pre_live, ray, tmin, tlas: k.tlas, flags, mask, guard_at });
    }
    // The hardware path's unknowns: the walks' values but their hits, then joins outside the
    // walks that bring one of them along an edge the hardware path takes.
    let lives: HashSet<Value> = plans.iter().map(|l| l.live).collect();
    let mut taint: HashSet<Value> = def_loop.keys().copied().filter(|v| !lives.contains(v)).collect();
    loop {
        let mut grew = false;
        for (b, block) in p.blocks.iter().enumerate() {
            if in_loop[b].is_some() {
                continue;
            }
            for ph in &block.phis {
                if taint.contains(&ph.value) {
                    continue;
                }
                let tainted = block.preds.iter().zip(&ph.args).any(|(&q, a)| in_loop[q].is_none() && taint.contains(a));
                if tainted {
                    taint.insert(ph.value);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    Ok(Plan {
        name: known.name,
        index: 0,
        loops: plans,
        tlas: known.tlas.iter().map(|t| (t.0, t.1)).collect(),
        in_loop,
        def_loop,
        taint,
    })
}

/// The lift while a program is lowered.
pub(super) struct LiftState {
    plan: Plan,
    /// Per walk: the last block of our trace (it jumps to the walk's exit block), our value of
    /// the hit, and the block the walk's own exit edge goes through.
    runs: Vec<(Option<usize>, Option<V>, Option<usize>)>,
    /// Joins at a walk's exit block of the walk's values, by value.
    phis: HashMap<Value, Val>,
    pub(super) broken: Option<Why>,
    /// The IR block references are made from, when it is not the one being lowered (the
    /// predecessor of an edge whose join is filled).
    pub(super) ctx: Option<usize>,
    /// (RT4) The compare mode ([`verify_switch`]): the walks stay, ours run before them.
    verify: bool,
    /// (RT4) Per walk in the compare mode: our answers as the walk starts (bits, see
    /// [`Lower::lift_verify_traces`]; 0 where the host let nothing trace on hardware).
    vbits: Vec<Option<(V, [V; 4])>>,
}

impl LiftState {
    pub(super) fn new(plan: Plan) -> Self {
        let n = plan.loops.len();
        LiftState {
            plan,
            runs: vec![(None, None, None); n],
            phis: HashMap::new(),
            broken: None,
            ctx: None,
            verify: verify_switch(),
            vbits: vec![None; n],
        }
    }
}

/// (RT4) Bits of our answers in the compare mode, per lane ([`Lower::lift_verify_traces`]).
mod vb {
    /// As lifted (the walk's culling and mask, its extent).
    pub const HIT: u32 = 0;
    /// The two other cullings (no culling, back faces, front faces: the two the walk does not use).
    pub const CULL1: u32 = 1;
    pub const CULL2: u32 = 2;
    /// The other of the masks 0x80 / 0x40; every instance (0xFF).
    pub const MASK_OTHER: u32 = 3;
    pub const MASK_ALL: u32 = 4;
    /// From half the minimum distance; to 1.05 times the extent.
    pub const WIDE_START: u32 = 5;
    pub const WIDE_END: u32 = 6;
    /// Every instance, no culling, both ends widened.
    pub const ANY: u32 = 7;
    /// The closest hit as lifted lies within 1 % of the range from its start; from its end.
    pub const NEAR_START: u32 = 8;
    pub const NEAR_END: u32 = 9;
    /// (RT4, round 2) As lifted but non-opaque triangles culled (`CULL_NON_OPAQUE`, a query without
    /// `FORCE_OPAQUE`): the opacity what-if.
    pub const OPAQUE_ONLY: u32 = 10;
    /// The lane took the walk (its guard) on a dispatch traced on hardware.
    pub const COUNTED: u32 = 31;
}

impl Lower<'_> {
    /// The walk `v` is a value of, if a reference to it from here is from outside that walk.
    fn lift_outside(&self, v: Value) -> Option<usize> {
        let lift = self.lift.as_ref()?;
        // (RT4) In the compare mode the walks run as always: their values are theirs.
        if lift.verify {
            return None;
        }
        let &l = lift.plan.def_loop.get(&v)?;
        let at = lift.ctx.unwrap_or(self.cur_ir);
        (lift.plan.in_loop.get(at).copied().flatten() != Some(l)).then_some(l)
    }

    /// A walk's value read from outside the walk: its join at the walk's exit with ours (the hit)
    /// or with nothing (any other value: then code on the hardware path must not read it, and
    /// `read` says this is such a read). `None`: not a walk's value from outside; go on as always.
    pub(super) fn lift_val(&mut self, v: Value, read: bool) -> Option<Val> {
        let l = self.lift_outside(v)?;
        let lift = self.lift.as_mut()?;
        let at = lift.ctx.unwrap_or(self.cur_ir);
        let on_hardware_path = lift.plan.in_loop.get(at).copied().flatten().is_none();
        if read && on_hardware_path && lift.plan.taint.contains(&v) {
            lift.broken.get_or_insert("code after a walk reads a value of the walk other than its hit");
        }
        if let Some(&val) = lift.phis.get(&v) {
            return Some(val);
        }
        let orig = self.vals.get(&v).copied()?;
        let lift = self.lift.as_mut()?;
        let (Some(end), Some(ours), Some(edge)) = lift.runs[l] else {
            lift.broken.get_or_insert("a walk's value read before its exit was made");
            return None;
        };
        let is_live = lift.plan.loops[l].live == v;
        let exit = lift.plan.loops[l].exit;
        let blk = self.block[exit]?;
        let val = match orig {
            Val::I32(x) => {
                let t = self.s.t.i32;
                let phi = self.s.m.phi(blk, t);
                let skip = if is_live { ours } else { self.s.m.undef(t) };
                self.s.m.set_phi(phi, vec![(x, edge), (skip, end)]);
                Val::I32(phi)
            }
            Val::Bit(x) if !is_live => {
                let t = self.s.t.i1;
                let phi = self.s.m.phi(blk, t);
                let skip = self.s.m.undef(t);
                self.s.m.set_phi(phi, vec![(x, edge), (skip, end)]);
                Val::Bit(phi)
            }
            other => {
                let lift = self.lift.as_mut()?;
                lift.broken.get_or_insert("a walk's value without a number read after it");
                return Some(other);
            }
        };
        self.lift.as_mut()?.phis.insert(v, val);
        Some(val)
    }

    /// A walk's value used from outside it in a way that has no join (a lane mask, a cached
    /// float): the lift is refused.
    pub(super) fn lift_touch(&mut self, v: Value) {
        if self.lift_outside(v).is_some()
            && let Some(lift) = self.lift.as_mut()
        {
            lift.broken.get_or_insert("code after a walk uses a lane mask or flag of the walk");
        }
    }

    /// Whether `v`'s float may come from the cache (not for a walk's value read from outside).
    pub(super) fn lift_float_ok(&self, v: Value) -> bool {
        self.lift_outside(v).is_none()
    }

    /// The block an edge from IR block `from` to `to` goes through, when it is a walk's exit edge
    /// (a block of its own, so the exit block's joins have their two ways in).
    pub(super) fn lift_exit_edge(&mut self, from: usize, to: usize) -> Option<usize> {
        if self.lift.as_ref()?.verify {
            return None;
        }
        let l = self.lift.as_ref()?.plan.loops.iter().position(|w| w.exit_from == from && w.exit == to)?;
        let target = self.block[to]?;
        let e = self.s.m.new_block();
        self.s.m.terminate(e, Term::Br(target));
        self.lift.as_mut()?.runs[l].2 = Some(e);
        self.edges.insert((from, to), e);
        Some(e)
    }

    /// The end of a walk's preheader `b` (a jump to the walk's header `t`): a branch on the host's
    /// word to our trace or to the walk. True when done here.
    pub(super) fn lift_preheader(&mut self, b: usize, t: usize) -> Result<bool, Why> {
        let Some(l) = self.lift.as_ref().and_then(|x| x.plan.loops.iter().position(|w| w.pre == b && w.header == t)) else {
            return Ok(false);
        };
        let w = self.lift.as_ref().map(|x| x.plan.loops[l].clone()).ok_or("lift")?;
        let (slot, dword) = self.lift.as_ref().map(|x| x.plan.tlas[w.tlas]).ok_or("lift")?;
        let k = w.tlas as u32;
        // The host's word, and the branch.
        let word = self.host_word(RootType::Other(USER_HW_TLAS + k), slot, dword);
        let zero = self.s.m.i32(0);
        let hw = self.s.m.cmp(self.cur, pred::NE, word, zero);
        // (RT4) The compare mode: our traces, then the walk as always.
        if self.lift.as_ref().is_some_and(|x| x.verify) {
            let head = self.block[t].ok_or("an unreachable walk")?;
            let (ours, walk) = (self.s.m.new_block(), self.s.m.new_block());
            let from = self.cur;
            self.s.m.terminate(from, Term::CondBr(hw, ours, walk));
            let saved = self.lift.as_ref().and_then(|x| x.ctx);
            if let Some(x) = self.lift.as_mut() {
                x.ctx = Some(b);
            }
            self.cur = ours;
            let r = self.lift_verify_traces(&w, k);
            let end = self.cur;
            self.cur = from;
            if let Some(x) = self.lift.as_mut() {
                x.ctx = saved;
            }
            let (bits, hit) = r?;
            self.s.m.terminate(end, Term::Br(walk));
            let phi = self.s.m.phi(walk, self.s.t.i32);
            self.s.m.set_phi(phi, vec![(bits, end), (zero, from)]);
            // (round 2b) Our closest hit's instance, geometry, primitive and distance, for the samples.
            let mut carried = [zero; 4];
            for (c, v) in carried.iter_mut().zip(hit) {
                let p = self.s.m.phi(walk, self.s.t.i32);
                self.s.m.set_phi(p, vec![(v, end), (zero, from)]);
                *c = p;
            }
            self.s.m.terminate(walk, Term::Br(head));
            self.enter_loop(b, t, walk);
            self.edges.insert((b, t), walk);
            if let Some(x) = self.lift.as_mut() {
                x.vbits[l] = Some((phi, carried));
            }
            return Ok(true);
        }
        let (ours, walk) = (self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(walk, Term::Br(self.block[t].ok_or("an unreachable walk")?));
        self.s.m.terminate(self.cur, Term::CondBr(hw, ours, walk));
        self.enter_loop(b, t, walk);
        self.edges.insert((b, t), walk);
        // Our trace, with references as from the preheader's end.
        let saved = (self.cur, self.lift.as_ref().and_then(|x| x.ctx));
        if let Some(x) = self.lift.as_mut() {
            x.ctx = Some(b);
        }
        self.cur = ours;
        let r = self.lift_trace(&w, k);
        let end = self.cur;
        self.cur = saved.0;
        if let Some(x) = self.lift.as_mut() {
            x.ctx = saved.1;
        }
        let repl = r?;
        let target = self.block[w.exit].ok_or("an unreachable exit")?;
        self.s.m.terminate(end, Term::Br(target));
        if let Some(x) = self.lift.as_mut() {
            x.runs[l].0 = Some(end);
            x.runs[l].1 = Some(repl);
        }
        Ok(true)
    }

    /// The walk's ray through the host's top level `k`: the hit as the walk leaves it (1 for a hit,
    /// 0 for none; the lanes the walk does not run keep the register's value).
    fn lift_trace(&mut self, w: &LoopPlan, k: u32) -> Result<V, Why> {
        let tlas = self.s.root_rtas_handle(SLOT_TLAS - k as u8);
        let mut ray = Vec::with_capacity(7);
        for &v in &w.ray {
            ray.push(self.float_of(v)?);
        }
        let tmin = self.float_of(w.tmin)?;
        let pre = self.i32_of(w.pre_live)?;
        // (allocated in the entry block, as DXC places a query's allocation; Prometheus 0.6 does too)
        let entry = self.s.entry;
        let q = self.s.ray_query_allocate(entry, w.flags);
        let flags = self.s.m.i32(w.flags);
        let mask = self.s.m.i32(w.mask);
        self.s.ray_query_trace(self.cur, q, tlas, flags, mask, [ray[1], ray[2], ray[3]], tmin, [ray[4], ray[5], ray[6]], ray[0]);
        // Candidates (none with FORCE_OPAQUE) are taken, as the walk takes every triangle.
        let (head, body, done) = (self.s.m.new_block(), self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(self.cur, Term::Br(head));
        let more = self.s.ray_query_proceed(head, q);
        self.s.m.terminate(head, Term::CondBr(more, body, done));
        self.s.ray_query_commit_triangle(body, q);
        self.s.m.terminate(body, Term::Br(head));
        self.cur = done;
        let status = self.s.ray_query_committed_status(done, q);
        let zero = self.s.m.i32(0);
        let hit = self.s.m.cmp(done, pred::NE, status, zero);
        let one = self.s.m.i32(1);
        let found = self.s.m.select(done, hit, one, zero);
        let guard = match w.guard_at {
            Some((b, i)) => self.guard(b, i)?,
            None => None,
        };
        Ok(match guard {
            Some(g) => self.s.m.select(self.cur, g, found, pre),
            None => found,
        })
    }

    /// (RT4) One trace of query `q` from `self.cur` (left at the block after it): whether it
    /// committed a hit (i1), and the hit's distance if `want_t`.
    #[allow(clippy::too_many_arguments)]
    fn lift_rq_once(
        &mut self,
        q: V,
        tlas: V,
        flags: u32,
        mask: u32,
        origin: [V; 3],
        tmin: V,
        direction: [V; 3],
        tmax: V,
        want_t: bool,
    ) -> (V, Option<V>) {
        let (f, m) = (self.s.m.i32(flags), self.s.m.i32(mask));
        self.s.ray_query_trace(self.cur, q, tlas, f, m, origin, tmin, direction, tmax);
        let (head, body, done) = (self.s.m.new_block(), self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(self.cur, Term::Br(head));
        let more = self.s.ray_query_proceed(head, q);
        self.s.m.terminate(head, Term::CondBr(more, body, done));
        self.s.ray_query_commit_triangle(body, q);
        self.s.m.terminate(body, Term::Br(head));
        self.cur = done;
        let status = self.s.ray_query_committed_status(done, q);
        let zero = self.s.m.i32(0);
        let hit = self.s.m.cmp(done, pred::NE, status, zero);
        let t = want_t.then(|| self.s.ray_query_committed_t(done, q));
        (hit, t)
    }

    /// (RT4, round 2e) What query `q` committed (its trace just ended in `self.cur`): instance index, geometry index
    /// with the front face in bit 31, primitive index, t's bits; all ones where `hit` is false.
    fn lift_committed(&mut self, q: V, t: V, hit: V) -> [V; 4] {
        let c = self.cur;
        let i32t = self.s.t.i32;
        let instance = self.s.op(c, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 207, &[q]);
        let geometry = self.s.op(c, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 209, &[q]);
        let primitive = self.s.op(c, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 210, &[q]);
        let i1 = self.s.t.i1;
        let front = self.s.op(c, "rayQuery_StateScalar.i1", Attr::ReadOnly, i1, 192, &[q]);
        let front = self.s.m.cast(c, Cast::ZExt, front, i32t);
        let k31 = self.s.m.i32(31);
        let front = self.s.m.bin(c, Bin::Shl, front, k31);
        let geometry = self.s.m.bin(c, Bin::Or, geometry, front);
        let tbits = self.s.m.cast(c, Cast::Bitcast, t, i32t);
        let none = self.s.m.i32(u32::MAX);
        [instance, geometry, primitive, tbits].map(|v| self.s.m.select(c, hit, v, none))
    }

    /// (RT4, the compare mode) The walk's ray traced through the host's top level `k` as lifted
    /// and in variants; per lane the bits of [`vb`] (bit [`vb::COUNTED`]: the lane takes the walk).
    fn lift_verify_traces(&mut self, w: &LoopPlan, k: u32) -> Result<(V, [V; 4]), Why> {
        let tlas = self.s.root_rtas_handle(SLOT_TLAS - k as u8);
        let mut ray = Vec::with_capacity(7);
        for &v in &w.ray {
            ray.push(self.float_of(v)?);
        }
        let tmin = self.float_of(w.tmin)?;
        let guard = match w.guard_at {
            Some((b, i)) => self.guard(b, i)?,
            None => None,
        };
        let (tmax, origin, direction) = (ray[0], [ray[1], ray[2], ray[3]], [ray[4], ray[5], ray[6]]);
        // One query, traced again for each variant (a query's flags: these, ORed with each trace's).
        let entry = self.s.entry;
        let q = self.s.ray_query_allocate(entry, FORCE_OPAQUE | SKIP_PROCEDURAL_PRIMITIVES);
        const CULL_FRONT_FACING_TRIANGLES: u32 = 0x20;
        let cull = w.flags & (CULL_BACK_FACING_TRIANGLES | CULL_FRONT_FACING_TRIANGLES);
        let [alt1, alt2] = if cull == 0 {
            [CULL_BACK_FACING_TRIANGLES, CULL_FRONT_FACING_TRIANGLES]
        } else {
            [0, CULL_FRONT_FACING_TRIANGLES ^ CULL_BACK_FACING_TRIANGLES ^ cull]
        };
        let other = if w.mask == 0x80 { 0x40 } else { 0x80 };
        let first = ACCEPT_FIRST_HIT_AND_END_SEARCH;
        let c = self.cur;
        let (half, wide) = (self.s.m.f32(0.5f32.to_bits()), self.s.m.f32(1.05f32.to_bits()));
        let tmin_half = self.s.m.bin(c, Bin::Mul, tmin, half);
        let tmax_wide = self.s.m.bin(c, Bin::Mul, tmax, wide);
        let mut bits: Vec<(u32, V)> = Vec::new();
        let (h, _) = self.lift_rq_once(q, tlas, first | cull, w.mask, origin, tmin, direction, tmax, false);
        bits.push((vb::HIT, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | alt1, w.mask, origin, tmin, direction, tmax, false);
        bits.push((vb::CULL1, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | alt2, w.mask, origin, tmin, direction, tmax, false);
        bits.push((vb::CULL2, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | cull, other, origin, tmin, direction, tmax, false);
        bits.push((vb::MASK_OTHER, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | cull, 0xFF, origin, tmin, direction, tmax, false);
        bits.push((vb::MASK_ALL, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | cull, w.mask, origin, tmin_half, direction, tmax, false);
        bits.push((vb::WIDE_START, h));
        let (h, _) = self.lift_rq_once(q, tlas, first | cull, w.mask, origin, tmin, direction, tmax_wide, false);
        bits.push((vb::WIDE_END, h));
        let (h, t_any) = self.lift_rq_once(q, tlas, first, 0xFF, origin, tmin_half, direction, tmax_wide, true);
        bits.push((vb::ANY, h));
        // (round 2e) What that "anything" trace hit (for the samples of missed lanes): instance, geometry with the
        // front face in bit 31 (DXIL 192), primitive, t.
        let any = self.lift_committed(q, t_any.ok_or("lift")?, h);
        // The closest hit as lifted (no first-hit end), and where it lies in the range.
        let (h, t) = self.lift_rq_once(q, tlas, cull, w.mask, origin, tmin, direction, tmax, true);
        let t = t.ok_or("lift")?;
        let c = self.cur;
        // (round 2b) Which instance, geometry and primitive that hit is (DXIL 207, 209, 210), and its distance; (round
        // 2e) where it missed, what the "anything" trace hit.
        let closest = self.lift_committed(q, t, h);
        let c = self.cur;
        let hit: [V; 4] = std::array::from_fn(|k| self.s.m.select(c, h, closest[k], any[k]));
        let range = self.s.m.bin(c, Bin::Sub, tmax, tmin);
        let k01 = self.s.m.f32(0.01f32.to_bits());
        let eps = self.s.m.bin(c, Bin::Mul, range, k01);
        let near_start = self.s.m.bin(c, Bin::Add, tmin, eps);
        let near_start = self.s.m.cmp(c, pred::OLT, t, near_start);
        let near_start = self.s.m.bin(c, Bin::And, near_start, h);
        let near_end = self.s.m.bin(c, Bin::Sub, tmax, eps);
        let near_end = self.s.m.cmp(c, pred::OGT, t, near_end);
        let near_end = self.s.m.bin(c, Bin::And, near_end, h);
        bits.push((vb::NEAR_START, near_start));
        bits.push((vb::NEAR_END, near_end));
        // (RT4, round 2) The opacity what-if: a second query without FORCE_OPAQUE (a query's own
        // flags cannot be taken back by a trace), non-opaque triangles culled.
        const CULL_NON_OPAQUE: u32 = 0x80;
        let q2 = self.s.ray_query_allocate(entry, SKIP_PROCEDURAL_PRIMITIVES);
        let (h, _) = self.lift_rq_once(q2, tlas, first | cull | CULL_NON_OPAQUE, w.mask, origin, tmin, direction, tmax, false);
        bits.push((vb::OPAQUE_ONLY, h));
        let c = self.cur;
        let counted = match guard {
            Some(g) => g,
            None => self.s.m.bool(true),
        };
        bits.push((vb::COUNTED, counted));
        let i32t = self.s.t.i32;
        let mut word = self.s.m.i32(0);
        for (at, b) in bits {
            let x = self.s.m.cast(c, Cast::ZExt, b, i32t);
            let sh = self.s.m.i32(at);
            let x = self.s.m.bin(c, Bin::Shl, x, sh);
            word = self.s.m.bin(c, Bin::Or, word, x);
        }
        Ok((word, hit))
    }

    /// (RT4, the compare mode) At the start of a walk's exit block (IR block `b`): each lane that
    /// took the walk on a dispatch traced on hardware compares the walk's hit with ours; the
    /// wave's sums go to the counters of the walk (one lane adds them).
    pub(super) fn lift_verify_count(&mut self, b: usize) {
        let Some(lift) = self.lift.as_ref() else { return };
        if !lift.verify {
            return;
        }
        let Some(l) = lift.plan.loops.iter().position(|w| w.exit == b) else { return };
        let (index, live, bits) = (lift.plan.index, lift.plan.loops[l].live, lift.vbits[l]);
        let fail = |s: &mut Self, why: Why| {
            if let Some(x) = s.lift.as_mut() {
                x.broken.get_or_insert(why);
            }
        };
        let Some((bits, hit)) = bits else {
            return fail(self, "a walk's exit lowered before its preheader");
        };
        if self.twin.is_some() || l >= 4 || index >= 32 {
            return fail(self, "the compare mode in the paired form or past its counters");
        }
        let sw = match self.i32_of(live) {
            Ok(x) => x,
            Err(w) => return fail(self, w),
        };
        let c = self.cur;
        let i32t = self.s.t.i32;
        let (zero, one, yes) = (self.s.m.i32(0), self.s.m.i32(1), self.s.m.bool(true));
        let sw = self.s.m.cmp(c, pred::NE, sw, zero);
        let bit = |s: &mut Self, n: u32| {
            let k = s.s.m.i32(n);
            let x = s.s.m.bin(c, Bin::LShr, bits, k);
            let x = s.s.m.bin(c, Bin::And, x, one);
            s.s.m.cmp(c, pred::NE, x, zero)
        };
        let counted = bit(self, vb::COUNTED);
        let hw = bit(self, vb::HIT);
        let not = |s: &mut Self, x: V| s.s.m.bin(c, Bin::Xor, x, yes);
        let and = |s: &mut Self, x: V, y: V| s.s.m.bin(c, Bin::And, x, y);
        let agree = |s: &mut Self, x: V| {
            let d = s.s.m.bin(c, Bin::Xor, x, sw);
            let a = s.s.m.bin(c, Bin::Xor, d, yes);
            s.s.m.bin(c, Bin::And, a, counted)
        };
        let (no_sw, no_hw) = (not(self, sw), not(self, hw));
        let sw_c = and(self, sw, counted);
        let hw_c = and(self, hw, counted);
        let sw_only = and(self, sw_c, no_hw);
        let hw_only = and(self, hw_c, no_sw);
        let (c1, c2, mo, ma) = (bit(self, vb::CULL1), bit(self, vb::CULL2), bit(self, vb::MASK_OTHER), bit(self, vb::MASK_ALL));
        let (ws, we, any) = (bit(self, vb::WIDE_START), bit(self, vb::WIDE_END), bit(self, vb::ANY));
        let (ns, ne) = (bit(self, vb::NEAR_START), bit(self, vb::NEAR_END));
        let oo = bit(self, vb::OPAQUE_ONLY);
        let either_cull = self.s.m.bin(c, Bin::Or, c1, c2);
        let wide = self.s.m.bin(c, Bin::Or, ws, we);
        let no_oo = not(self, oo);
        let both = and(self, sw_c, hw);
        // The counters, in this order (`victory-gpu`'s `hwrt::verify` reads them so; round 2: true
        // hits, missed and extra apart, the opacity what-if). True misses = rays - the first three.
        let counts = [
            counted,
            both,
            sw_only,
            hw_only,
            agree(self, c1),
            agree(self, c2),
            agree(self, mo),
            agree(self, ma),
            agree(self, oo),
            and(self, sw_only, ma),
            and(self, sw_only, any),
            and(self, sw_only, wide),
            and(self, hw_only, no_oo),
            and(self, hw_only, ns),
            and(self, hw_only, ne),
            and(self, sw_only, either_cull),
        ];
        debug_assert_eq!(counts.len() as u32, super::super::shader::RT_VERIFY_COUNTERS);
        // Four counters a word, a byte each (a wave has at most 64 lanes), summed over the wave.
        self.s.flags |= super::super::shader::flags::WAVE_OPS;
        let mut sums = Vec::new();
        for four in counts.chunks(4) {
            let mut word = zero;
            for (j, &x) in four.iter().enumerate() {
                let x = self.s.m.cast(c, Cast::ZExt, x, i32t);
                let sh = self.s.m.i32(8 * j as u32);
                let x = self.s.m.bin(c, Bin::Shl, x, sh);
                word = self.s.m.bin(c, Bin::Or, word, x);
            }
            let (sum, unsigned) = (self.s.m.i8(0), self.s.m.i8(1));
            sums.push(self.s.op(c, "waveActiveOp.i32", Attr::NoUnwind, i32t, 119, &[word, sum, unsigned]));
        }
        let me = self.s.op(c, "waveGetLaneIndex", Attr::ReadOnly, i32t, 111, &[]);
        let lead = self.s.op(c, "waveReadLaneFirst.i32", Attr::NoUnwind, i32t, 118, &[me]);
        let is_lead = self.s.m.cmp(c, pred::EQ, me, lead);
        let gate = self.begin_guarded(Some(is_lead));
        let c = self.cur;
        let h = self.s.root_uav_handle(super::super::shader::SLOT_RT_VERIFY);
        let iu = self.s.m.undef(i32t);
        let base = (index as u32 * 4 + l as u32) * super::super::shader::RT_VERIFY_COUNTERS;
        let ff = self.s.m.i32(0xFF);
        for n in 0..counts.len() as u32 {
            let sh = self.s.m.i32(8 * (n % 4));
            let x = self.s.m.bin(c, Bin::LShr, sums[(n / 4) as usize], sh);
            let x = self.s.m.bin(c, Bin::And, x, ff);
            let byte = self.s.m.i32((base + n) * 4);
            self.s.op(c, "atomicBinOp.i32", Attr::NoUnwind, i32t, 78, &[h, zero, byte, iu, iu, x]);
        }
        self.end_guarded(gate, &[]);
        // (round 2b) A sample of each disagreeing lane (the first RT_VERIFY_SAMPLES of the dispatch): kind (1 extra:
        // our instance, geometry, primitive, t; 2 missed: the walk's hit value), walk and program.
        use super::super::shader::{RT_VERIFY_SAMPLE_AT, RT_VERIFY_SAMPLES};
        let swraw = self.i32_of(live).unwrap_or(zero);
        let c = self.cur;
        let disagree = self.s.m.bin(c, Bin::Or, sw_only, hw_only);
        let gate = self.begin_guarded(Some(disagree));
        let c = self.cur;
        let count = self.s.m.i32(RT_VERIFY_SAMPLE_AT * 4);
        let slot = self.s.op(c, "atomicBinOp.i32", Attr::NoUnwind, i32t, 78, &[h, zero, count, iu, iu, one]);
        let most = self.s.m.i32(RT_VERIFY_SAMPLES);
        let room = self.s.m.cmp(c, pred::IULT, slot, most);
        let inner = self.begin_guarded(Some(room));
        let c = self.cur;
        let k32 = self.s.m.i32(32);
        let at = self.s.m.bin(c, Bin::Mul, slot, k32);
        let first = self.s.m.i32((RT_VERIFY_SAMPLE_AT + 8) * 4);
        let at = self.s.m.bin(c, Bin::Add, at, first);
        let (k1, k2) = (self.s.m.i32(1), self.s.m.i32(2));
        let kind = self.s.m.select(c, hw_only, k1, k2);
        let tag = self.s.m.i32(0x8000_0000 | (l as u32) << 4 | (index as u32) << 8);
        let kind = self.s.m.bin(c, Bin::Or, kind, tag);
        let what = self.s.m.select(c, hw_only, hit[0], swraw);
        let void = self.s.t.void;
        let (m15, a4) = (self.s.m.i8(15), self.s.m.i32(4));
        self.s.op(c, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[h, at, iu, kind, what, hit[1], hit[2], m15, a4]);
        let k16 = self.s.m.i32(16);
        let at2 = self.s.m.bin(c, Bin::Add, at, k16);
        self.s.op(c, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[h, at2, iu, hit[3], hit[0], zero, zero, m15, a4]);
        self.end_guarded(inner, &[]);
        self.end_guarded(gate, &[]);
    }
}
