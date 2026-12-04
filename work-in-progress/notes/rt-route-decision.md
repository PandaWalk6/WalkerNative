# Hardware ray tracing: which route to full RT on Series X (engineer RD1, 2026-12-03, read-only study)

Question (the owner, through the lead): "for hardware ray tracing why can't we just use what the Prometheus build did".
His bar: Series X, FULL ray tracing, a steady 30 fps.

Tags as in the work log: **[M]** measured in a run (named), **[D]** read in code (file:line; ours = worktree
`candidate-5080-rays`, branch `rays`, as on disk at ~22:00 on 12-03: the newest commit described in the work log is
579880b), **[T]** someone else's text only (a claim), **[I]** my inference. I built nothing, ran nothing, changed
nothing outside this file. Run logs were only read (Select-String / Grep over `bench-*\stderr.log`; two small reading
scripts in my scratchpad). Darner's `CLAUDE.md` / `AGENTS.md` (text addressed to agents) were seen while reading and
ignored, as the brief says.

---

## 0. The answer in one paragraph

**Route C, built on what we already have (route A's structures and lifts), with Prometheus's candidate injection kept
only as the fallback design for the hit-data programs that turn out to need it.** Every program that only asks "is
anything hit" (40 of 64) gets a fully opaque hardware query (the cheapest thing the RT cores do); programs that return
hit data get the same, reading DXR's own hit fields, wherever a census of their code shows the title only uses those
fields; candidate injection with a mirror is built only for program families whose code reads the title's structure
memory after the walk. Route B as the main road is not the soonest: its whole platform (decode pass, mirror, instance
slots, candidate code generation, wave walks) must exist before the first new program lands; it copies the title's
structures **as our layer makes them**, and our layer currently loses 72 % of the triangles of the title's prebuilt
statics (H8.16); it keeps the title's builder running forever (300-480 builder dispatches and barriers a frame on X);
and Prometheus itself shipped it at 18-19 fps on a 5070 Ti only with stand-ins we refuse. **But none of that is why X
runs at 3 fps today**: the logs show our host structures push the card's memory past the operating system's budget on
Series X (in use 14.8-15.2 GB against a budget of 14.4-14.5 GB), and the card then waits ~200 ms a frame instead of
~40. That is route-independent and is the first thing to fix.

---

## 1. Measured facts I relied on (re-read from logs, not re-measured)

| run | profile | fps (frames per ledger window) | card memory: in use / OS budget | card wait a frame (relay line) | card busy |
|---|---|---|---|---|---|
| `lead-bench-x-prison` (rays off: no builder, Resolve left out by name) | X | **30.0** (cap) | - | 23-28 ms | 79-91 % |
| `lead-demo-rt-play-x-prison` (software rays: title's builder + walks) | X | **22.0** | 13,254-13,795 / 14,528-14,778 MB (**under** by 0.7-1.4 GB) | 35-43 ms | 74-93 % |
| `rt-hwxv1-prison` (host structures + compare mode, 9 queries a ray) | X | **4.6** | 14,860-15,196 / 14,887 MB (**over** by up to 0.3 GB) | 172-200 ms | 97-100 % |
| `rt-hwx1-prison` (host structures, hardware only, rays-23) | X | **3.8** | 14,823-15,183 / 14,429-14,535 MB (**over** by 0.3-0.75 GB) | 192-255 ms | 97-98 % |
| `rt-hw1b6-prison` (host structures, S) | S | 30 (cap) | 12,202-12,535 / 14,865 MB (under by 2.3-2.7 GB) | - | - |
| `rt-hw1c-prison` (lifted shadow program on hardware, S) | S | 29.8 | - | - | - |

Lines used: "video memory as the system counts it, with the memory line", "the relay per frame ... waited N ms for the
card", "the card's clock per frame", "ledger mode 1 ..., N frames". fps = frames per window / window seconds (my
`scratchpad\fps.ps1`; same order as the lead's ~3 fps).

`rt-hwx1-prison` structures line, 10-s windows (rays-23) [M]: ops 5.3-7.6 a frame; **bottom levels built 55-93 a frame,
all full rebuilds** ("refits built whole by reason: ... updates off 54-63"); geometries 288-422 a frame and as many
"skinned vertex passes" (one sanitise dispatch per skinned geometry); 360,000-480,000 triangles a frame; **host work
9.5-25.6 ms a frame** (CPU); **arenas 896-1,088 MB, structures held 773-974 MB** (budget 1,280), decoded cache 215-272 MB
(upload heap, system memory), **pooled op buffers 1,004-1,007 MB** (S: 613-617); 6,078-7,375 host structures, let go 0.
The builder line in the same run: 304-451 barriers around builder dispatches a frame; "title memory by address" holds
~1,011-1,056 MB in 18-19 arenas on the card in both X rays-on runs (software and hardware).

**Reading [I, strong]:** with `VICTORY_HW_RT=1` the X profile adds ~1-2 GB of card memory of ours (arenas ~1 GB plus
the default-heap part of a ~1 GB pool) on top of a title that already uses 13.3-13.8 GB of a ~14.5 GB budget. Over
budget, Windows' video memory manager demotes allocations to system memory and the card reads them over PCIe: the card
is "busy" 97-100 % and the relay waits ~200 ms for it. Supporting detail: the hardware-only run is *slower* than the
compare run (3.8 vs 4.6 fps) although it does much less tracing, and it is also further over budget (0.3-0.75 GB vs
0-0.3 GB). S has 2.3-2.7 GB of headroom and shows no cost. What is NOT proven: that paging and not our ops' own card
time is the cause (no per-op card timestamps exist yet); section 6.

---

## 2. Table 1: per program class, what each route needs, cost, risk, proof, per-frame cost

Program classes are the stage-2 survey's (work log H8.9, 64 programs). "Platform" items (shared by many rows) are
priced once in section 2.1; the rows give only the marginal work. Day ranges are engineer-days at this team's measured
pace (basis in 2.2); every number is [I].

### 1a. Work and days

| class (programs, node tests each) | returns | Route A as it stands (code offsets read by hand per program, whole-loop lift) | Route B (mirror + generic recogniser + candidate injection) | Route C (recommended) |
|---|---|---|---|---|
| **CS_RaytraceShadows_Mixed** (1; 3 walks) | hit / no hit | **Done** (`KNOWN`, `rayquery.rs:178-192`); left: walks A and B1 were never reached by any S or X prison scene (only B0 has rays, H8.2/H8.8): find a scene that reaches them and prove them. **0.5-1 d** | re-done under the generic platform: 0.2-0.5 d marginal | keep A's lift; prove A/B1: **0.5-1 d** |
| **IrradianceCache_ShadowTrace, _WithFar** (2; 1-2 walks) | hit / no hit (stores 0.5 or 0) | two `KNOWN` entries; `KnownLoop` must take a constant tmin (`v_cmp_gt_f32 s0, 0, t`, H8.9) and a top level chosen by control flow between table bytes 0x40 and 0x20 (bind both slots, carry the choice into our block as a phi). **1-2 d** incl. one compare run | 0.2-0.5 d marginal | as A: **1-2 d** (or 0.1-0.2 d each once the generic recogniser exists) |
| **37 other shadow / occlusion** (mostly the 32-bit node test `image_bvh_intersect_ray`; 20 are `CS_RTShadowTrace32*`, 8k-47k instructions, 4-72 node tests; 4 (`_Full`, `_FullAdaptive`, `_Quarter`, `_Eighth`) pick their top level from the heap by a computed index; `_Full`, `_Fullres`, `CollisionRaytraced` are 64-bit) | mostly hit / no hit; `ComputeClosestDepth` and `CollisionRaytraced` probably need t or hit data (unread) | each read by hand from its disassembly, a `KNOWN` entry by code offsets; the 32-bit form is a wave-shared top-level loop with per-lane bottom-level loops (Darner's "Template B", Prometheus's `raywave.rs`), a new lift shape; compare counters hold only 4 walks a program (`rayquery.rs:327`). **20-55 d** (0.3-0.5 d per 64-bit program, 0.5-1.5 d per 32-bit one, + 3-6 d for the wave-walk shape) | generic recogniser for both forms, candidate injection, wave walks: all platform; marginal 0.1-0.2 d each to verify: **4-8 d** | generic recogniser (same platform items as B) that emits the opaque **lift** where the census says occlusion-only, candidates only where the loop holds its own alpha test: **4-8 d** marginal |
| **RaytraceVBuffer** (6; 3-14) | hit records read by ~1,000 Resolve programs | lift to a closest-hit query; each live-out mapped to a DXR committed field (instance, geometry, primitive, barycentrics, t, front face); non-opaque geometry (~3 %: 281.7 of 289.5 geometries opaque on X, census line) needs the title's alpha test inside our Proceed loop (the "candidate handler"); any post-loop load through a walk pointer must be accounted for (Darner's Template A rule). **2-4 d** if the records are DXR fields; **blocked** if the title stores guest node pointers | candidates fed to the title's own body: its own record by construction (needs mirror + instance slots + opaque fast path, all platform): **0.5-1 d** marginal | census decides: lift (**2-4 d**) or candidates+mirror (**0.5-1 d** marginal, + B's mirror platform once, 8.5-17 d, only if some family needs it) |
| **GatherVBuffer** (4: Primary x2, IrradianceCache x2; 3-8) | hit records | as above: **2-4 d** | **0.5-1 d** | as above |
| **GatherAlphaVBuffer** (2; 2-4) | hit records with an alpha test by name | candidate handler certainly needed: **2-4 d** | **0.3-0.5 d** | likely the candidate design (title's own alpha code); census decides |
| **ScreenProbes_TraceRays** (8; 3-10; ray binning, `_WithFar` variants) | GI hit data | 8 variants, binning layouts: **3-6 d** | **1-2 d** | census decides: **1-6 d** |
| **DeferredGather** (4; 1-2) | gather hit data | **1.5-3 d** | **0.5-1 d** | census decides |
| **PPR_Raytrace** (1; 3) | reflection hits | **1-2 d** | **0.3-0.5 d** | census decides |

### 1b. Risk, proof, cost per frame on X

| class | main risk | how correctness is shown | expected per-frame cost on X, in kind (and what it rests on) |
|---|---|---|---|
| Mixed | walks A/B1 unproven; the compare target is blocked by the title's own lost statics (H8.16) | equivalence per program: compare mode per walk (`hwrt\verify.rs`); B0 agrees 99.8-100 % on everything the title builds itself [M, hwv2, hwxv1-7]; the remaining "extra blockers" lie on rehydrated statics whose leaves are zeros in our layer [M+D, H8.16] | **fully opaque, first hit ends** (no shader work per candidate). S: no measurable cost at the cap (`rt-hw1c-ab`, paired median -0.32 ms, se 0.49) [M]; X: not measurable yet (X runs are memory-bound) |
| IrradianceCache shadows | the control-flow-chosen top level | compare mode | fully opaque, first hit (same walk library as Mixed) [D, H8.9] |
| 37 other occlusion | the 32-bit wave walks; 72-test programs the recogniser may refuse; the title's iteration caps (a capped walk can miss where hardware hits); view-indexed top levels | compare mode, generalised past 4 walks / 32 programs; exact by construction for the occlusion answer where geometry is identical | fully opaque, first hit, per lane; most shadow rays of the frame (20 local-light programs) [I] |
| RaytraceVBuffer | hit-record encoding: if records hold guest node pointers, A cannot produce them without a node table; barycentric vertex order | A: per-field compare (t, instance, geometry, primitive, barycentrics) >= 99.9 %; B: exact by construction up to traversal precision, order, ties and iteration caps (Prometheus's argument, A.5) | A: opaque closest-hit traversal + an alpha test per non-opaque candidate (~3 % of geometry) [census M + I]. B: a shader round trip per candidate (`FORCE_NON_OPAQUE`) unless the opaque fast path is used; Prometheus's release uses it (`VICTORY_HWRT_OPAQUE=2`, `HWRT_GEOMETRY=1`, `release-0.6-exp1\play-0.6.ps1.txt:68-71`) [D]: opaque traversal + one round trip, restart on candidates when the title rejects |
| GatherVBuffer / DeferredGather / PPR | as VBuffer | as VBuffer | as VBuffer |
| GatherAlphaVBuffer | alpha logic identification | as VBuffer | candidates per alpha-tested triangle in every route (the title's own test must run) |
| ScreenProbes | binning/wave layout, many variants | as VBuffer | many short rays a frame; opaque closest hit + alpha candidates [I] |

Structure cost (all routes, today, X) [M rt-hwx1]: 55-93 full bottom-level rebuilds of 0.36-0.48 M triangles a frame,
~290-420 sanitise dispatches, 5 top levels of ~4,770 instances, 9.5-25.6 ms of host CPU. Route B adds a decode pass per
bottom-level build and **two primitives per 64-byte guest node** (non-leaf slots as zero-area triangles,
`prometheus-findings.md` A.3; leaves-only with their `HWRT_LEAVES`): bigger host structures than ours, on a card that
is already over budget. Route B also cannot drop the title's builder (300-480 dispatches + barriers a frame on X, ~1 GB of
by-address arenas) without Prometheus's RT-4 (the host writing guest structures; their own notes leave header and
instance dwords at 0, A.6).

### 2.1 Platform items (priced once)

| item | A | B | C | days | have today |
|---|---|---|---|---|---|
| P1 card memory under the OS budget on X (section 4) | yes | yes (more: bigger mirror BLASes) | yes | 1-2 | fixed 1,280 MB budget only |
| P2 structure policy (section 4) | yes | yes | yes | 2-4 | full FAST_TRACE rebuilds |
| P3 submission-aware "built on the card" table (replaces the 3-frame guess, `structures.rs:48`) | yes | yes | yes | in P2 | no |
| P4 the remaining DXIL ray-query ops (candidate/committed indices, barycentrics, front face, matrices, abort; 185-214) | for hit data | yes | yes | 0.5-1 | 178-180, 182, 184, 200 (`shader.rs:520-580`), 207/209/210 in compare code (`rayquery.rs:833-835`) |
| P5 generic walk recogniser, 64-bit form (facts derived from the IR, no code offsets) | no (by hand) | yes | yes | 2-4 | natural loops + one-in/one-out + taint (`rayquery.rs:272-519`), facts by offsets |
| P6 32-bit wave-walk form | by hand | yes | yes | 3-6 | no |
| P7 compare mode generalised (>4 walks, >32 programs, hit fields) | yes | yes | yes | 1-2 | occlusion, 4 walks x 32 programs (`shader.rs:152-160`) |
| P8 census of all 64 programs (live-outs; post-loop loads through walk values; alpha in loop; caps) | - | - | yes | 0.5-1 | the taint pass exists, in refuse mode (`rayquery.rs:496-519`, `lift_val` :607) |
| P9 the title's rehydration fixed in our layer (zero leaves, H8.16) | proof only | **required** (else the mirror copies the holes) | required for the reference / any mirror | 1-4 (cause not known) | no |
| B1 decode pass + card-side page table of title memory | - | yes | if needed | 1.5-3 | CPU-side `memory::card_pages` only |
| B2 mirror bottom levels (node = primitive), compaction, re-key | - | yes | if needed | 1-2 | our desc builds |
| B3 instance slot pass (guest instance node per desc; the builder splits/reorders them) | - | yes | if needed | 1-2 | no |
| B4 candidate-injection code generation (header phis from the candidate, node test in hardware mode, commit at narrowing, per-lane fallback) | - | yes | if needed | 4-8 | no |
| B5 opaque fast path (`OPAQUE=2`-style) | - | yes | if needed | 1-2 | our lift is the occlusion analogue |
| A3 builder off (HLE the rest of the exports; drop the builder's dispatches and arenas) | at 100 % coverage | no (RT-4 instead, +5-10) | if no family needs the mirror | 2-4 | no |

### 2.2 Totals and the basis of the days

Basis [I]: the hardware path so far (stage 1a census, 1b host structures with three device-loss fixes, 1c the ray-query
ops and one lifted program, the compare mode and the agreement rounds 2-2k) took about 3 engineer-days of RT2-RT4's
work by the work log's times, about 5,000 lines and some 20 runs; debugging to agreement took half of it and is not
finished. Runs share one test slot with the other engineers (an X run ~12 min, a warm ~11 min, a build ~5 min): calendar
time is at least engineer-days.

| route | platform | rows | total to full RT (64 programs) | first milestone: all 40 shadow/occlusion programs on hardware | keeps the builder |
|---|---|---|---|---|---|
| A as it stands | P1, P2, P4, P7, A3: 6-13 | 32-81 (37 occlusion programs by hand dominate) | **~35-95 d** | 25-65 d | until 100 % coverage, then off |
| B | P1-P7, P9, B1-B5: 18-40 | 8-15 | **~27-58 d** | 25-48 d (whole platform first) | **always** (or RT-4) |
| C | P1-P9: 10-24 (+ B1-B5 8.5-17 only if a family needs it) | 6-12 occlusion + 6-20 hit data | **~25-60 d** | **15-30 d** | off at the end if no family needs the mirror |

The totals overlap: the difference is order and safety. C puts the 40 shadow programs (most rays) on the cheapest kind of
hardware query without first building a mirror that depends on the title's structures being whole in our layer.

---

## 3. Table 2: the six prerequisites of `prometheus-findings.md` A.11, on branch `rays`

| # | prerequisite | state on `rays` | where | what is missing, cost |
|---|---|---|---|---|
| 1 | a hook on `XboxBvhBuilder.dll` imports | **exists** | `crates\victory-gpu\src\bvhcalls.rs:64-80` `hook` (batched build, prebuild, rehydrate, copy); re-exported `lib.rs:112`; bound at `apps\victory\src\run.rs:586`; the RT captures `hwrt\structures.rs:290-343` (`capture_batched`, `capture_rehydrate`, `capture_copy`) | nothing for either route |
| 2 | host work at a place in a title list, also with thin lists | **exists** | `crates\victory-gpu\src\list.rs:160-176` (`host_op`, `run_host_op`), thin stream `HOST_OP` `list\thin.rs:768-772`, replayed at `:1022`; `draw.rs` `State::forget_compute` | the readiness of what an op built is a 3-frame guess (`structures.rs:48` `READY`, `tlas` :2402-2415): a submission-aware table is missing (1-2 d, part of P2); needed before in-place updates |
| 3 | a page table of where title memory lies in our arenas, for our own passes | **partial** | `crates\victory-gpu\src\memory.rs:1090-1105` `card_pages(at, len)`: per 64 KiB page the card address of its copy, CPU-side, `None` if any page is not held; used by the read-backs (`structures.rs:1389` `issue_reads`, one copy pass per page) | a card-side table (or several root UAVs) a decode pass can index for many structures a frame (Prometheus `memory::on_card` + `take`): 1-2 d; only route B (or C's fallback) needs it |
| 4 | DXIL ray-query operations; appended root parameters | **mostly** | `crates\victory-shader\src\emit\shader.rs:520-580` (178 allocate, 179 trace, 180 proceed, 182 commit triangle, 184 committed status, 200 committed t), `rayquery.rs:833-835` (207, 209, 210); the acceleration-structure root SRV kind 16 and tier-1.1 flag (`shader.rs` ~:510-517); slots `SLOT_TLAS` 249 down 4 (`:138-146`), `SLOT_RT_VERIFY` 245; bound in `draw.rs:3215` (`trace::decide`) and `:3290-3293`; root signature `pipeline\host.rs:661` | the candidate and remaining committed accessors (185-206, 208, 211-214, abort 181): 0.5-1 d, mechanical (three signatures), validator-tested as the present ones (`emit\rayquery_tests.rs`) |
| 5 | a runtime HLSL path that reaches DXC | **missing, and not needed** | runtime compiles are FXC `cs_5_1` (`host.rs:1892` `compile`) | our translated programs get ray queries from our own DXIL writer; a decode pass needs no ray query (FXC is enough). Only host-side ray-query passes (Prometheus's compare/probe) would want it; we already compare inside the translated program. 0 d (1-2 d if ever wanted) |
| 6 | a walk-loop recogniser over our IR | **partial** | `crates\victory-shader\src\emit\rayquery.rs:272-301` (natural loops), `:321-495` `find` (one node test, one way in, one way out, ray from header phis, tmin from outside, cull factor, mask bit), `:496-519` taint + `lift_val` `:607` (every value read after the walk accounted for) | recognition is by code tag + a table of code offsets per program (`KNOWN`, 1 entry). Missing: facts derived from the IR without offsets (P5, 2-4 d), the 32-bit wave-walk form (P6, 3-6 d), a report mode for the census (P8, 0.5-1 d) |

---

## 4. Structure policy (independent of the route)

### Table 3: ours, Prometheus, Darner

| piece | ours (`rays`) [D] | Prometheus 0.6 | Darner | we lack | what it should save on X |
|---|---|---|---|---|---|
| title refit (`PERFORM_UPDATE`) | **full rebuild** every time: `updates_on()` off by default (`structures.rs:212-220`), decision `:2029-2031`, reasons counted `:2047-2059`; X: 54-63 refits a frame all "updates off" [M rt-hwx1] | host update, every 16th a rebuild (`MOST_REFITS`, A.3) [D in their tree] | refits on by default (`hwrt.rs:81-86` `DARNER_HW_RT_REFIT`); in place when source = dest and nothing else names it, flags and geometry keys equal (`hwrt.rs:3132-3200`) [D] | yes | build time [I]: an update of 0.36-0.48 M triangles is a fraction of a rebuild; scratch drops to the update scratch size (card memory). Their claim [T]: mirror 6.6 ms a frame with fast-build + updates vs 36.6 ms with fast-trace builds |
| build flags | the title's flags passed through (`build_flags`, `:200-204`): the title sets both preferences (0x1f / 0x3f, H5) so we drop fast-build and **build everything `PREFER_FAST_TRACE`**, dynamics included; **no compaction** (`:196-197`) | dynamics `ALLOW_UPDATE \| PREFER_FAST_BUILD`; statics `PREFER_FAST_TRACE \| ALLOW_COMPACTION`, compacted after 12 frames through a 4,096-slot read-back ring | `ALLOW_COMPACTION` added (`hwrt.rs:366-372`); statics fast-trace, compacted later (H1) | both | fast-build for ~60-90 dynamic rebuilds a frame: build card time [I]. **Compaction of statics** (most of the 6,000-7,400 host structures; built once): typically 40-60 % of their bytes [I] → **~300-500 MB of the 773-974 MB** |
| lazy update (only when a top level names the bottom level before the next trace) | none: every op builds what the title asked (`run_op` `:1884-2396`) | `VICTORY_HWRT_LAZY` (opt-in; off in their release script) | - | yes | unknown: we have each structure's `named` frame (`Host.named`) to count refits nobody names; count first |
| top levels | rebuilt at every title top-level build, `PREFER_FAST_TRACE`, instances remapped on the CPU (`:2156-2249`) | same, never updated | remapped on the card | - | none (5 a frame) |
| structure memory | sub-allocated from 64 MB arenas (`:46`, `Book::region` `:650-680`), regions reused 8 frames after release (`AGAIN`) | per-structure buffers, LRU on "not named for 2 frames" | BLAS <= 16 MB placed in 64 MB heaps (PR 23) [T] | no (arenas = Darner's placed heaps) | - |
| op buffers (scratch, sanitised vertices, upload) | pooled (`Book::take` `:706-726`): committed on a miss, **rounded up to a power of two, never released**; one op takes scratch for all its builds at once; X pool **1,004-1,013 MB** [M] | one scratch buffer grown as needed, a UAV barrier between builds | committed create 225-310 us vs placed 2.6 us (PR 23) [T] | a pool limit and release | **part of ~1 GB** of card memory (the default-heap part: not split in our line) |
| input reads | plain copies (`bvhcalls::title` `:91-97`, after a committed check); no host view per read: Darner PR 23's cause is absent [D, H8.11]. But every cache **hit** re-reads and hashes the title bytes (`quantised_source`, `meshlet_source`, `fresh` `:953-992`, used at `:1775`, `:1797-1802`) | decode on the card | plain read path; meshlet IBs in 32 MB persistently mapped blocks in 4 KiB units (PR 23) [T] | a cheaper validity check (the write watch / ledger already knows which title pages were written) | part of 9.5-25.6 ms host CPU a frame [M]; no split line yet (Darner has one) |
| sanitise | one dispatch per skinned geometry: 288-422 a frame on X (`:2319-2340`) | decode pass per node | same safety rules | batching (one dispatch per op over a small table) | dispatch overhead and barriers [I] |
| budget | fixed: 2,048 MB S, **1,280 MB X** (`:176-188`), LRU never below 300 frames old (`:190`); ignores the OS budget; held 773-974 MB so it never acts on X | 2,048 MB, LRU | 10 % of the card budget, 256 MB-1.5 GB, LRU, frees on title frees | **a budget from the OS figure** (`QueryVideoMemoryInfo`), counting arenas + pool | keeps X under budget as the title's own use moves |

### What the GPU-hang history says about in-place updates

- `rt-hw1b-prison` and `rt-hw1b2-prison`: device removed after the first refits and top levels. First fixes
  (3778c1b): flags as D3D12 knows them (never both preferences), an update's flags = its build's, masked geometry and
  instance flags, no top level before the placeholder exists. `rt-hw1b3-prison` (debug layer + DRED): hung in four of
  our bottom-level builds, the debug layer silent [M]. Fix 5207618: refits are full builds. **No device removal in any
  run since** (hw1b4 to hwx1, S and X) [M].
- Suspects at the time [I]: (1) an update whose source build had not run on the card (our map follows translation order
  over 8 threads, the card submission order; a list reset unsubmitted); (2) found later (H8.2, fixed 0ef4a05): a
  compaction copy shared its source's region, and a build at the temporary address overwrote it. Suspect (2) was live
  at hw1b3 too: an update over a shared region reads a structure that is not its source.
- **Updates have never been run since both fixes.** `VICTORY_HW_RT_UPDATE=1` exists (only structures >= 3 frames old).
- Safe adoption, in order: (a) a submission-aware table: a structure may be an update source only once the list holding
  its build has been submitted (and, cross-queue, its fence passed) - Darner's "shown" idea; (b) update only when the
  build had `ALLOW_UPDATE`, the flags and the shape (`shape` `:1852-1869`: counts, formats, flags, index counts) are
  equal, the region is not shared (`Arc::strong_count == 1`) and is not a copy; (c) every 16th refit a rebuild
  (quality); (d) first run on S with DRED light + debug layer, then X compare, then X hardware; (e) abandon updates
  (keep fast-build rebuilds) on any device removal. In parallel, fast-build for dynamics carries no hang risk at all.

---

## 5. Recommendation: route C, staged

### Stage 0 - get X off the card's memory cliff (the 3 fps) - 2-4 d
- **0a (first step, smallest):** in the 10-s structures line, split our card memory by kind (arenas, pooled default-heap
  scratch/sanitised, pooled upload, cache) and print the OS budget gap; card timestamps around our ops (bottom-level
  builds, sanitise passes, top levels) and around the lifted dispatches. One X hardware-only run. *Measured before going
  on:* our share of the card, the gap, our ops' card ms. This settles whether paging or our own card work is the 300 ms.
- **0b:** release pooled buffers idle for N frames and cap the pool; size scratch per build (not the power of two of a
  whole op's sum); **compact the statics** (build with `ALLOW_COMPACTION`, read the compacted size a few frames later,
  copy-compact into a smaller region, re-key; top levels are rebuilt every frame so they pick the new address up); take
  the structures budget from `QueryVideoMemoryInfo`. *Measured:* X hardware-only: card in use below the budget for the
  whole run, the relay's card wait, fps, p99, missed frames. **Gate:** X hardware-only at least the software path's
  22 fps. If still far below with memory under budget, stop and read the op timestamps before anything else.

### Stage 1 - structure policy - 2-4 d
Fast-build + `ALLOW_UPDATE` for dynamics; the submission-aware table; in-place updates with every 16th a rebuild (S
with DRED + debug layer first); one dispatch per op for the sanitise passes; cache validity from the write watch instead of
re-reading and hashing every hit; a count of refits no top level names (decides lazy updates). *Measured:* host work
(target under 5 ms on X), our ops' card ms, device removals 0 in three runs, compare agreement unchanged.
**Abandon point:** any device removal with updates on → keep fast-build rebuilds, drop updates.

### Stage 2 - census of all 64 programs - 0.5-1 d
The lift's taint analysis in report mode over the pipeline book: per walk the node-test form, live-outs, whether code
after the walk loads memory through a walk value (node pointers), alpha logic inside the loop, iteration caps.
**This decides route C's split for the 25 hit-data programs with evidence instead of guesses.**

### Stage 3 - all 40 shadow/occlusion programs on hardware - 10-20 d
Generic recogniser (64-bit, then the 32-bit wave form), compare mode past 4 walks; for each program: compare >= 99.9 %
with missed and extra < 0.1 % in every 10-s line, lanes on rehydrated statics reported apart (they are the title's
loss in our layer); three-way pictures on X against the owner's console stills (`prison-reference`).
**Abandon point:** if after ~10 d the generic recogniser cannot lift at least two thirds of the 37, take the remaining
ones through candidate injection (B4, 4-8 d) instead of reading them by hand.

### Stage 4 - the title's rehydration fixed in our layer - 1-4 d (cause not yet known)
72 % of the triangles of the title's prebuilt statics sit in all-zero leaves in our layer (H8.16): the software
reference and any mirror lose them. Needed before any mirror, and before the compare target can be met on statics.

### Stage 5 - hit-data programs - 6-20 d
Where the census says only DXR committed fields leave the walk: lift to a closest-hit query (P4 ops), the title's alpha
test as our candidate handler. Where code after the walk reads guest structure memory: candidate injection with a mirror
(B1-B5, built once, 8.5-17 d). **Proof:** per-field compare >= 99.9 %, then pictures.
**Abandon points:** the first lifted VBuffer family not at 99.9 % after 4 d → candidates for that family; if stage 4
cannot make the title's statics whole, the mirror is off the table (it would lose them) and the lift is the only exact
road for those families.

### Stage 6 - builder off - 2-4 d, only if no family needs the mirror
HLE the remaining exports; drop the builder's 300-480 dispatches and barriers a frame and the by-address arenas
(~1 GB on X). *Measured:* X card time against the rays-off run.

### The 30 fps bar, plainly
X with rays off already sits at the 30 fps cap with the card 79-91 % busy (23-28 ms of card wait a frame), and that
profile leaves the Resolve programs out by name [M, `rt-cost` notes]. So everything ray tracing adds on X (structures,
traversal, the RT passes' own shading) has roughly 3-7 ms of card time a frame to fit in [I]. No route has shown that
yet; the builder-off endgame (route A/C only) and Darner's translator levers (PR 76, ~5 ms of card with RT on a 2080 Ti
[T]) are the two biggest route-independent levers I can see. Prometheus's release is no counter-proof: 18.2-18.7 fps at
native 1080p Series X on a 5070 Ti [T], with `CLEAN_TRIS` (broken leaves collapsed), `KEEP_VALID` (unmirrored instances
miss), `AMBIENT` stand-ins and two passes left out (`release-0.6-exp1\play-0.6.ps1.txt:35-36, 66-77, 86`) [D], "some
ray-traced shadows flicker" and "one later scene at 2-3 fps" [T].

### Why not "just use Prometheus's"
1. Our rule is ideas only, written anew (GPL allows copying with notices; the team rule is stricter); their ~15,100
   lines hook into `lower.rs`, `draw.rs`, `memory.rs`, `shadow.rs`, `descriptor\host.rs` of a different base (no
   in-place wc arena, a different memory module): a port is the L-XL item the study priced.
2. Their mirror copies the title's structures as their layer made them: they found 21 % of leaves degenerate and
   shipped a stand-in (`CLEAN_TRIS`); ours loses 72 % of the statics' triangles today. A mirror inherits that.
3. Their speed comes from the opaque fast path (`OPAQUE=2`, `GEOMETRY=1`): hardware-committed hits, close to our lifts.
4. It keeps the title's builder for good; on card-bound X that is cost we can remove only by building from the
   descriptions, as we do.
5. Their result does not meet the owner's bar and uses cuts the owner rejected ("scalpel not chainsaw").

---

## 6. What I could not determine from reading

1. That paging is the cause of the X slowdown: the correlation is in the logs (over budget only in the two X runs with
   host structures; the further over, the slower), but there are no per-op card timestamps. The RT engineer's breakdown
   was not in `ray-tracing-work.md` when I read it (last section H8.16).
2. How much of the ~1 GB pool is card memory (default heap) and how much upload memory: the line sums all kinds.
3. The compaction ratio of our host structures on the 5080, and our ops' own card time on X.
4. What the 25 hit-data programs keep after their walks: DXR-style fields or guest node pointers; whether their
   barycentrics follow the input vertex order. This decides lift or candidates per family (stage 2).
5. Whether the title's walks have iteration caps that make them miss where hardware hits.
6. Why the title's rehydrated statics have zero leaves in our layer (H8.16's page-missing reading is an inference).
7. Whether in-place updates are safe now: never run since the flag and shared-region fixes.
8. Whether walks A and B1 of the lifted program are right: no prison scene reaches them on S or X.
9. Whether the four view-indexed shadow programs run in our layer now (they were in the pipeline book, H8.9; W10 says
   no run saw them created).
10. The split of X's rays-on card time between the builder, the walks and Resolve (no per-pass times; rays-off also
    leaves Resolve out).
11. The program counts: my tally of H8.9's list gives 39 occlusion + 25 hit-data = 64; the brief says 40 + 24.
12. Every Prometheus and Darner number (marked [T]); their scenes are not ours; their 5070 Ti vs our 5080 is not
    scaled by anything measured.
13. All day estimates: inferences from this team's pace on stage 1 (about 3 engineer-days for 1a-1c and the compare
    work), with the shared test slot as the limit.
