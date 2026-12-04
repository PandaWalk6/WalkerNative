# Upload hooks: the game tells us at the moment it uploads (engineer U1, 2026-12-01 evening)

## HAND-OVER (kept current; read this first)

**NOTE from I5 (2026-12-02, lead's decision): black objects with BOTH hooks + the checks; for this lane.** Open world, S:
`up-both1-s-ow` (uploads-6) has a solid black GRILL at 5950 (section 10 called it clean); `all-gate-s-ow` (all-1 = this
branch merged with line + pipes-ahead, everything on + checks) has the near deck-rail posts solid black at 1450-2048.
Short all-1 runs (180 s): off, both hooks without checks, everything on without checks, off + checks, both hooks +
checks: none black; up-cbon1 / up-on1 (one hook + checks): none. So 2 of 3 runs with both hooks + checks, 0 of 6
others; draw and input not named (needs a reproducing run with target dumps). Full table: integration.md section I5.5.

**U5 HAND-OVER (2026-12-02 ~18:55). STOPPED; nothing of mine runs or waits. Section 13.**
- **Branch `hv1-free` 19cd97b = folder views-writer-5** (on da53aae): `VICTORY_VIEW_SLOTS_TEX=1` (H-V2; default off;
  needs `VICTORY_VIEW_SLOTS_FREE=1`). Nothing pushed or merged.
- **The textures' memory [D, sure: high]:** 0x1443c4830(bytes) = whole 64 KiB pages of the page allocator
  0x14221b9e0 as GPU-view addresses, called only by the texture streamer 0x140122ce0 (full size) and its
  sub-allocator 0x14034bc70 (whole pages, or one-size blocks of 4-96 KiB pieces). Frees: 0x1403716a0 (the
  sub-allocator's), then 0x14041dbe0 -> **0x144f8f330, the page free every whole-page free passes**.
- **H-V2:** the four calls of 0x1443c4830 go through a wrapper that classes the pages PHYSICAL; an entry stub at
  0x144f8f330 clears them. Title threads only.
- **`up-hv2-s-city` (one verify run) [M]: every gate passes.** MISSES 0 / 233,148; untold PHYSICAL changes 0; title
  faults PHYSICAL at the fault 0 (virtual 58), none into H-V2 slots; stale 0, gate FAIL 0, THE BUG 0, left out hook
  0, ERROR 0; shirt print right (4000, 8000, 11000).
- **Coverage [M]: the slot look now applies to 18.3 of 20.6 looks a frame (89 %; was 2 %)**: "same" 11.8 (1.06 MiB
  of digest saved), "changed" 6.45. The rest (2.35) are extents the layer computes past a streamed texture's real
  allocation. 9 "same" over virtual-only changes in the run come from the same over-long extents (13.2: fix before live).

**U4 HAND-OVER (2026-12-02 ~16:20). STOPPED; nothing of mine runs or waits. Sections 10 (A), 11 (B), 12-12.3 (C).**
- **Branches (nothing pushed or merged):**
  - `upload-hooks` **f7d94be** = uploads-7: uploads-6 + `VICTORY_VB_CENSUS=1` (diagnostics only).
  - **`hv1-free`** (new, cut from `views-writer` 9df4e35; worktree `candidate-5080-views-writer`, now on that branch):
    - 9c242d7 = views-writer-3: H-V1F, `VICTORY_VIEW_SLOTS_FREE=1`;
    - **da53aae = views-writer-4**: + `VICTORY_VIEW_SLOTS_KEEP=1` + the unclassed looks' split.
    - All default off.
- **A [M]:** both hooks together (uploads-6) pass every gate in the open world and the prison: told stale 0, gate FAIL
  0, THE BUG 0, pool K1-K3 0, pool never below 96 free, pictures right. With 5.3: all three scenes.
- **B [M]:** no vertex/index class of its own is left. IB binds are 98 % in the arena; VB binds 89 % in the arena or
  pool C; the section is never bound as VB/IB. ~15 binds a frame lie in cached GPU memory (old path; ≤ 0.05 ms on the
  submitting thread for that whole class). Its existing hook is `VICTORY_TOLD_DYN_VERTS` (0x14517a290): item 4 of
  section 7.
- **C [D, M]:**
  - H-V1's free is 0x144f8ed40(ctx, M). H-V1F is built and safe: three city runs, 0 untold PHYSICAL changes,
    MISSES 0.
  - Every title metadata store hit a slot that was VIRTUAL at the store (187 faults). Per-slot classes are usable.
  - KEEP changes nothing (maps never cleared a class once H-V1F clears at the free).
  - **96-97 % of the slot look's ranges have NO classed page: their texture memory is never told.** It comes from
    an allocator other than 0x14014c640. Candidates: 0x14034bc70 / 0x1443c4830, GPU-view pages from the page
    allocator 0x14221b9e0 (12.2). Stopped there, as asked.
- **Not settled:** the road view's dark patches in `up-hv1f-s-city` 8000 / 9000 (no control exists, 12.3); B in the
  city and the prison with the switch; which writer owns the cached VB/IB blocks.

**U3 HAND-OVER 2 (2026-12-02 ~13:10). STOPPED; nothing of mine runs or waits. Read section 9.**
- `VICTORY_TEX_SLOT_LOOK=verify|1` built (branch `views-writer` **9df4e35** = folder **views-writer-2**; default off).
  `up-vw2-s-city` (verify): checks clean, shirt print right in frames 4000/8000/11000 at full size.
  - **MISSES 0**, but the restricted look applies to only 1.7 % of the 19.9 looks a frame over memory shown twice:
    98.3 % have a 4 KiB page with no H-V1 class.
  - **Gate "0 untold changes in a physical slot" FAILS: 4.** They are title metadata stores (destructor vtables,
    a Release) into slots H-V1 classes physical, so its classes go stale.
  - Not worth or safe to go live; H-V1 needs a class cleared at the resource's free and kept across the queued map.
  - Card ruled out again (0 changes with no fault and no tell on 16 pages).

**U3 HAND-OVER (2026-12-02 ~12:45). Read section 8.** (stage 1; superseded by the line above)
- **Question:** who writes untold bytes into texture pages of the title's streaming views. **Answer [M]: the title's
  CPU through the CPU view, not the card** (`up-vw1-s-city`: 0 changes with no fault and no tell on 7 watched pages;
  53 changed 4 KiB pages by title stores, 464 by our told memcpy hooks, 26 by our kernel writes). **Not texel bytes
  [D]:** every named store is object metadata (destructors 0x1420bb920 / 0x1408b7c30 / 0x14019a900, AddRef leaf
  0x1450289c0, flag leaf 0x144e9d800, pointer table 0x1455d1330, placement 0x144da6330) into slots of small streamed
  records inside a texture's computed extent.
- **Recommendation:** no tell at these writers (chainsaw: ~340 stores a frame, open-ended destructors); instead the
  textures' and views' looks count only physical slots by H-V1. One verify run needed first (section 8).
- **State:** branch `views-writer` (worktree `candidate-5080-views-writer`) at **b429b6d** = folder **views-writer-1**,
  `VICTORY_VIEWS_WRITER=1` (diagnostics, default off). Nothing pushed or merged; no hook built.

**U2 FINAL HAND-OVER (2026-12-02 04:20). STOPPED; nothing of mine runs or waits.**
- **State:** branch `upload-hooks` (worktree `candidate-5080-uploads`) at `1475055` = folder **uploads-3**; nothing
  pushed or merged. `VICTORY_DE_AFTER=verify|1` (default off), `VICTORY_DE_AFTER_KEEP` (build default
  `0x1435a3d17,0x14325f24b`; **use `0x1435a3d17,0x14325f24b,0x144e31ddb`**, proven on the city and the open world, 4.3-4.4).
- **Correctness [M]:** verify (4.1-4.4); `=1` on the city with the told and card checks and pictures (4.5): stale 0,
  THE BUG 0, no broken picture.
- **Timing [M]: no valid pair.** Both city pairs (4.6, 4.7) have arms that made start-up pipelines in play past
  +20 s (3 of 4 arms, both settings; not this lane's), so by the lead's rule neither counts. Their warm-line meters
  agree: D/E's told path on the submitting thread -0.60 ms a frame (mean of 2), drain -0.15, publishing -0.09, D/E
  read as told -58 %, the card stage unchanged (send runs and word pairs +10 %).
- **Not done:** a valid timing pair (needs both arms warm by +20 s), the open world and the prison at `=1`, a
  same-build =0 control with the checks, Subrender's told-at-write hook (would let 0x1435a3d17 off the list), item 2.
- **To repeat a pair:** `after-warm.ps1 up-tm<N>-s-city 600 fault-sites\tools\up\tm{0,1}-s-city.set uploads-3
  bench-saves-city`; check warmth with `python -I fault-sites\tools\up\warmwin.py <labels> --from 20 --to 600`, then
  `python fault-sites\tools\r4\pairtime.py <off> <on>` (default --warm 20) and `census.py` per arm.

**U2 FINAL HAND-OVER (2026-12-02). U2's session ends here; a successor takes the next class. Nothing of mine runs or
waits. Read section 7 ("what is left of the goal") first.**
- **Branch `upload-hooks` (worktree `candidate-5080-uploads`) at `113e1a6` = folder uploads-6** (every switch below in
  it, all default off; the keep list's default = the proven four sites). Nothing pushed or merged; the lead merges.
- **Done and gated [M]:** `VICTORY_DE_AFTER=1` (E told after its bytes; keep list `0x1435a3d17,0x14325f24b,
  0x144e31ddb,0x1435a41e3`) passes in the city, the open world and the prison (4.5, 4.8-4.10); `VICTORY_CB_PLACE=1`
  (constants 256-aligned and bound in place) passes in all three (5.2, 5.4); both together pass in the city (5.3).
  Gates: told check stale 0 and gate FAIL 0 (but one FFX window in `up-on1-s-city`), card check THE BUG 0, pool
  K1-K3 0, pictures clean, the pool never below 96 free pages of 216.
- **Meters, city [M]:** D/E read as told 36.0 -> 14.8 MiB a frame; fills 17.4k -> 5.1k a frame, fill ms 1.92 -> 0.88;
  ring entries 19.3k -> 13.9k; drain 2.11 -> 1.52 ms; D/E's told path on the submitting thread -0.60 ms (two
  check-free pairs). No valid timing pair (4.6-4.7: start-up pipelines built in play).
- **Item 3 (`VICTORY_SUBRENDER_TELL=verify`):** 0x1435a41e3 to 0 in both scenes; 0x1435a3d17 still ~0.2-0.3 KiB a frame (6.2).

**U2 HAND-OVER (2026-12-02, after the lead's next stage: items 1-3).** (superseded by the final hand-over above)
- **Branch `upload-hooks` (worktree `candidate-5080-uploads`) at `349e272` = uploads-5**; uploads-4 = 456b4a0 (items 1+2),
  uploads-3 = 1475055 (item 1). Nothing pushed or merged.
- **Item 1, `VICTORY_DE_AFTER=1` (E told after its bytes):** gates pass in the city, open world and prison with
  `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3` (4.5, 4.8-4.10).
- **Item 2, `VICTORY_CB_PLACE=1` (the 12 constant uploaders 256-aligned, table constants bound on the pool's copy):**
  verify 0 different bytes (5.1); `=1` in the city passes (5.2): fills 17.4k -> 5.0k a frame, fill ms 1.92 -> 0.88; the
  pool never below 103 free of 216 pages. Open world and prison at `=1` not run.
- **Both hooks together, city (5.3):** gates pass; fills 5.1k a frame, D/E read as told 36.0 -> 14.8 MiB.
- **Item 3, `VICTORY_SUBRENDER_TELL=verify` (6, 6.1):** built and run in the open world: 0x1435a3d17's
  missed-then-never -99.75 % but not 0 (stays kept); 0x1435a41e3 unproven (needs the prison).
- **Not done:** CB_PLACE in the open world and prison; any timing (pairs held until the start-up pipeline compiling is
  explained); item 3's residual and its `1`.

**U2 (03:55): the lead's go-ahead for ONE more city pair, reversed order:** `up-tm1b-s-city` (=1) then
`up-tm0b-s-city` (=0), the same sets (`tm1-s-city.set`, `tm0-s-city.set`), through `after-warm.ps1`; the same cut as
4.6. If either arm makes pipelines in play past +20 s the pair is INVALID (the window is not moved).

**U2 FINAL HAND-OVER (2026-12-02 03:45). STOPPED; nothing of mine runs or waits.** (superseded by the line above)
- **State:** branch `upload-hooks` (worktree `candidate-5080-uploads`) at `1475055` = folder **uploads-3**; nothing
  pushed or merged. `VICTORY_DE_AFTER=verify|1` (default off) with `VICTORY_DE_AFTER_KEEP` (default
  `0x1435a3d17,0x14325f24b`; **use `0x1435a3d17,0x14325f24b,0x144e31ddb`**, the list both scenes' verify proved: 4.3-4.4).
- **Done [M]:** verify city/OW (4.1-4.4); `=1` + told/card checks + pictures on the city (4.5: stale 0, THE BUG 0, no
  broken picture); one city timing pair (4.6: quiet, not paced; warm window +70..+213 s: median 40.0 -> 39.3 ms,
  p99 71.7 -> 69.4, over 50 ms 21.1 -> 18.9 %; D/E's told path on the submitting thread 2.12 -> 1.56 ms; card stage
  unchanged 2.53 -> 2.54; D/E read as told 34.8 -> 15.3 MiB). One pair: not yet called a gain.
- **Not done / not verified:** repeat pairs (both arms warm from the start: the =1 arm made 1,240 pipelines until
  +67 s), the open world and the prison at `=1` (checks, pictures, timing), a same-build =0 control with the checks,
  Subrender's told-at-write hook (would let 0x1435a3d17, ~1 MiB a frame re-read 6 times, leave the list), item 2.
- **Next (the lead's word needed):** 1-2 more city pairs (`after-warm.ps1 up-tmN-s-city 600 tools\up\tm{0,1}-s-city.set
  uploads-3 bench-saves-city`, order 0 then 1, a warm-up run of each set first if the cache is cold), then the open
  world: `=1` with the checks and pictures, then pairs.

**U2 (03:15): the lead's go-ahead for ONE city whole-run timing pair** on uploads-3, order 0 then 1, through
`after-warm.ps1` (sampler beside each): `up-tm0-s-city` (`tools\up\tm0-s-city.set` = base + `VICTORY_REFCLASS=1;
VICTORY_AB=20,VICTORY_NOOP_PHASE`) and `up-tm1-s-city` (`tm1-s-city.set` = the same + `VICTORY_DE_AFTER=1;
VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb`); no checks, no ALLOC_SITES, 600 s, bench-saves-city.
Read with `python fault-sites\tools\r4\pairtime.py up-tm0-s-city up-tm1-s-city` (TIME cut: both arms to the same
second) and census.py per arm. No open world, no second pair without the lead's word.

**U2 STOPPED (2026-12-02 03:05), option 1 done, waiting for the lead's word.** `=1` with the kept sites
`0x1435a3d17,0x14325f24b,0x144e31ddb` ran once on the city (4.5): told check stale 0 (gate FAIL in 1 window of 142,
FFX let-offs, not D/E), card check THE BUG 0, no broken picture in 9 frames read at full size (2 matched views of the
skinned player close up); D/E read as told 36.0 -> 15.9 MiB a frame, ring entries 19.3k -> 14.0k. Moving but not
failing: E "in flight at the check" 2.8 a frame (0.4-0.6 elsewhere), card check K3 in exempt E ~2-3x; D/E sends in
more, smaller runs (376 runs / 38k word pairs against 286 / 13.5k). Not done: timing pairs (what they need: 4.5 and the
report), the open world and the prison at `=1`, Subrender's told-at-write hook, item 2.

**U2 (2026-12-02 01:36): the lead's go-ahead for option 1.** uploads-3 = commit `1475055` (sha256 e7084a26...ba7950c):
`VICTORY_DE_AFTER_KEEP` (default `0x1435a3d17,0x14325f24b`; `none`; a list grows by the value) keeps today's hold
for those sites under `=1` and keeps them out of verify's set. Steps: (1) `up-dev3-s-city` = city verify on uploads-3
(`tools\up\dev3-s-city.set`), per site; any site outside the list with missed-then-never above 0 is added; (2) only
then `up-on1-s-city` = `=1` from the start with `VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1` and captures at the
control's frames (`tools\up\on1-s-city.set`; control: `captures-up-census2-s-city`, bench-build-2, the same frames
2000..14000 and powers of 2: frame 2000 the player close, 8000 player and pedestrians). Not now: Subrender's
told-at-write hook, the prison, timing pairs, item 2.
**02:02:** step (1) done (4.3): one more site, **0x144e31ddb, added: list `0x1435a3d17,0x14325f24b,0x144e31ddb`**.
The OW was not provably covered by uploads-2's top-16 lines, so **`up-dev3-s-ow`** (uploads-3, `dev3-s-ow.set`) is
queued; `up-on1-s-city` (`on1-s-city.set`, the 3-site list) runs only after it shows 0 outside the list.
**02:45: `up-dev3-s-ow` (4.4): missed-then-never outside the 3-site list = 0 B over the whole run** (the line's
all-site total). The list covers the city and the open world. **`up-on1-s-city` queued** (uploads-3, `=1` from the
start, `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb`, told + card checks, captures at the control's
frames into `captures-up-on1-s-city`; control `captures-up-census2-s-city`).

**U2 STOPPED HERE (2026-12-02 01:35), waiting for the lead's word.** (superseded by the line above) Verify ran on the city (uploads-1) and the
open world (uploads-2); prison not run. **MISSES are not 0 in either scene: `=1` has run nowhere.** What they are:
section 4 (4.1 city, 4.2 open world by allocation site); the open-world census: section 1.3. In short: (1) every
miss in a frame's used span is written back by the title within 1-6 drains (7+: 3 KiB a frame of one site), which is
the console contract; whether a submission reads those bytes in between cannot be seen by verify (only `=1` with
the told and card checks and pictures can); (2) **two sites are never written back** for part of their
allocations: **0x1435a3d17** (Subrender 0x1435a3b80's top e1 block, 0x1435a3d12; 348 KiB a frame never written
back, 153 KiB a frame of it found changed) and **0x14325f24b** (39 KiB, 12 KiB changed); under `=1` those bytes would
never reach the card. Every other site: 0.0 KiB a frame missed-then-never. Proposals (lead's choice): `=1` with the
hold kept for those two sites; or a told-at-write hook for Subrender's skipped write-back (0x1435a49db is skipped when
`[r14+0xa4]&4`, re-ring-hooks-spec 1c) [I]. Then the `=1` told/card/picture run.

**U2 status (2026-12-01 23:50, the three verify runs queued at 23:49 in that order; U1's session ended with the planned restart at 23:26).** The lead's go-ahead (U2
brief, narrowed at ~23:40 for the owner's usage allowance): build `VICTORY_DE_AFTER` (verify and `1`), run verify
on the city, the open world and the prison, read MISSES and the open-world census, hand over, report, STOP. NOT in
scope without the lead's word: the `=1` picture run, timing pairs, the design of item 2, the crittrace walk (skipped:
it would hold a build lock for >30 min, which blocks other lanes' timing tests).
- **Built:** commit `69c9cdf` on `upload-hooks` (worktree `candidate-5080-uploads`) = folder **`uploads-1`**
  (sha256 70d8cd0e...c4f045b8; diag + diagnostics; target dir `target\uploads`; build script `tools\up\build.sh`,
  log `tools\up\build-uploads-1.log`). Code: `ledger\deafter.rs` (new), hooks in `ledger.rs` (told_src's left-out
  branch, the drain), `ledger\wide.rs` (ring stub's `1` skip, `in_e`, `ring_place`), `shadow.rs` (take_told /
  compare_in pass `de`).
- **What verify measures [D, my code]:** a set of E's ring allocations (entries 1-3, region E) not yet written back,
  filled at each drain, emptied by every tell after the bytes or at the write into E drained (the CLWB/memcpy tells
  left out inside the thread's last block are pushed with bit 55 for the set only, never published). A wide take's
  bytes that REALLY differ (byte compare) inside the set are MISSES. Because one take reads all told C/D/E (one raw
  view), a frame's bottoms are taken before that frame's own write-back job; so misses are split: **in the used span
  of their entry's current copy** (frame still being filled: expected, the console GPU cannot read them before the
  write-back either) vs **AFTER ITS FRAME** (copy flipped away or outside the used span: the risk of `1`). Also:
  missed pieces' write-back lateness, "never written back" (superseded / aged out after 400 drains), write-back
  histogram of all allocations, samples (ring place, allocation site with `VICTORY_LEDGER_ALLOC_SITES=1`, copy).
  Log line: `ledger DE_AFTER (mode 2 ...)` every 5 s.
- **Verify runs** (set files `tools\up\dev-s-{city,ow,prison}.set` = `base.set` + `VICTORY_DE_AFTER=verify;
  VICTORY_LEDGER_ALLOC_SITES=1;VICTORY_AB=20,VICTORY_NOOP_PHASE`, OW also `VICTORY_REFCLASS=1` for the census; 600 s,
  series-s, build uploads-1): `up-dev1-s-city` (bench-saves-city), `up-dev1-s-ow` (bench-saves-mandy), `up-dev1-s-prison`
  (bench-saves). uploads-1 is a new exe: its first run of each scene may be cold (pipelines being made); census
  counts use warm windows only, and its ms carry the verify's own cost (not a timing figure).
  Queue: `powershell -NoProfile -ExecutionPolicy Bypass -File fault-sites\tools\up\uprun.ps1 <label> 600 fault-sites\tools\up\dev-s-<scene>.set uploads-1 <saves> series-s`.
  Read: `Select-String bench-<label>\stderr.log -Pattern 'DE_AFTER'`, `"left out hook"`, `ERROR`; OW census:
  `python fault-sites\tools\up\census.py up-dev1-s-ow`.
- **City result (`up-dev1-s-city`, uploads-1, 00:21-00:34): MISSES NOT 0** (section 4). Interim sent to the lead
  00:50. The queued uploads-1 OW and prison runs were WITHDRAWN (my waiters stopped, 00:52).
- **uploads-2** = commit `13b5700` (sha256 d6a06ec1...04ee1529d): verify attributed by allocation site (line
  `ledger DE_AFTER verify by allocation site`, bytes per 5 s: alloc, never written back, missed, missed after its
  frame, missed-then-never, missed-then-written-back, of it 7+ drains late); lost verify pushes kept aside.
  Summing tool: `python -I fault-sites\tools\up\de_after.py <label>`.
- **`up-dev2-s-ow`** (uploads-2, `dev2-s-ow.set` = dev-s-ow.set, bench-saves-mandy, through `after-warm.ps1`,
  sampler `th\machine-up-dev2-s-ow.txt`; ran 01:06-01:23; complete, exit 0, 0 "left out hook", 0 ERROR): the open-world
  verify by site (4.2) + the OW census (1.3, `tools\up\census-up-dev2-s-ow.txt`). Prison NOT run (lead's word needed).

**U1 status (23:25, before the owner's PC restart at ~23:30):** first deliverable nearly done; NOTHING built, no hook
built (the lead's go-ahead is needed before any hook). Branch `upload-hooks` has no commits of mine (no source change
yet: nothing to commit; all my files are in `fault-sites\upload-hooks.md` and `fault-sites\tools\up\`).
- **City census DONE:** counts `up-census-s-city` (LOADED, counts only) and timing `up-census2-s-city` (warm, ~1
  processor of desktop load) with its refclass trace walk: section 1.1 and 1.2a. **Open world NOT done**: both OW runs
  (`up-census-s-ow`, `up-census2-s-ow`) were still queued and are lost with the restart.
- The `crittrace.py` walk of `up-census2-s-city` (stage/cause table: fills on the path, the drain, the relay on the
  chain) was still running at 23:25 (python, 13.6 GB, started 22:56) and dies with the restart. Restart it (heavy,
  only through safe-build; it reads the whole 3.7 GB trace and takes >30 min; add `--until 330` to cut it):
  `powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Who U1 "cd /e/crash/victory-scarlett-5080-runs/fault-sites/tools && python crittrace.py up-census2-s-city --skip 150 --until 330 > /e/crash/victory-scarlett-5080-runs/serial-traces/up-census2-s-city.crit.txt 2>&1"`
- **Requeue the open world** (timing run with the sampler, only when no `victory.exe ... warm` exists; bench-build-2 has
  never run the open world, so its first OW run may be cold: run `up-census-s-ow` first as warm-up + counts):
  `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\up\after-warm.ps1 up-census-s-ow 600 E:\crash\victory-scarlett-5080-runs\fault-sites\tools\up\census-s-ow.set bench-build-2 bench-saves-mandy`
  then
  `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\up\after-warm.ps1 up-census2-s-ow 600 E:\crash\victory-scarlett-5080-runs\fault-sites\tools\up\census2-s-ow.set bench-build-2 bench-saves-mandy`
  (a label that already has a bench folder cannot run again: if `bench-up-census-s-ow` exists, change the label and
  the trace/capture paths in a copy of the set file). Read: `python fault-sites\tools\up\census.py <label>` and
  `bash fault-sites/tools/up/walk.sh <label> 150` through safe-build.
- **Current answer, "which class first": D/E (graphics buffer regions D/E: per-draw data, skinning matrices), told
  after the bytes** (section 3, `VICTORY_DE_AFTER` with a verify mode): all its hooks exist; the waste is the
  allocation tell's 6-drain hold (36 MiB read a frame for 6.1 MiB changed in the city); trace upper bound ~1.3 ms of the
  front stage + up to ~0.8 ms of the drain on the submitting thread; the tells' cost stays on the title's threads.
  Second: constants at the D3D12 CBV placement (256 B) in the ~12 title constant uploaders, to end 17,400 CPU fills a
  frame (1.9 ms meter, ~70 % pool). Third (not a title hook): an O(1) "nothing new" answer for streaming views (1.30
  ms of path, 96 % of 1,754 looks find nothing). Textures (2.50 ms of path) are T6's.
- The relay (read-backs) is on the chain only through the submitting thread running its landing jobs while it waits
  for helpers (0.48 ms a frame walked) and waiting for flights it reads from (0.71 ms stage); its own 4.7 ms of
  landing is beside the submitting thread [M, up-census2-s-city walk].

- Branch `upload-hooks` (worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-uploads`) at b594187
  (= bench-build). No commits of mine yet. No build yet (builds go to a NEW folder `uploads-N` via safe-build.ps1).
- My tools: `fault-sites\tools\up\` (`uprun.ps1` = run.ps1 with a set file; `base.set` = the full bench configuration;
  `census-s-city.set`, `census-s-ow.set`).
- Census runs (bench-build-2, full configuration + diagnostics only: `VICTORY_REFCLASS=1`, `VICTORY_CRIT_TRACE`,
  `VICTORY_AB=20,VICTORY_NOOP_PHASE` for 20-s phase lines (a no-op switch name, as engineers P and I used: nothing
  toggles; it also makes run.ps1 treat the run as a timing test, so no build runs beside it), captures every 2000th
  frame from 2000):
  - `up-census-s-city` (bench-saves-city, 600 s), trace `serial-traces\up-census-s-city.bin`
  - `up-census-s-ow` (bench-saves-mandy, 600 s), trace `serial-traces\up-census-s-ow.bin`
  - (21:54) The priming processes were gone by 21:53 (earlier than the lead's 22:45 estimate), so `after-warm.ps1`
    queued both census2 runs at once; `tx-v4-s-city` was in the game then. Each run's sampler file says whether
    anything else loaded the machine.
  - (22:28, the lead) `up-census2-s-city` moved up (runs after `th-zb1-s-city`); `up-census2-s-ow` stays in its turn.
    REPORT as soon as the city timing census is read (do not wait for the open world's). For each class: (1) the title
    function(s) that would tell us instead, (2) where the tell's cost lands, (3) an upper bound in ms a frame on the
    submitting thread FROM THE TRACE; and say whether the relay is ever on the frame's critical chain.
    Walks: `powershell -File fault-sites\tools\safe-build.ps1 -Who U1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/up/walk.sh up-census2-s-city 150"`.
  - **LOADED RUNS (the lead, 21:51): `up-census-s-city` (21:37-21:50) ran beside PB2's pipeline priming (`pipes-1\
    victory.exe warm --used --store --jobs 4` and 4 `warm --these` children, from 21:42:33, until about 22:45). Its
    COUNTS (looks, bytes, told/discovered, writers) are valid; its ms / thread-ms are loaded and must NOT be reported
    as a class's cost. No per-process sampler ran beside it.** It was also cold for its first ~6 minutes (400-1,400
    pipelines being made: bench-build-2 had not run the city before).
  - `up-census-s-ow` (queued 21:33, still waiting at 21:52) will run loaded too: counts only, and it warms the open
    world's pipelines for bench-build-2. `th\machine.ps1` (30 s) was started beside it (`th\machine-up-census-s-ow.txt`).
  - The two warm repeats `up-census2-s-city`, `up-census2-s-ow` (set files `census2-s-*.set`) were WITHDRAWN at 21:52
    (their waiters stopped by me) and re-armed at 21:58 through `up\after-warm.ps1`, which waits until no
    `victory.exe ... warm` process exists, then starts `th\machine.ps1` beside the run and queues it (log
    `up\after-warm-<label>.log`). These two are THE timing census (one city, one open world). If my session is gone
    and they never ran, start the same command line again (`after-warm.ps1 <label> 600 <set> bench-build-2 <saves>`).
  - Queued from this session in the background (`uprun.ps1`). If a waiter died, requeue with
    `powershell -NoProfile -ExecutionPolicy Bypass -File fault-sites\tools\up\uprun.ps1 <label> 600 fault-sites\tools\up\census-s-<scene>.set bench-build-2 <saves> series-s`.
- Read them with `python fault-sites\tools\up\census.py <label>` (meters over warm 5-s windows) and
  `python fault-sites\tools\crit_refclass.py <label> --skip <s>` (the path by class from the trace).

Tags: **[M]** measured (run named), **[D]** read in code or disassembly, **[I]** inferred.

## 0. Two corrections to the brief's premise [D, M]

- **"6 ms on read-backs" is not on the submitting thread.** The frame line's "copying back" is the relay thread's
  landing time (`victory-relay`, `Host::relay_land`, `copy_back(0, landing.elapsed())`, host.rs ~6019); the log says
  so itself ("the frame line's "copying back" is its time; "settles" above are waits of other threads for it"). The
  submitting thread meets read-backs only where it waits for flights (0.3-0.6 ms a frame in the city) [D, M].
- **"9 ms on buffers" is mostly told copying, not discovery.** The frame line's "copies" is the submitting thread's
  wall time over the refreshes of host copies (`PREPARING[0]`, wide jobs counted as wall time). Kernel askings are
  down to ~19-23 a frame (0.4-0.5 ms of kernel time on ALL threads); the rest is reading/comparing/copying bytes the
  title TOLD us about (D/E, views, textures hashed) and waiting for the helper threads that do it [M].
- **The constants pool needs no new hook to be told:** pool C is told exactly, once, at its list's submission (round
  30, `VICTORY_LEDGER_SUBMIT_TELL`: 16.7-24k blocks a frame published in ~123-132 joined runs) and copied by the card
  straight out of the title's memory (`VICTORY_POOL_PULL`: 4.2-6.2 MiB in ~183-218 runs a frame, recorded in 0.28-0.34
  ms). What constants still cost the submitting thread is a SECOND CPU copy ("fills", section 2 #2), because a D3D12
  CBV needs a 256-byte base and the title's constant blocks are 16-byte aligned [D: draw.rs `root_view`, table CBVs].

## 1. Census

### 1.1 City, counts (`up-census-s-city`, bench-build-2, full configuration; LOADED: counts only) [M]

Warm 1-s lines only (0 pipelines being made; the last ~5.5 minutes of the run), medians / means a frame.

| class (memory) | writer(s) | told or discovered | looks a frame | bytes a frame |
|---|---|---|---|---|
| **D/E** (graphics buffer regions D, E: per-draw data, skinning matrices, slabs) | ring 0x140031e30 via 0x144e333d0 / 0x144e319c0 (allocation), CLWB helper 0x144e4b670 (after the bytes), memcpy/memset imports, D index builder 0x144f3f640, list writer 0x144e4b690 | **told**: 6,762 ranges at allocation (5.27 MiB, each held 6 drains), 2,375 CLWB (4.74 MiB, after), 356 memcpy (0.61 MiB), 3,622 index (0.17 MiB), 540 list | 13 parts (5 take nothing) | **read as told 28.6 MiB to find 4.77 MiB changed (17 %)**; sent 4.73 MiB in 219 runs + 15.4k word pairs |
| **streaming views** (CPU/GPU views of physical pages: streamed meshes, records) | DirectStorage completions (ours), our writes, the title's hooked tells into ring entry 0's copy | **told** (journal-fed: 7,600 4-KiB parts noted a frame) | **1,633 parts, 1,579 (97 %) take nothing** | 3.5 GB of ranges looked at, 4.2 MiB taken (0.7 MiB into card copies; sampled ~70 % unchanged) |
| **textures** (title textures in view memory) | DirectStorage (ours), our copies into title memory, mappings (T's census, textures-told.md 1) | **discovered** (write watch + hash) | 263 refreshed (all hashed) | uploads ~0.5 MB |
| **pool C** (constants, per-draw descriptor tables) | pool cores 0x144d9d9a0/0x144e3cc00 (P1-P3), upload_cb 0x144d9f500/0x144d9f1f0 and ~10 other constant uploaders, table fill 0x144d9efd0 | **told at submit, pulled by the card** | 14 parts (13 nothing) | pulled 4.16 MiB in 183 runs; **CPU fills of 16-byte-aligned constants: 10,600 a frame, 4.1 MB** (all classes; pool C ~70 % of fill bytes by CC's sampled meter, card-copies.md 1) |
| cached GPU memory (heaps 0/4) | chunk tables 0x144dbd700/0x144dbda30, memcpy outside pool/D/E bounds, ~15 single sites (round 32) | **discovered** (kernel askings) | 65 parts, 18.9 askings (48 MiB asked) | 0.33 MiB taken |
| D/E holes (D fixed region, entries 0/4/5) | 0x1450ebad0 index appends (fixed region), CPU-only scratch, GPU sites | **discovered** (guards) | 13 parts, 5.4 guard faults | 0.22 MiB taken |
| elsewhere | - | discovered (copied whole) | 229 clean looks | 0.13 MiB |
| FFX upload | FidelityFX DLL's memcpy imports | told, whole | 1 | 0.08 MiB |
| wc arena (in place) | title, lock windows | **nothing to do** (the arena is card memory) | 6,957 refresh steps skipped | 0 |
| told bookkeeping | (the ledger) | - | 16.6 drains, 13.7k ring entries (10.7k left out inside their thread's last block), 4.3 MiB new | - |
| read-backs (relay thread) | the card's writes landed into title memory | - | 16.7 flights in 13.4 landings | - |

### 1.2a City, TIMING (`up-census2-s-city`, bench-build-2, full configuration + diagnostics only; warm: 118 of 118 frame lines with 0 pipelines being made; other processes 0.9-1.3 processors by `th\machine-up-census2-s-city.txt` (the desktop: SignalRgb 0.4, OBS, audio); 0 "left out hook", 0 ERROR) [M]

Frame line median 43.5 ms (warm 20-s phases: median of phase medians 42.5 ms at ~7.5k draws); trace walk (600 frames
after 150 s): mean 42.7, median 39.5. Meters, submitting thread, ms a frame: asking the write watch 4.6 (of it the
ledger drain 3.9), the lists' steps 15.3 (refreshes 6.7; copies and fills 1.7), copies in the card's memory 2.9,
sending 1.6, under flights 0.7, waiting for flights 0.6. Step meter: 17,400 CPU fills a frame (6.6 MB): host steps'
flushed fills 1.43 + tail 0.23 + fill ticks 0.26 = 1.9 ms. Told cost 4.28 (drain rest 1.78, tick+feed 0.89, copies'
told path 1.26, net 0.34); ledger: 19.3k ring entries a frame (15.9k left out inside their thread's last block),
drains 2.11 ms. D/E: 9,098 allocation tells (6.45 MiB, held 6), 3,893 CLWB (5.69 MiB), 821 memcpy (0.88 MiB), 4,325
index (0.20 MiB), 976 list; **read 36.0 MiB as told for 6.1 MiB changed (17 %)**; D/E's told path 3.11 thread-ms,
2.30 on the submitting thread; publishing 1.08. Views: 1,754 parts, 1,689 (96 %) nothing; 5.1 MiB taken (1.0 into card
copies). Textures 271 refreshed (9.0 thread-ms). Cached GPU memory 20.4 askings (51 MiB). Pool pulled 5.45 MiB in 196
runs (0.31 ms). Relay (own thread): 4.7 ms landing a frame.

**Trace walk, the path by class** (`serial-traces\up-census2-s-city.refclass.txt`): "refreshes ahead of writes" 7.82 ms
walked = textures 2.50, **D/E 1.55**, **views 1.30**, planning and the rest 1.09, **relay landings run here 0.48**,
clean looks 0.20 + in-stage outside parts 0.24, D/E holes 0.15, cached 0.07, elsewhere 0.01, pool 0.01. "Copies in the
card's memory" 2.91 = the list 1.82 + taken 0.55 + the rest 0.54; sends by class: **D/E 5.46 MiB in 275 runs + 12.5k
pairs: taken 0.44 + list 1.39 ms**, views 0.94 MiB (0.28), cached 13 runs (0.16). Other stages walked: the lists'
steps 6.96, gathering what to ask about (the drain) 3.74, sending 1.64, waiting for flights it reads from 0.71, under
flights 0.70, asking 0.63.

### 1.2 City, timing reference until the census2 runs are read (superseded by 1.2a): `r3-pic-s-city` (engineer R5's, sections-12 = bench-build
minus the BCPack decoder commits; the same configuration + `VICTORY_REFCLASS=1` + captures every 250 frames; QUIET: other
processes 0.4-1.1 processors by `th\machine-r3-pic-s-city.txt`) [M], warm lines, medians, ms a frame on the submitting
thread (diagnostics build, 960x540): frame 42.0; asking the write watch 4.2 (of it the ledger drain, "finding what to
ask", 3.5); the lists' steps 15.5 (refreshes 7.0 in 17 flushes of ~6,000 steps, 4,170 known to copy nothing; copies and
fills 1.7); copies in the card's memory 2.9; sending 1.6; title bytes under flights 0.7; waiting for flights 0.6.
- told cost (the ledger's own line): drain rest 1.52, tick+feed 0.80, the copies' told path 1.58, net 0.33: 4.28.
- **D/E's told path: 3.71 thread-ms a frame, 2.50 ms of it on the submitting thread (34.5 MiB read as told for 5.9
  MiB changed); publishing the drains' segments 0.94 ms.**
- **Fills: host steps' flushed fills 1.38 + the tail 0.22 + fill ticks 0.24 = ~1.8 ms** (15,500 fills, 5.9 MB).
- Refresh classes, submitting thread's own share (thread-ms all threads): textures 1.24 (8.4), D/E 1.54 (3.6), views
  0.97 (6.5), cached 0.04 (0.3), D/E holes 0.11 (0.3), elsewhere's clean looks 0.40.
- relay: 4.5 ms landing a frame on its own thread (the frame line's "copying back").

### 1.3 Open world, COUNTS (`up-dev2-s-ow`, U2, uploads-2 = bench-build + DE_AFTER verify; full configuration + `VICTORY_DE_AFTER=verify;VICTORY_LEDGER_ALLOC_SITES=1;VICTORY_REFCLASS=1`; 98 warm 1-s lines of 118) [M]

**Counts only: its ms are NOT a class's cost.** The verify's set work runs in the drain on the submitting thread
(drain 11.2 ms a frame here against ~3.7 without it), so the frame line (44.5 ms, ~9,100 draws) and every stage
time carry it. Medians / means a frame (`tools\up\census-up-dev2-s-ow.txt`):

| class | told or discovered | looks a frame | bytes a frame |
|---|---|---|---|
| **D/E** | told: 8,849 ring allocation tells (4,638 KiB, held 6 drains), 4,534 CLWB (3,735 KiB), 447 memcpy (491 KiB), 4,676 index (219 KiB), 1,175 list (13 KiB) | 11 parts (5 take nothing) | **read as told 26.8 MiB for 4.4 MiB changed (16 %)**; sent 4.33 MiB in 216 runs + 9.2k word pairs |
| streaming views | told (journal: 9,633 4-KiB parts noted) | **1,331 parts, 1,294 (97 %) take nothing** | 3.1 GB of ranges looked at, 5.4 MiB taken (0.30 into card copies) |
| textures | discovered (write watch + hash) | 305 refreshed | (T6's lane) |
| pool C | told at submit (29.5k blocks, 6.36 MiB, 156 joined runs), pulled by the card | 12 parts (11 nothing) | pulled 6.4 MiB in 214 runs |
| cached GPU memory | discovered (kernel askings) | 75 parts, 22 askings (55.7 MiB) | 0.39 MiB taken |
| D/E holes | discovered (guards) | 11 parts, 8.9 guard faults | 0.16 MiB taken |
| elsewhere / FFX | discovered / told whole | 2 parts (236 clean answers) / 1 | 0.13 / 0.07 MiB |
| wc arena (in place) | nothing to do | 3,937 clean answers | 0 |
| told bookkeeping | ledger | 17.6 drains, 19.8k ring entries (17.7k left out inside their thread's last block) | 6.5 MiB new |
| read-backs (relay) | - | 17.6 flights in 14.7 landings | 5.7 ms landing on its own thread |

Against the city (1.1/1.2a): the same shape. D/E re-reads ~84 % of what it reads (city 83 %); views find nothing in
97 % (city 96 %); more ring allocation tells (8.8k against 9.1k city) for fewer bytes (4.6 MiB against 6.5).

## 2. Ranked list (draft; ceilings are COST now, not removable cost; diagnostics build, 960x540)

**Trace upper bounds (up-census2-s-city walk, ms a frame on the submitting thread's path):** D/E front class 1.55
(re-reads ~80 % of its bytes → ≤ ~1.3) + its card sends 1.83 (stay) + its share of the drain's 3.74 (publishing 1.08 by
meter; ≤ ~0.8 removable); streaming views 1.30 (≤ ~1.2 with an O(1) answer); textures 2.50 (T6); cached 0.07 + its
askings; fills: not split in the refclass walk (meter 1.9 ms; needs the crittrace walk's "steps: a host step").
The table below still quotes the meter figures of the quiet reference.

Upper bounds below are the class's measured cost on the submitting thread in the quiet city reference (1.2) and the
share a hook could take away; what really goes is only known from a whole-run pair (switch on from the start).
Where a tell's cost lands is said for each (native-uploads-budget.md: a tell that costs the submitting thread what
the discovery cost is no gain).

| # | class | writer functions (how sure) | hook built? | what a hook would delete from the submitting thread (upper bound, city) | where the tell's cost lands |
|---|---|---|---|---|---|
| 1 | **D/E: told at allocation, re-read 6 times** | ring 0x140031e30 via wrappers 0x144e333d0 (bottom) / 0x144e319c0 (top) [D]; tops CLWB'd by their writers right after the fill (21 of 22 entry-1 sites, the 22nd told by the list writer stub 0x144e4b690) [D]; bottoms written by 0x142bd26f0, 0x14523c6f0, 0x144e332b0→0x144e333f0 and 0x14534dba0 (skinning, entry 3), 0x14557b0c0, 0x144f13a50, 0x1400792d0 and ~100 more sites, flushed once a frame by the job 0x142678250 (CLWB of each entry's used bottom) [D]; memcpy imports [D, M: 356-630 tells a frame] | **all the hooks are built** (H1 CLWB, H2 ring, M, index, list: `ledger\wide.rs`); the waste is the POLICY: allocation tells are held 6 submission drains, and the CLWB/memcpy tells inside the thread's last block are dropped as covered by that hold (`told_src`) | the re-reads: 34.5 MiB read as told for 5.9 MiB changed (83 % re-read) → D/E's told path 2.50 ms on the submitting thread (3.71 thread-ms) × ~0.8 ≈ **2.0 ms**, + the hold's re-publication in the drains (publishing 0.94 ms, part) + ~7-8k fewer ring entries a frame to drain: **≤ ~2.5 ms** [M counts, I share] | title threads only: the CLWB stub already runs; with the hold gone ~2-3k more CLWB tells a frame are pushed (today dropped inside the thread's last block), 6.8-8.3k allocation entries a frame are not: the drain's input shrinks |
| 2 | **pool C: constants copied a second time on the CPU ("fills")** because a CBV needs a 256-byte base and the title's constant blocks are 16-byte aligned | the constant uploaders, each `mov r8d,0x10` before its call of the pool's alloc+addref [D]: A 0x144d9f510 (upload_cb, via 0x144d9f500), 0x144d9f200 (upload_cb2), 0x1400378c0, 0x1404f4210 (its 2nd site; its 1st already asks 0x100), 0x14248d6d0, 0x144e51a90, 0x14555e570; B 0x144eeccb0, 0x144eecb40, 0x14004c100, 0x14248d780, 0x144e32330 | no: the pool is told and pulled, but nothing asks the title for a 256-byte placement. Layer side half there: root CBVs already bind directly when 256-aligned [D: `draw.rs root_view`]; table CBVs only with `VICTORY_GRAPHICS_DIRECT_CBV` (diagnostics, read-only pipelines, never measured) | fills 1.8 ms (host steps' flushed fills 1.38, tail 0.22, ticks 0.24; 15,500 fills, 5.9 MB) × pool share ~0.7 = **≤ ~1.3 ms**, less the direct binds' own refresh steps [M, I] | no tell: an alignment change in the title's constant uploaders (12 immediates). Cost: more pool bytes a frame (~128 B a block on ~10k blocks: +~1.3 MB on a 27 MiB pool, I) → the title's `take_page` may sleep if the pool runs dry; must be measured (page takes, sleeps) |
| 3 | streaming views: looked at, nothing new (97 % of 1,633 parts) | writers of the 4.2 MiB taken a frame NOT identified by the existing counters (journal notes 7,600 4-KiB parts a frame; our own writers 809 pages; the title's hooked tells into entry 0's copy 400 a frame) | told already (journal); the cost is our per-bind "anything new?" | submitting thread 0.97 ms own (6.5 thread-ms); path 1.2-1.6 ms in earlier walks (tx-ab1, pre mode 1) | not a title hook: an O(1) "clean" answer per copy (generation bumped by each tell). Round 24's counter failed its verify (refresh-work.md 4 D): an untold writer must be found first |
| 4 | textures (discovered, hashed) | DirectStorage, our copies, mappings (textures-told.md) | **engineer T6's lane (tex-told), not mine**; built, pictures fail in the city | ~2.2-2.8 ms of path (T's walks) | - |
| 5 | cached GPU memory (heaps 0/4) | chunk tables 0x144dbd700 / 0x144dbda30, memcpy outside pool/D/E bounds, 0x14291ffaa, 0x1403a9005, ... (round 32's probe list) [M by probe, ledger notes] | partly (`VICTORY_TOLD_CACHED_WRITERS`, `VICTORY_TOLD_DYN_VERTS`); `VICTORY_TOLD_CACHED=1` fails closed | 19-22 kernel askings (48-58 MiB): kernel 0.4-0.5 ms on ALL threads, 0.04 ms refresh share: **≤ ~0.5 ms** | title threads (entry stubs) |
| 6 | D/E holes (D fixed region, entries 0/4/5) | 0x1450ebad0 (index appends at 0x1450ebb82 / 0x1450ebc64) [D] | no | 2.8-7.8 guard faults, 0.22 MiB: **≤ ~0.2 ms** (mostly title threads' faults) | title threads |
| - | read-backs | the card's writes, landed by `victory-relay` | - | **not on the submitting thread** (it waits 0.3-0.6 ms for flights) | copy-back's lane |
| - | copies in the card's memory (the send memcpy, lists, ~2.9 ms) | - | engineer CC's lane | - | - |

## 3. Proposed first hook: D/E told after the bytes (`VICTORY_DE_AFTER`), pending the lead's go-ahead

**Why this one.** It is the class where the title's tell comes BEFORE its bytes: E's ring allocations are told at the
allocation, so the ledger re-reads each one for 6 submission drains to catch the fill (34.5 MiB read a frame for 5.9 MiB
changed in the quiet city reference). Yet the title itself announces the finished bytes: its own write-back helper
0x144e4b670 (CLWB over exactly the range it filled: the console's "flush/unmap") runs right after every top fill and,
once a frame, over every entry's used bottom (job 0x142678250); bulk fills go through the memcpy imports, already told
after the bytes. All those hooks exist. So the change is a scalpel in our policy, not a new game patch: believe the
title's write-back instead of re-reading the allocation. No new cost on the submitting thread (the stubs run on the
title's threads); its drain gets fewer entries and its copies read ~80 % fewer bytes.

**Switch** `VICTORY_DE_AFTER` (every build; default off; decided at each drain so `VICTORY_AB` can name it):
- `verify`: publication exactly as today (allocation tells held 6 drains). Beside it: (a) E's ring allocations (exempt
  entries 1-3) kept in an interval set "allocated, not yet written back", with their drain and (with
  `VICTORY_LEDGER_ALLOC_SITES=1`) their site; (b) every AFTER tell into E (CLWB, memcpy, list writer, index) clears
  its bytes from that set, including the CLWB/memcpy tells that `told_src` drops today as inside the thread's last
  block (pushed with a verify-only bit, not published); (c) in `Shadow::update_wide`, each run `take_told` found
  CHANGED in E is intersected with the set: those bytes are the **MISSES** (after-only would have left the old bytes
  on the card for that submission). Line every 5 s: MISSES (bytes, runs, by site, the age of the allocation in drains),
  how soon allocations are written back (histogram in drains), and the bytes `1` would not have read.
- `1`: E's ring allocations are not published (no hold; still counted); AFTER tells into E are never dropped as
  inside the thread's last block. D, the holes, the slab pops and the pool: unchanged.

**What "done" is.** (1) `verify` MISSES = 0 over whole runs in the city, the open world and prison (S); a non-zero
names the bottoms' writers that need a told-at-write return hook (re-ring-hooks-spec.md 1c: 0x142bd26f0,
0x14523c6f0, 0x144e332b0/0x144e333f0, 0x14534dba0, 0x14557b0c0) or the sites that keep the hold. (2) `1` with
`VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1`: told gate PASS, THE BUG 0, card-unknown "forced whole" still matching
the marks, on all three saves. (3) Pictures on warm frames, matched by content against an off control (city, open
world, prison: skinned characters first, entry 3 is the skinning matrices). (4) Timing: whole-run pairs with the
switch on from the start (city and open world, 2-3 pairs each, others' load quoted from `th\machine.ps1`): D/E's
"KiB read as told" down ~75-80 %, its told path and the drain's publishing down, then the frame. Not claimed before
all four.

**Expected (upper bound, quiet city reference, diagnostics build):** ≤ ~2.5 ms of submitting-thread work (D/E's told
path 2.50 ms × ~0.8, part of 0.94 ms publishing, ~7-8k fewer ring entries); on the path the D/E class was 1.5-1.8 ms in
the last walks (tx-ab1, before mode 1), so ≤ ~1.5 ms of frame is the realistic ceiling. The census2 walks will update
both.

**Risks.** (a) A submission that reads an E bottom before the frame-end write-back job has run: statically not
proven either way (re-ring-hooks-spec.md 2d); `verify` measures exactly this. (b) Fresh tells drive the card-unknown
"forced whole" lines over GPU-written E (0.67 MiB a frame); after-only makes the write-back the fresh tell: checked
by the card check. (c) More ring pushes on the title's threads (the CLWB tells now dropped as inside the last block):
a few thousand a frame, ~20 ns each in the drain. (d) Ring entries 0, 4, 5 and D are holes today and stay so.

## 4. `VICTORY_DE_AFTER=verify` results (engineer U2)

### 4.1 City, `up-dev1-s-city` (uploads-1 = 69c9cdf; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR; 142 verify lines, 17,708 frames; result frame 38.7 ms is NOT a timing figure: verify's own cost is in it) [M]

`python -I fault-sites\tools\up\de_after.py up-dev1-s-city` (a frame = mean over the run; the last 300 s alike):
- **MISSES 549 KiB a frame in ~1,430 runs** (bytes that really differ at a take inside E ring allocations not yet
  written back). Age of the allocation at the take: 0 drains 92 %, 1 drain 6 %, 2-6 drains 1.7 %, 7+ 0.1 %.
- **Of them in the used span of their entry's current copy (the frame still being filled): 99.98 %.** These are
  taken before the frame's own write-back: every take reads all told C/D/E of the one graphics-buffer copy
  (`0x38940000+0xae00000`, the reader of every sample), so the hold reads bottoms while the update is still writing
  them. Missed pieces are written back after (drains from the miss): 1: 12.1M pieces, 2: 4.4M, 3: 2.6M, 4-6: 1.7M,
  7-16: 0.97M, 17+: 577 (piece counts are inflated by splitting; read the proportions). This is the console contract
  (its GPU cannot read E before the CLWB); it breaks `1` only if a submission reads those bytes before the
  write-back, which verify cannot see [I].
- **AFTER ITS FRAME: 89 B a frame (1.6 runs), every sample from title 0x1435a3d17** (Subrender 0x1435a3b80's top e1
  allocation at 0x1435a3d12), "allocated 0 drains ago" in the copy that had just flipped away: render-time tops
  written across the update's flip [M samples, I reading].
- **NEVER WRITTEN BACK: 248 KiB a frame of the 5.0 MiB a frame of E ring allocations (~5 %)** are superseded when
  their copy is reused with no tell after their bytes; missed pieces are among them (29.9M piece events; bytes not
  attributed in uploads-1). Under `1` such bytes would never reach the card. (CORRECTED 02:00: no verify-only push
  was lost to a full ring, 0 in every run; the earlier "0.7 % lost" was a column mix-up in `de_after.py`, fixed.)
- E ring allocations into the set 4,433 runs a frame (5,151 KiB); written back (KiB a frame) after 0 drains 2,962,
  1: 571, 2: 534, 3: 474, 4-6: 351, 7-16: 10, 17+: 0. Tells after the bytes left out inside the thread's last block
  (pushed for the check): 6,036 a frame (2,001 KiB) (corrected; 7,111 / 1,146 KiB was the set's size). Wide spills 0.
- Sites in the samples (frame still filled): 0x142bd2730 (0x142bd26f0, e1 bottom), 0x1435a3d17, 0x144da9225,
  0x14557b278 (0x14557b0c0, e1 bottom), 0x1407fefae, 0x144f14395 / 0x144f14450 (0x144f13a50), 0x1435d3946,
  0x1435c7737, 0x144f48ce6, 0x1454506f6.
- **Verdict: MISSES are not 0; `1` does not run.** Which allocations are never written back is answered by site
  in uploads-2 (4.2).

### 4.2 Open world, `up-dev2-s-ow` (uploads-2 = 13b5700, attributed by allocation site; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR; 141 verify lines, 16,241 frames) [M]

`python -I fault-sites\tools\up\de_after.py up-dev2-s-ow`:
- **MISSES 284 KiB a frame in ~2,335 runs; 99.97 % in the used span of their entry's current copy**; after its
  frame 97 B a frame, all samples again title 0x1435a3d17. Age at the take: 0 drains 93 %, 1 drain 7 %.
- E ring allocations 7,803 runs a frame (4,185 KiB); written back after 0 drains 2,317 KiB, 1: 666, 2: 562, 3: 210,
  4-6: 58, 7-16: 6, 17+: 0; **never written back (superseded) 367 KiB a frame**.
- By allocation site (KiB a frame; the 16 largest of each 5-s line summed):

| site (return address) | allocated | never written back | missed | missed, then never written back | missed, then written back (7+ drains late) |
|---|---|---|---|---|---|
| **0x1435a3d17** (Subrender 0x1435a3b80, top e1 at 0x1435a3d12) | 1,314.6 | **348.1** | 52.2 | **153.2** | 65.2 (3.1) |
| 0x144e33399 (matrix allocator 0x144e33370, e3 bottom: skinning) | 497.1 | 0.0 | 143.0 | 0.0 | 346.8 (0.0) |
| **0x14325f24b** (0x14325ed20, top e1 `[0x14840dc78]`) | 47.7 | **38.8** | 1.5 | **11.8** | 2.6 (0.0) |
| 0x144f14395 / 0x144f143c5 / 0x144f140ac (0x144f13a50, e1 bottoms) | 27.0 / 23.4 / 127.4 | 0.0 | 18.7 / 16.3 / 0.9 | 0.0 | 20.3 / 17.7 / 1.0 |
| 0x144da9225 | 24.1 | 0.1 | 12.6 | 0.0 | 15.0 |
| 0x144f48ce6, 0x140079af5 (0x1400792d0), 0x1451d9e56, 0x14557b278 (0x14557b0c0), 0x14517131f, 0x1402eada2, 0x14557a509, 0x14022f0c1, 0x142bd2730 (0x142bd26f0), 0x144e31ddb, 0x140320159 | 1.9-19.4 each | 0.0-0.1 | 0.7-10.6 each | 0.0 | 1.0-12.5 each (0.0) |
| 0x1450ba423, 0x1407fefae | 12.0, 4.7 | 0.6, 0.2 | 0.0 | 0.0 | 0.0 |

- **Reading.** (1) Every site's misses but two are written back by the title within 1-6 drains of the miss (7+
  drains: 0.0 KiB a frame), i.e. bottoms and tops taken while their frame is still being filled; under `=1` they go
  up at the write-back's drain instead of the allocation's. Safe exactly when no submission reads them between the
  two (the console's own rule for its GPU), which verify cannot observe [I]; skinning (0x144e33399, entry 3) is the
  largest such class, so skinned characters are the picture to check first. (2) **0x1435a3d17 and 0x14325f24b are
  partly NEVER written back** (26 % and 81 % of their bytes), and changed bytes are among them: under `=1` those
  would never reach the card. For Subrender, re-ring-hooks-spec 1c says its write-back of `([rsp+0x58], [r14+0x70])`
  at 0x1435a49db is skipped when `[r14+0xa4]&4` (the case that also allocates an entry-0 bottom) [D spec, I link];
  0x14325ed20's block is flushed by another function (0x1416ef290 at 0x1416f1d39), not always [I]. Whether the GPU
  reads those never-written-back bytes is not known (on the console it would read unflushed memory).
- **Verdict: MISSES not 0. `=1` not run.** With the hold kept for 0x1435a3d17 and 0x14325f24b, missed-then-never is
  0.0 KiB a frame for every other site in the open world (the city was not attributed by site; uploads-1).
- Not verified: the prison (not run); the city by site; whether any submission reads a missed byte before its
  write-back (needs `=1` + `VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1` + pictures); any timing.

### 4.3 City, `up-dev3-s-city` (uploads-3 = 1475055, kept sites 0x1435a3d17,0x14325f24b out of the set; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR; 142 verify lines, 16,873 frames) [M]

- **Missed-then-never-written-back outside the kept list: 24,856 B over the whole run, all from ONE site, title
  0x144e31ddb** (E e1 top 4·m; re-ring-hooks-spec 3 took it for a GPU output, but here the CPU changes it: over the
  run 26.0 MB allocated, 4.2 MB missed, 6.1 MB written back after a miss, 0.88 MB never written back), in one 5-s
  window. **Added to the list: `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb`** (a switch value; set
  files `dev3-s-ow.set`, `on1-s-city.set`). Every other city site: 0 B.
- MISSES 590 KiB a frame (all in a frame still being filled; after its frame 4.6 KB over the run, all in samples of
  the kept 0x1435a3d17 (pieces whose site was not found when ALLOCS restarted at 1M entries) [I]); written back after 1-3
  drains, 4-6: 0.13M pieces, 7+: 1.4k; superseded unwritten 1.2 KiB a frame (was 248 with the two sites in the set).
- Kept sites: 1,421 allocations a frame (983 KiB) held as today. E ring allocations into the set 5,870 a frame
  (4,659 KiB): **under `=1` with this list these are told only after their bytes** (today each is read up to 6 times).
- By site (KiB a frame): 0x144e33399 (skinning, e3) 864 allocated / 319 missed, all written back 1-6 drains later;
  0x144da9225 157 / 115; 0x14557b278 107 / 54; 0x144f48ce6 40 / 30; 0x144f14395 30 / 22; 0x144f143c5 24 / 18;
  0x1407fefae 245 / 4; 0x144f140ac 457 / 3.
- Open world coverage: uploads-2 listed only the top 16 sites by never+miss; `tools\up\de_cut.py` finds 2 of 141 OW
  windows with never-written-back bytes (up to 63 KB) in sites cut from that list, misses unknown. So one OW verify
  on uploads-3 with the 3-site list (`up-dev3-s-ow`, queued 02:01) before `=1`.

### 4.4 Open world, `up-dev3-s-ow` (uploads-3, `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb`; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR; 141 lines, 17,504 frames) [M]

- **MISSED THEN NEVER WRITTEN BACK, all sites outside the kept list: 0 B over the whole run** (the main line's total
  over every site, not only the listed ones). Never written back (superseded) 1.2 KiB a frame, none of it missed.
- MISSES 233 KiB a frame, all in a frame still being filled (after its frame: 0 B); missed pieces written back after
  1 drain 15.7M pieces, 2: 8.7M, 3: 1.7M, 4-6: 0.4M, 7-16: 65, 17+: 0.
- Kept sites: 1,834 allocations a frame (1,244 KiB) held as today; E ring allocations into the set (told only after
  their bytes under `=1`): 5,736 a frame (2,880 KiB).
- **The 3-site list covers both scenes: `=1` may run (the lead's rule).**

### 4.5 City, `=1` with the 3 kept sites: `up-on1-s-city` (uploads-3; `VICTORY_DE_AFTER=1;VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_LEDGER_ALLOC_SITES=1;VICTORY_REFCLASS=1;VICTORY_AB=20,VICTORY_NOOP_PHASE`, captures at 2000..14000; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR; NOT a timing run: the checks cost 5.2 + 18.6 ms a frame) [M]

- **Told check: stale ranges 0 over the whole run; gate PASS 141, FAIL 1** (94 let-offs, all "FFX told since the
  drain": the FidelityFX class, not D/E; other city runs with the check show the same: tx-aud 2 FAIL / 48 let-offs,
  tx-fix1 1 / 71). **Card check: THE BUG 0** over the run. (`python -I fault-sites\tools\up\checks.py <labels>`)
- **What the checks do show moving (not failures by their rules, but the trace of bytes reaching the card later):**
  told check "in flight at the check" in E **2.77 a frame** (differences at a submission taken by a later drain)
  against 0.39-0.58 in three other city runs with the checks (other lanes' builds, DE off); card check exempt E (bound)
  K3 810 words in 0.11 pieces a frame against 237-358 words in 0.04-0.05; K1 258 words in 49 pieces against 126-140 in
  37-44. No like-for-like control (same build, `=0`, checks on) was run.
- **Pictures** (full size, `captures-up-on1-s-city` against the control `captures-up-census2-s-city`, bench-build-2):
  the views drift (the run is slower); matched by content: `=1` 2000 / control 2000 (player close, full body,
  pedestrians far) and `=1` 4000 / control 6000 (head and shirt close up, cropped side by side at 2x): the same
  skinning, no stretched or torn vertices. Unmatched views, all clean: 2048, 4096 (player close), 8000 (player and
  four pedestrians, cropped at 2x), 8192 and 10000 (player in the street, pedestrians on the sidewalk), 12000 and 14000
  (a night street, a car). The black road patches seen in 8192/10000 are in the control too (8000) and belong to
  another lane. **No broken picture seen** [M, my reading of 9 frames].
- **D/E counters against the census (`up-census2-s-city`, off) [M]**, medians a frame (`tools\up\census-up-on1-s-city.txt`):
  D/E **read as told 15.9 MiB against 36.0 (-56 %)** for 5.86 MiB changed against 6.15; ring allocation tells 1,719
  (1.15 MiB, the kept sites) against 9,098 (6.45 MiB); memcpy tells 3,573 (2.56 MiB) against 821 (0.88 MiB) (no longer
  left out inside the thread's last block); CLWB 3,446 against 3,893; the ledger's ring entries **13,969 against
  19,288 (-28 %)**, of them left out inside the last block 11,369 against 15,852; segments 53 runs / 1,115 KiB a drain
  against 23 / 2,500. **Watch:** D/E sends 376 runs and 38k word pairs (5.64 MiB) against 286 runs and 13.5k pairs
  (5.63 MiB): the same bytes in more, smaller pieces, which the card stage pays for. Times here are not costs.

### 4.6 City timing pair, `up-tm0-s-city` (=0) / `up-tm1-s-city` (=1, 3 kept sites) (uploads-3; same set but the two switches; `VICTORY_REFCLASS=1` and noop A/B phases in both; no checks; 600 s each from the start; run 02:55-03:07 and 03:15-03:27; both complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- **Load:** other processes 0.2 processors (median; max 0.3) beside each arm, no build lock in any sample
  (`th\machine-up-tm{0,1}-s-city.txt`). **Pacing:** not at the 30 fps cap (median ~40 ms, 67 % of frames over 35 ms).
- **Warm:** the =0 arm made no pipeline in its window; **the =1 arm was making pipelines until +67 s** (229 at +21 s
  down to 1 at +67 s, 1,240 summed over 10 lines; why it was cold on a third city run of the same exe is not known [I:
  the shared pipeline cache]). Its 514 + 241 ms frames at +51 s fall in that cold part. So the window is **+70 s to
  +213 s in both arms** (213 s: where the faster arm passes frame 6500, after which the frame-keyed inputs make the
  arms play different content): `python fault-sites\tools\r4\pairtime.py up-tm0-s-city up-tm1-s-city --warm 70`
  (`tools\up\pair-tm-s-city-warm70.txt`; the +20 s cut, cold part included, is in `pair-tm-s-city.txt`).

| warm window, 143 s each (3,550 / 3,594 frames) | =0 | =1 | on - off |
|---|---|---|---|
| frame median | 40.0 ms | 39.3 ms | -0.7 |
| mean | 40.33 | 39.83 | -0.5 |
| p95 / p99 | 62.3 / 71.7 | 60.3 / 69.4 | -2.0 / -2.3 |
| share over 35 ms | 67.0 % | 67.5 % | +0.5 |
| share over 50 ms | 21.07 % | 18.92 % | -2.2 |
| hitches over 100 ms / longest | 2 / 142 ms | 4 / 134 ms | |
| the submitting-preparing thread worked | 26.7 ms a frame | 25.4 | -1.3 |

- **Meters (medians of warm lines over the whole run, `tools\up\census-up-tm{0,1}-s-city.txt`):**
  D/E's told path 2.92 -> 2.12 thread-ms a frame, **on the submitting thread 2.12 -> 1.56**; the refclass walk's D/E
  class 2.84 -> 1.98 thread-ms, submitting thread 1.19 -> 0.78; told cost 3.92 -> 3.20 ms (copies' told path 1.22 ->
  0.79, the drain's rest 1.51 -> 1.35); the ledger's drain 1.84 -> 1.69 ms a frame (ring entries 17.8k -> 15.2k),
  publishing 0.92 -> 0.84 ms; stage "finding what to ask" (the drain) 3.40 -> 3.20, refreshes 6.0 -> 5.5, the lists'
  steps 14.10 -> 13.55; D/E read as told 34.8 -> 15.3 MiB (-56 %) for 5.93 -> 6.21 MiB changed.
- **The card stage (does the fragmentation eat the gain?): no.** The stage 2.53 -> 2.54 ms, recorded 1.53 -> 1.49,
  taken 0.50 -> 0.55; D/E sends 275 -> 294 runs and 9.4k -> 10.0k word pairs for 5.59 -> 5.62 MiB (+7 % / +7 %). The
  38k word pairs of `up-on1-s-city` came with the checks on, not from `=1`.
- **Reading:** one pair. The submitting thread is ~0.5-1.3 ms a frame lighter by its own meters, and the warm
  window's median, p99 and share over 50 ms move the same way (-0.7, -2.3, -2.2 points), but a single pair carries
  no error bar, and the =1 arm's cold start precedes the window. Not called a gain until repeated (2-3 pairs, both
  arms warm from the start).

### 4.7 Second city pair, reversed order: `up-tm1b-s-city` (=1) then `up-tm0b-s-city` (=0) (uploads-3, the 4.6 sets; 03:33-03:45 and 03:57-04:09; both complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- Load: other processes 0.2 processors (median; max 0.3 / 0.4) beside each arm; the one sample with a build lock
  (tm0b, 04:09:54) was taken after its game had exited.
- **INVALID by the lead's rule: both arms made pipelines in play past +20 s** (`tools\up\warmwin.py`): tm1b until
  +62 s (237 being made at +21 s, 1,253 summed), tm0b until +47 s (228 at +21 s, 1,021). No window was moved and no
  frame figure is reported for it. **By the same rule pair 1 (4.6) is invalid too**: its =1 arm made pipelines until
  +67 s and its window was moved to +70 s. So there is **no valid timing pair**.
- Why the arms are cold: 3 of the 4 arms (both switch settings) compile the ~3,860 "title pipelines to start early"
  into the first 45-67 s of play; only tm0 had finished by +20 s. It does not follow the switch [M]; the cause
  (driver cache, the shared `cache-async-study`, other engineers' pipeline work) is not known [I].
- **Meters (warm 1-s lines only, after +60 s; they are rates on warm frames, not the frame timing):**

| | pair 1: =0 -> =1 | pair 2: =0 -> =1 | mean on - off |
|---|---|---|---|
| D/E's told path, submitting thread (ms a frame) | 2.12 -> 1.56 | 2.20 -> 1.56 | **-0.60** |
| refclass D/E class, submitting thread | 1.19 -> 0.78 | 1.46 -> 0.86 | -0.51 |
| the ledger's drain | 1.84 -> 1.69 | 1.61 -> 1.46 | -0.15 |
| publishing | 0.92 -> 0.84 | 0.78 -> 0.69 | -0.09 |
| D/E read as told (MiB) | 34.8 -> 15.3 | 30.2 -> 12.0 | -58 % |
| the card stage | 2.53 -> 2.54 | 2.55 -> 2.52 | -0.01 |
| D/E sends: runs / word pairs | 275 / 9.4k -> 294 / 10.0k | 230 / 7.5k -> 261 / 8.5k | +10 % / +10 % |

- **Reading:** both pairs agree that `=1` with the 3 kept sites takes ~0.6 ms a frame of D/E work off the
  submitting thread (~0.75 ms with the drain and publishing), reads ~58 % fewer bytes, and costs the card stage
  nothing measurable. What that does to the frame is NOT known: there is no valid pair. An effect of ~0.6-0.75 ms on
  a ~40 ms frame is also near what a few whole-run pairs can resolve. A valid pair needs both arms warm by +20 s; the
  start-up pipeline compiling that prevents it is not this lane's.

## 5. Item 2: constants at a 256-byte placement (`VICTORY_CB_PLACE`), design (U2, 2026-12-02) [D unless marked]

**What it removes.** A console constant buffer needs a 16-byte base, a D3D12 CBV a 256-byte one. The title's
constant blocks come from pool C at 16-byte alignment, so the layer copies nearly every bound constant a second time on
the CPU into the list's upload memory at submission (`Step::Fill`; 17,400 a frame, 6.6 MB, 1.9 ms by the step meter in
the city [M, 1.2a]), although pool C is told at submission and already pulled by the card.

**Which uploaders: exactly 12 call sites** (`tools\up\cbsites.py`, a scan of the exe's .text for calls of the pool's
alloc+addref with a `mov r8d, imm32` before them: 12 with 0x10, 2 with 8, 1 with 0x100, 6 without an immediate; the
12 are U1's list): arena A (alloc+addref 0x144d9f3e0) at 0x1400378e5, 0x1404f45a5, 0x14248d6f5, 0x144d9f22f (upload_cb2
0x144d9f200), 0x144d9f53b (upload_cb 0x144d9f510), 0x144e51ace, 0x14555e58b; arena B (0x144e32420) at 0x14004c125,
0x14248d7a5, 0x144e3236e, 0x144eecb6f, 0x144eeccdb. Immediates at the call minus 6..10 (listed in `cbplace.rs`).

**What the hook changes in the title.** Each immediate 0x10 -> 0x100 (two bytes). The pool's fast path computes
`new = base + ((cursor - base - size) & ~(align - 1))` relative to the pool's base, which is page aligned, so the
block lands 256-aligned in title memory and in the pool's copy; its size and contents are unchanged, the padding below
it grows from 0-15 to 0-255 bytes (never written). Written in one atomic qword store where both bytes share an aligned
qword, else the higher byte first (0x110 meanwhile: still a valid, wider alignment), never 0. Fail closed: all 12
sites checked (`41 B8 10 00 00 00`, then a call of the pool's alloc+addref) before any is patched.

**What the layer does with it.** Root constant views: already bound in place when 256-aligned in their copy
(`draw.rs root_view`). Table constants: round 28B's `cardfill` aligned path ("the CBV names the copy itself",
refreshed as any bind) extended from the wc arena to pool C; unaligned pool constants keep the CPU fill (no card copies:
they would be thousands a frame).

**The pool's growth and the take_page sleep [I, to be measured].** If most of the ~17k fills are these blocks, the
padding adds ~120 B a block on average, ~2 MB a frame on the ~5.5-6.4 MiB a frame the pool hands out (+30-40 %). Pages
come back only after the card's fence; with 2-3 frames in flight that brings the pool (27 MiB) near empty, and the
title's `take_page` then sleeps (0x14092eca0) until a page is free: a stall on the title's threads. The verify line
gives pages taken a frame, pages in use at the submissions' drains, and the FEWEST FREE; if that reaches 0 the
remedy is fewer sites (the largest users first) or a larger pool, not the whole list.

**Switch** `VICTORY_CB_PLACE` (default off; read once): `verify` = the 12 sites patched, the layer binds every pool
constant as today (CPU fill; root views of the pool kept on the fill too) and gives each aligned table constant a
card twin copied out of the pool's copy in the list's prelude, compared with the fill at the list's reset (round 28B's
compare); `1` = the 12 sites patched and aligned pool constants bound on the pool's copy. Line every 5 s:
`constants at 256 (VICTORY_CB_PLACE ...)`. Built: uploads-4 (U2).

### 4.8 Open world, `=1` with the 3 kept sites: `up-on1-s-ow` (uploads-3; told + card checks; captures at `sub-pic4-ow`'s frames; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- **Told check stale 0; gate PASS 140, FAIL 0; card check THE BUG 0.** E "in flight at the check" 1.81 a frame; card
  check exempt E (bound) K1 450 words in 127 pieces a frame, K3 353 words in 0.06 pieces (no OW control with checks).
- Pictures (full size, against `captures-sub-pic4-ow`, an older build `submit-4`: a picture check, not a byte match):
  matched view frame 1750 (the player leaning on the deck rail) and `=1` 5950 / control 2825 (the deck with the ladder);
  the player close up (3950, 6960), far (2825, 4950, 5450) and from above (6450): clean, no torn or stretched skinning.

### 4.9 Prison verify, `up-dev3-s-prison` (uploads-3, the 3-site list; 600 s; complete, 0 "left out hook", 0 ERROR) [M]

- **Missed-then-never outside the list: 36 B over the whole run, from ONE site, title 0x1435a41e3** (Subrender
  0x1435a3b80's second top e1 allocation, 0x1435a41de; 157 KiB allocated / 3.8 KiB never written back over the run in
  its listed windows). **Added: `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`** (prison set
  `on1-s-prison.set`). Every other prison site: 0 B.
- MISSES 416 KiB a frame, all in a frame still being filled; written back after 1-3 drains (4-6: 34k pieces, 7+: 28);
  E ring allocations into the set 3,166 a frame (3.1 MiB), kept sites 503 a frame (346 KiB).

### 4.10 Prison, `=1` with the 4 kept sites: `up-on1-s-prison` (uploads-3, `VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`; told + card checks; captures at `lead-bench2-chk-s-prison`'s frames; 600 s; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- **Told check stale 0; gate PASS 141, FAIL 0; card check THE BUG 0.** Against the same-base control with the
  checks (`lead-bench2-chk-s-prison`, bench-build-2, =0): E "in flight at the check" 0.38 against 0.14 a frame; card
  check exempt E K1 192 against 132 words (19.4 / 19.2 pieces a frame), K3 273 against 203 words (0.03 pieces both),
  H2 1.43 against 1.77 pieces (`python -I fault-sites\tools\up\checks.py up-on1-s-prison lead-bench2-chk-s-prison`).
- Pictures (full size against that control): matched views 2825 (the cell window, the inmate from behind, the yard
  with inmates) and 4950 (the dormitory); the face close up at 1750 (a cutscene); hair, face and the uniform clean.
- **Item 1 done: `=1` with the kept list passes its gates in the city, the open world and the prison.** The list for
  all three scenes: `0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`.

### 5.1 Item 2 verify, city: `up-cb1-s-city` (uploads-4 = 456b4a0; `VICTORY_CB_PLACE=verify;VICTORY_REFCLASS=1` + noop phases, DE_AFTER off; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- The 12 sites patched at the first drains (`VICTORY_CB_PLACE: the 12 constant uploaders' alignment 16 -> 256 (pool C
  at 0x26870000, 216 pages of 0x20000)`).
- **Pool constants bound through descriptor tables: ~9,900 a frame (median of busy lines), 99.97 % of them 256-aligned
  in their copy; root constant views in the pool: 0.** Every aligned one twinned (copied out of the pool's copy by the
  card in the list's prelude) and compared with its CPU fill at the list's reset: **~11k compared a frame, DIFFERENT 0,
  0 bytes over the whole run.** The step meter's fills: 14,635 a frame (median), so `1` would take ~2/3 of the fills off
  [I: the share of fill ms follows].
- **The pool: 216 pages of 128 KiB (27 MiB); pages taken a frame 24-28 (max 89), in use at the submissions' drains
  3-4 on average (max 33), the FEWEST FREE over the run 103.** No sign of the take_page sleep: the pool stays at least
  half free with the 256-byte placement.
- Caveat: the run is slow (148.5 ms a frame) because verify's ~11k card twins a frame and their barriers sit in every
  list's prelude; that is the check's cost, not `1`'s. Pool pressure at normal speed is not measured yet (fewer frames
  of slack between the title and the card) [I: still far from 216].
- Not done: `1` (needs the lead's word): city `=1` with the told and card checks and pictures, then the fills' ms.

### 5.2 Item 2 `=1`, city: `up-cbon1-s-city` (uploads-4; `VICTORY_CB_PLACE=1`, DE_AFTER off; told + card checks, captures at the census2 frames; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- **Told check stale 0, gate PASS 141 / FAIL 0; card check THE BUG 0; card check pool (bound) K1 0, K2 0, K3 0**
  (K4 33,147 words in 1,073 pieces over the run: the card holds the title's bytes, the CPU side does not, as the pool
  pull intends).
- **Bound on the pool's copy: ~9,880 table constants a frame** (median of busy lines). The pool: fewest free 105 of
  216 pages, at most 21 in use, at most 85 taken in a frame: no take_page sleep.
- Pictures (full size against `captures-up-census2-s-city`): matched views 2000/2048 (the player close, the SUV, the
  street's trucks and vans) and 4000 / control 6000 (the player close up, the incoming-call HUD); a pedestrian (4000),
  the SUV with its interior and lit walls (10000), the player at the motel door (12000, 14000): clean.
- **Fills (step meter, warm lines; not affected by the checks): 17,429 -> 5,030 a frame (-71 %), 6.6 -> 1.6 MB; the
  fill ms on the submitting thread (host steps' flushed fills + tail + fill ticks) 1.92 -> 0.88 (-1.04 ms); "copies
  and fills" 1.70 -> 0.80; run_deferred 4.13 -> 2.96 ms** (census2 -> cbon1). The other stage times carry the card
  check (its readbacks: "card copies" 20.6 ms here, 20.8 in `up-on1-s-city`, which had the same checks), so the
  submitting thread's whole work is not read from this run. Frame 48.9 ms with the checks against 47.3 ms for
  `up-on1-s-city`: no pacing collapse.

## 6. Item 3: Subrender told at its return (`VICTORY_SUBRENDER_TELL`), design + verify mode (U2) [D: `tools\up\dis-subrender-all.txt`]

- Subrender 0x1435a3b80 has ONE caller (`call` at 0x140013a73; its operand inside one 16-byte slot) and takes five
  arguments (`rcx` the batch context `ctx`, `rdx`, `r8d`, `r9d`, a byte at `[rsp+0x28]`).
- Block 1 (site 0x1435a3d17): top e1 allocated at 0x1435a3d12, base kept at `[ctx+0x58]`, start in `[rsp+0x98]`;
  filled (memcpy loop at 0x1435a3d67, then inline stores), its end in `[rsp+0x90]`; written back at 0x1435a4a2c as
  `[start, end)`. **After that write-back** it stores a 0x5c-byte record at `[ctx+0x60] = end` (0x1435a4a75..
  0x1435a4b8c: ymm/xmm/qword/dword stores): inside the block, never written back here (0x144e4af00 later writes back
  `(rbx, 0x5c)`, re-ring-hooks-spec 2a; not always, by the verify). That is the block's never-written-back part.
- Block 2 (site 0x1435a41e3): top e1 at 0x1435a41de, `[ctx+0x88]`, size `[ctx+0x90]`; written back at 0x1435a46d2 on
  one path only.
- Block 3 (0x1435a4717 top e1 or 0x1435a472c bottom e0 when `[r14+0xa4]&4`): `[ctx+0x68]`, `[ctx+0x70]`; written back
  at 0x1435a49db unless `[r14+0xa4]&4` (the e0 case: entry 0, a hole). Not a problem.
- **The hook:** the call at 0x140013a73 goes to a stub that calls Subrender as it was called (the fifth argument
  copied into its frame) and then `victory_subrender_done(ctx)`: the record `([ctx+0x60], 0x5c)` (only if it lies in
  the first block, within 1 MiB of `[ctx+0x58]`) and block 2 `([ctx+0x88], [ctx+0x90])` told after their bytes. Fail
  closed: hooked only if the call is `E8` to Subrender and Subrender's entry is `push r15 .. push rbx; sub rsp, 0xf8`.
- **verify** (built: uploads-5 = 349e272): those tells go to DE_AFTER verify's set only (never published). The run
  `up-devsub-s-ow` (DE_AFTER verify with the keep list WITHOUT 0x1435a3d17 and 0x1435a41e3) shows whether the two sites
  could leave the list. `1` (publishing the tells) is not built.

### 5.3 Both hooks, city: `up-both1-s-city` (uploads-4; `VICTORY_CB_PLACE=1;VICTORY_DE_AFTER=1;VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`; told + card checks, captures at the census2 frames; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- **Told check stale 0, gate PASS 141 / FAIL 0; card check THE BUG 0; pool (bound) K1-K3 0** (K4 68,639 words, the
  pull's design). E "in flight at the check" 1.72 a frame (DE alone 2.77, CB alone 0.56); card check exempt E K3 680
  words in 0.10 pieces a frame (DE alone 810 / 0.11). Pool: ~10,390 table constants bound in place a frame, fewest
  free 108 of 216 pages.
- Pictures (full size): the player close (2000, 4000), four pedestrians (4000, 6000, 10000, 12000), the SUV with its
  interior, vans, trucks, a motorcycle, lit walls: clean; matched views 2000 and 4000 / control 6000.
- Meters against the census (`up-census2-s-city`, both off), medians of warm lines: fills 17,429 -> 5,148 a frame,
  fill ms 1.92 -> 0.88; run_deferred 4.13 -> 3.00 ms; D/E read as told 36.0 -> 14.8 MiB; the ledger's ring entries
  19.3k -> 13.9k, drain 2.11 -> 1.52 ms, publishing 1.08 -> 0.73 ms. D/E's told path on the submitting thread 2.30 ->
  1.95 ms here (the checks run on that thread; 2.12 -> 1.56 in the check-free pairs, 4.7). Not a timing figure.

### 6.1 Item 3 verify, open world: `up-devsub-s-ow` (uploads-5 = 349e272; `VICTORY_DE_AFTER=verify;VICTORY_DE_AFTER_KEEP=0x14325f24b,0x144e31ddb;VICTORY_SUBRENDER_TELL=verify`; 600 s from the start; complete, exit 0, 0 "left out hook", 0 ERROR) [M]

- The stub hooked (`Subrender's call to its stub ... hooked=true call=+0x13a73`); 1,455 Subrender calls a frame, the
  record 130.7 KiB and the second block 40.3 KiB a frame told at its return (for the set only).
- **0x1435a3d17: missed-then-never 6.0 MB over the run (~0.37 KiB a frame), against ~153 KiB a frame without the hook
  (4.2, `up-dev2-s-ow`): -99.75 %, NOT 0.** Its never-written-back bytes stay ~319 KiB a frame (the allocations'
  unwritten slack: not changed, so not misses). **0x1435a41e3: 0** (but it was 0 in the open world without the hook
  too; its 36 B were in the prison). All other sites outside the list: 0 B.
- So 0x1435a3d17 stays on the keep list. The residual is unknown [I: a path that leaves Subrender without the
  write-back at 0x1435a4a2c, so block 1's `[start, end)` is never told; telling `[ctx+0x58], end + 0x5c)` at the return
  would cover it, at the cost of re-reading block 1's ~1.3 MiB a frame once more]. 0x1435a41e3 needs the prison verify
  with the hook before it can leave the list.

## 7. What is left of the goal (U2's final hand-over, for the successor)

The goal: the game tells us at the upload, class by class; nothing discovered. Figures are medians a frame on warm
lines from the censuses (city `up-census2-s-city` 1.2a, open world `up-dev2-s-ow` 1.3; diagnostics build, 960x540);
path ms are from U1's refclass walk of the city (1.2a). [M] unless marked.

| class | title functions known | hooked / told | still discovered or copied (bytes, ms a frame) | next step |
|---|---|---|---|---|
| **kept D/E sites** (E ring allocations still held 6 drains under `DE_AFTER=1`) | 0x1435a3d17 and 0x1435a41e3 = Subrender 0x1435a3b80's top e1 blocks (one caller 0x140013a73; record of 0x5c bytes written after its write-back, section 6); 0x14325f24b = 0x14325ed20's top e1 `[0x14840dc78]` (written back by 0x1416ef290 at 0x1416f1d39, not always); 0x144e31ddb = 0x144e31d70's top e1 (4·m, re-ring-hooks-spec took it for a GPU output; the CPU changes it) | Subrender's return told in verify mode (`VICTORY_SUBRENDER_TELL=verify`, uploads-6); the other two not | kept allocations: city 1,421 a frame (983 KiB), OW 1,834 (1,244 KiB), prison 503 (346 KiB), each re-read up to 6 times | 6.2: the Subrender hook takes 0x1435a41e3 to 0, not 0x1435a3d17 (~0.2-0.3 KiB a frame left): add a tell at block 1's own write-back 0x1435a4a2c or at Subrender's early exits, re-verify, then build its `1`; then a return hook of 0x14325ed20 (or 0x1416ef290's flush) and a look at 0x144e31d70's writer; verify each with the site off the list |
| **pool C fills left** | the 6 alloc+addref sites without an immediate and the 2 with 8 (`tools\up\cbsites.py`), and constants outside pool C | `CB_PLACE=1` binds 99.97 % of pool table constants in place | ~5,000 fills a frame remain (1.6 MB; 0.88 ms of fill time) after `CB_PLACE=1` (5.2); not attributed | attribute the remaining fills by memory and caller (the fill step has the address) before any hook |
| **streaming views** | DirectStorage completions (ours), our own writes, the title's hooked tells into ring entry 0's copy; the writer of most taken bytes NOT identified | told (journal), the copy asks "anything new?" per bind | city 1,754 parts, 96 % find nothing, 5.1 MiB taken (1.0 into card copies), **1.30 ms of path**; OW 1,331 parts, 97 % nothing, 5.4 MiB taken, 5.6 thread-ms (0.83 on the submitting thread) | find the untold writer first (round 24's counter failed its verify for that reason, refresh-work.md 4 D); then an O(1) "nothing new" answer (a generation per copy bumped by each tell) |
| **textures** | DirectStorage, our copies into title memory, mappings (textures-told.md) | T7's lane: `VICTORY_TEX_TOLD=1` with the digest fallback (ed3fc16) is its result; the told views' promise is unproven for texel bytes (textures-told.md 5.4) | city 271 refreshed, 9.0 thread-ms, **2.50 ms of path**; OW 305 refreshed, 10.8 thread-ms (1.49 on the submitting thread); 21 looks / 3.1 MiB a frame back on the digest | not U's lane: the open point is the views' writer (the same one as the streaming views above); solving that one serves both |
| **cached GPU memory** (heaps 0/4) | chunk tables 0x144dbd700 / 0x144dbda30, memcpy outside pool/D/E, ~15 single sites (round 32's list) | partly (`VICTORY_TOLD_CACHED_WRITERS`, `VICTORY_TOLD_DYN_VERTS`); `VICTORY_TOLD_CACHED=1` fails closed | city 20.4 kernel askings (51 MiB asked), 0.07 ms of path; OW 22 askings (55.7 MiB), 0.39 MiB taken; kernel time 0.4-0.5 ms on all threads | finish round 32's writer list until `VICTORY_TOLD_CACHED` verify is clean, then `1` |
| **D/E holes** (D fixed region, ring entries 0/4/5) | 0x1450ebad0 (index appends at 0x1450ebb82 / 0x1450ebc64 into the D fixed region), CPU scratch of entry 0, the GPU's entry-4 sites | no (guards) | city 5.4 guard faults, 0.22 MiB, 0.15 ms of path; OW 8.9 faults, 0.16 MiB | a store-site hook in 0x1450ebad0 (the two appends) makes the fixed region told; entries 0/4/5 can stay holes |
| **vertex and index data outside the shared section** | not attributed in these censuses | old path (write watch / guards) | not separated by the refclass classes ("elsewhere" 0.13 MiB, 229 clean looks in the city) | measure first (a refclass split by view kind), then decide |

**Order of attack (U2's):** (1) the kept sites, to finish class D/E (small, the hooks are mostly built); (2) the
remaining ~5k fills, attributed first; (3) the views' untold writer, which also closes T7's open point, then the O(1)
answer (the largest path item U owns, 1.3 ms); (4) cached GPU memory; (5) the D/E holes; (6) vertex/index outside the
section after measuring. Timing pairs only after someone explains the ~3,860 start-up pipelines built in play in
3 of 4 city arms (4.7).

### 5.4 Item 2 `=1` in the open world and the prison (uploads-6 = 113e1a6; `VICTORY_CB_PLACE=1`, DE_AFTER off; told + card checks, captures; 600 s each; both complete, exit 0, 0 "left out hook", 0 ERROR) [M]

No verify first: the 12 patched sites are code (the same in every scene) and the city showed the pool at least half
free; the `=1` runs measure the pool themselves.
- **`up-cbon1-s-ow`: told stale 0, gate PASS 140 / FAIL 0; THE BUG 0; pool (bound) K1-K3 0 (K4 44,206 words).**
  ~11,840 pool table constants a frame bound in place; the pool's fewest free 96 of 216 (at most 36 in use). Frame
  51.1 ms with the checks (49.5 for `up-on1-s-ow` with the same checks). Pictures: matched view 1750 (the player on the
  deck rail) against `sub-pic4-ow`, the face close up (3950), the deck (5950): clean.
- **`up-cbon1-s-prison`: told stale 0, gate PASS 141 / FAIL 0; THE BUG 0; pool (bound) K1-K3 0 (K4 3,142 words).**
  ~6,270 a frame bound in place; fewest free 109. Frame 37.0 ms with the checks (34.1 for `up-on1-s-prison`). Pictures:
  matched view 2825 (the cell window) against `lead-bench2-chk-s-prison`, the dormitory (4950), a cutscene face (1750):
  clean.
- **Item 2 passes its gates in all three scenes.**

### 6.2 Item 3 re-verify with block 1 told too (uploads-6; `VICTORY_DE_AFTER=verify;VICTORY_DE_AFTER_KEEP=0x14325f24b,0x144e31ddb;VICTORY_SUBRENDER_TELL=verify`; `up-devsub2-s-ow`, `up-devsub2-s-prison`; both complete, 0 "left out hook", 0 ERROR) [M]

- Told at Subrender's return: OW 1,973 calls a frame, block 1 with its record 1,088 KiB, block 2 58.8 KiB; prison 364
  calls, 169 KiB, 6.1 KiB.
- **0x1435a41e3: 0 B missed-then-never in both scenes** (with the hook it could leave the list).
- **0x1435a3d17: NOT 0: 4.4 MB over the run in the open world (~0.27 KiB a frame; 6.0 MB with the record alone,
  ~153 KiB a frame without the hook), 3.7 MB in the prison (~0.19 KiB a frame).** It stays kept. [I] The residual
  is in allocations Subrender leaves without storing a fresh record (an early exit: `[ctx+0x60]` then belongs to an
  earlier call and the range test skips or misses the block); a told-at-write hook at the block's own write-back
  (0x1435a4a2c, `[start, end)` from `[rsp+0x98]`/`[rsp+0x90]`) or at the early exits would close it. Not done.
- So no change to the keep list in this session: the build default stays the proven four sites; with
  `VICTORY_SUBRENDER_TELL` made `1` (not built) it would become `0x1435a3d17,0x14325f24b,0x144e31ddb`.

## 8. The views' untold writer: the title's CPU, storing object metadata (engineer U3, 2026-12-02)

**Question (the lead's):** who writes the bytes that change in texture pages of the title's streaming views with no
tell (T7, textures-told.md 5.4: CPU view 0x1_0000_0000 + 16 GiB and the GPU view 16 GiB above it are ledger-exempt
and never guarded; the third address was guarded and saw no store): the title's CPU through an exempt view, or the card?

**The diagnostic [D, my code]:** branch `views-writer` (worktree `candidate-5080-views-writer`) commit **b429b6d** on
tex-told 4436805; folder **views-writer-1** (sha256 cd07794c...dc49d0f; script `tools\vw\vw-build-new.sh`, shares
`target\textold`). `VICTORY_VIEWS_WRITER=1` (diagnostics only, default off; module `textold\vw.rs`):
- at most 4 pages of 64 KiB at a time (`VICTORY_VIEWS_WRITER_MOST`): the pages the texture audit names (T7's
  `watch_page`), and while room is left a page of a texture over memory shown twice whose digest just found it
  changed; a sampled page is given back after 30 quiet periods (`VICTORY_VIEWS_WRITER_QUIET`);
- the page's ledger-exempt addresses are made read-only directly (VirtualProtect per 4 KiB, outside `watch::guard`);
  its tracked address is guarded the usual way (`watch::writes`, as T7's watch);
- the handler (first in `watch`'s vectored handler) keeps the faulting code, an unwound stack plus the title addresses
  on the stack, the thread and the 4 KiB page before the store, opens that 4 KiB page; at each meter period (1 s) the
  opened pages are made read-only again and each page is compared per 4 KiB with the last look; every change is put to
  the faults, our kernel writes and the tells since; a change with none is held one period (a tell comes after its
  bytes), then "NO FAULT, NO TELL"; each fault is sized by the bytes its 4 KiB page changed from the fault to the look;
- kernel writes (`watch::kernel_writing`) open armed pages first and nothing under a kernel write in flight is made
  read-only until it is done; arming, opening and the period's reading share one lock with the handler.

**Run `up-vw1-s-city`** (views-writer-1; tx-wx1-s-city's exact switches = `VICTORY_TEX_TOLD=1` + audit + told and
card checks + captures 4000-12000, plus `VICTORY_VIEWS_WRITER=1`; city, series-s, 600 s; 12:24-12:36 UTC) [M]:
complete, exit 0, 20.3 fps (diagnostics, not a timing run); left out hook 0, ERROR 0, device removed 0; told check
stale 0 in 142 windows, THE BUG 0 in 141, net FOUND 0, same-bytes wrong 0, audit STALE 0. Pictures not viewed.

**Result [M]:**
- 7 pages watched (2 named by the audit, 5 sampled; 2 were given back when their addresses were mapped anew, 3 when
  quiet). Only the CPU-view address of each was armed: the GPU-view address (the texture's own) is exempt but had no
  committed read-write 4 KiB page at the arming, so it could not be armed [M: the armed list; I: its state]. Any
  store through it would still have shown as a change with no fault.
- **Changed 4 KiB pages, whole run: a store of the title's code faulted there 53 (45,981 B); a store of ours faulted
  there 464 (1.52 MB; host code, every logged one told as "title hooks", i.e. the hooked memcpy/memmove/memset
  imports); our kernel write 26 (46,026 B); told with no fault 0; told only after the look 0; NO FAULT, NO TELL 0.**
- **So the card wrote none of the watched pages; the untold writer is the title's CPU through the CPU view.**
- The title's faults: 91. Sized by what their 4 KiB page changed from the fault to the look: 0 B 38, 1-64 B
  (metadata-sized) 27, 65-1024 B 13, more than 1 KiB 13. Every store instruction named below writes 1-8 B [D]; the
  bigger sizes come from other writes into the same 4 KiB page in the same period (our kernel writes met 52) [I].
- The title code (top 8 sites of 91 faults = 67; stacks in the run's last `views writer (U3)` line) [D: `tools\vw\fn.py`,
  `tools\up\dis.py`]:

| site (faults) | function | instruction | what | known? |
|---|---|---|---|---|
| 0x144e9d821 (21, all 0 B) | leaf 0x144e9d800 | `or byte [M+0x31], 0x80` | model flag, idempotent | yes (re-view-writers.md 1) |
| 0x1420bb932 (17: 11 <=64 B, 5 <=1 KiB, 1 more) | 0x1420bb920 | `mov [rcx], vtable` at entry, then the member's virtual destructor, field clears | a **destructor** | new |
| 0x1450289d6, 0x1450289e3 (7 + 7) | leaf 0x1450289c0 (no unwind data) | `lock inc dword [rcx+0x10]` twice | refcount AddRef of an owner and its owner | new site, the AddRef family |
| 0x1455d134c (5, all 0 B) | leaf 0x1455d1330 | `mov [rax+rcx*8], rdx`, table `[obj+0xf0]`, index < byte `[obj+0x120]` | a pointer into an object's table | new |
| 0x144da6341 (4) | 0x144da6330 | `mov [rax], vtable` | resource placement | yes (pgBase place) |
| 0x1408b7c41 (3), 0x14019a912 (3) | 0x1408b7c30, 0x14019a900 | vtable store at entry | destructors | new |

  The three destructors share the caller 0x14259105d (< 0x142592d0f < 0x142215eca, a thread's loop): a teardown that
  runs the destructors of a streamed resource's objects [I].
- **Where on the page [M, T7's watch lines in the same run]:** the named page 0x51f680000 (texture serial 136933,
  512x512 f71, 8 mips, at 0x51f664000 + 0x2b000) changed only at **+0xc000**, every 1-5 s; while it was the only page
  armed (12:33:26-12:34:42) each change came with one or two title faults of 21-44 B or one of our kernel writes. The
  same 4 KiB page (CPU view 0x11f68c000) gets 0x210-0x2e0-byte records at +0x000, +0x300, +0x900 by file reads /
  DirectStorage / our copies again and again: a slot of small streamed records (objects), inside the extent the layer
  gives the texture (+0x28000 of 0x2b000) [M for the tells; I for "objects, not texels"].

**Answer:** the title's CPU, not the card. And not texel bytes: every named store is object metadata (vtables at
placement and at destruction, refcounts, a flag byte, a pointer table) into 4 KiB slots that small streamed records
use, inside a texture's computed extent. These are the kinds of stores round 15 deliberately left untold
(re-view-writers.md section 0 item 2; its 6.5 a frame of "rest" writers now partly named: the destructors, the AddRef
leaf 0x1450289c0, the pointer table 0x1455d1330).

**Hook design (section 8's question), and what I recommend instead:**
- *A tell at the writer* would be: a tell (range, after the store) in the leaves 0x144e9d800, 0x1450289c0, 0x1455d1330,
  the placement 0x144da6330, and every destructor that stores a vtable into view memory. Its cost lands on the
  title's threads, per store, every frame: the ~340 metadata stores a frame round 15 removed from the guards come
  back as tells, and the destructor set is open-ended (every class with a vtable), so it can never be shown complete.
  It would tell bytes no GPU reads. **Not recommended (chainsaw).**
- *The scalpel is at the look, not the writer:* the textures' same-bytes look (`textold::held_same`, ed3fc16's
  "shown twice -> digest" rule) and the views' "anything new?" look count only the texture's own physical 4 KiB slots,
  by H-V1's resource map (the 7-byte patch at 0x14014c800, told once per resource: each chunk's address, size and
  virtual/physical class; re-view-writers.md 3b-3c). A slot the title gives to a virtual allocation is not texture
  memory, whatever extent the layer computed. Cost: nothing on the title's threads (H-V1 is told once per resource);
  one intersection of the look's range with the resource's physical slots on the uploading thread.
- *What it would let us delete* (only after the verify below): (1) the textures' digest fallback for memory shown
  twice (ed3fc16; in the city 21 looks / 3.1 MiB a frame read and digested again); (2) the views' per-bind looks,
  replaced by the O(1) "nothing new" answer (a generation per copy bumped only by tells over physical slots): the
  1.30 ms of path in the city where 96 % of 1,754 looks find nothing.
- *Verify first (one run, this diagnostic):* log per change the H-V1 class of the 4 KiB slot and whether it lies in the
  texture's title-side physical chunk; count (do not log) our told faults. Gate: every untold change is in a virtual
  slot or outside the texture's physical chunk; 0 in a physical slot.

**Not verified:**
- The tell status of each title-faulted change: the detail-line cap (900) was spent on the told faults of the hooked
  memcpy imports in the run's first minutes, so the title's changes are attributed from the run's per-site table and
  the 5-period lines (and, for the named page, T7's CHANGED lines: 6 of the 17 from frame 11256 on have no tell since
  the previous change, frames 11276-11297, 11592-11613, 11789-11809, 12218-12235, 12424-12446, 12446-12467).
- 24 of the 91 title faults are at sites outside the top 8 (not printed).
- The H-V1 class of 0x11f68c000, and whether texture 136933's real footprint ends before +0x28000: not read.
- What texture 136933's GPU view is (no committed read-write page): not read.
- One run, the city only; GPU writes into pages never watched are not excluded.
- Scripts: `tools\vw\vw-build-new.sh` (build, only through safe-build.ps1), `tools\vw\fn.py <va> [--all]` (the function
  that holds a static VA, by .pdata, disassembled).

## 9. The slot-restricted look, verify (engineer U3, 2026-12-02, the lead's next stage) 

**Built [D, my code]:** branch `views-writer` commit **9df4e35** = folder **views-writer-2** (sha256 9e523757...59c2ee0).
`VICTORY_TEX_SLOT_LOOK` = unset/`0` off, `verify`, `1` (default off; module `textold\slots.rs`): an upload's
same-bytes look over memory shown twice is answered by the tells over the texture's PHYSICAL 4 KiB slots only, by
H-V1's class (`ledger::view_slot_class`). It applies only when every 4 KiB page of the range has a class and one at
least is physical; otherwise the digest decides. `1`: its answer decides (not run). `verify`: the digest decides as
today; the held bytes get 4 KiB digests at the note, and a "same" while a PHYSICAL slot's bytes differ is a MISS
(named); textures whose extent holds virtual slots are named. `VICTORY_VIEWS_WRITER` now gives every change and
title fault its slot's class, counts untold changes by class, counts (does not log) our told faults, and prints every
title site. The views' "anything new?" look is another code path (the ledger's copies): not built.

**Run `up-vw2-s-city`** (views-writer-2; up-vw1-s-city's exact switches + `VICTORY_TEX_SLOT_LOOK=verify`; city,
series-s, 600 s; 12:48-13:00 UTC) [M]: complete, exit 0, 20.0 fps (diagnostics); left out hook 0, ERROR 0, device
removed 0; told check stale 0 in 142, THE BUG 0 in 142, net FOUND 0, same-bytes wrong 0, audit STALE 0. **Pictures
viewed at full size: frames 4000, 8000, 11000: the floral shirt print right in all three** (4000 the player close
up beside the yellow-shirted pedestrian; 8000 at the green graffiti wall; 11000 in the alley).

**The textures' look [M, means of the 570 period lines after the first 120]:**
- Looks over memory shown twice: **19.9 a frame (2.73 MiB)**, all decided by the digest today.
- **The restricted look applies to 0.34 a frame (1.7 %): said the same 0.30 (0.011 MiB), every one right; said
  changed 0.04. Not applicable to 19.5 a frame (98.3 %): a 4 KiB page of the range has NO H-V1 class.**
- **MISSES 0** in 255,347 looks (the run's total), and 0 "same" over changes in virtual slots only, but only because
  the look almost never applied.
- H-V1's coverage (its own line, `view slots`): 3,242-4,800 of the views' 262,144 pages of 64 KiB have a class;
  thousands are cleared per 5 s ("unmapped, or mapped with no tell since").
- 34 textures' extents hold VIRTUAL slots (22 of them 512x512 f71 mips 8 = 0x2b000, the shape of section 8's texture
  136933; 10 are 256x256 f28 = T7's shape). Examples: serial 3267 physical +0xc000..+0x14000, virtual
  +0x14000..+0x2b000; serial 32514 virtual +0x7000..+0x27000, physical +0x27000..+0x2b000.

**The views writer [M]:** 16 pages watched (5 named). Changed 4 KiB pages:

| what explains the change | 4 KiB pages | bytes | slot classes |
|---|---|---|---|
| a store of the title's code faulted there | 173 | 188 KB | virtual 139, PHYSICAL 34 |
| a store of ours faulted there (told) | 1,968 | 5.46 MB | PHYSICAL 1,968 |
| our kernel write | 481 | 1.59 MB | virtual 294, PHYSICAL 187 |
| **no fault, no tell** | **0** | | |

- **UNTOLD changes by slot class: virtual 105, PHYSICAL 4. The gate "0 untold changes in a physical slot" FAILS.**
- The 4 are all one page, 0x79e6d0000 (named), frames 13418-13437:
  - +0x0, 7 B, by 0x1408b7c41 (a destructor's vtable store);
  - +0x2000, 171 B, by 0x14055ddc1 (a destructor's vtable store, function 0x14055ddb0);
  - +0x3000, 286 B, by 0x144faf7bd (`lock dec [rcx+0x10]`, a Release);
  - +0x4000, 109 B, by 0x144faff41 (a destructor's vtable store, function 0x144faff30).
- The title's faults: 259 at 46 sites. 34 of them hit slots H-V1 classes PHYSICAL. Every site I disassembled is a
  1-8 B metadata store [D: `tools\vw\fn.py`]:
  - vtable stores at destructor entry;
  - refcount `lock dec` / `lock xadd` (0x14017dc6a);
  - a pointer-slot clear (0x144fb0090 `mov [rax+rdi*8], 0`);
  - placement (0x144da6341 / 0x144da63f8);
  - the flag leaves 0x144e9d2ae / 0x144e9d821;
  - the stores of 0x144dd1d70 (0x144dd1d87 / 0x144dd1d92, already listed in re-view-writers.md).
- **So a slot H-V1 classes physical can hold the title's objects: its classes go stale** [I: a slot reused by an
  allocation H-V1 does not see keeps its old class; nothing clears a class at a free, only at an unmapping]. Card
  again ruled out: 0 changes with no fault and no tell.
- **Open points of section 8:** the run's addresses differ (0x51f664000 / 0x11f68c000 do not recur), so they are
  settled by kind, not by address:
  - textures of 136933's exact shape do hold H-V1 virtual slots inside the extent the layer computes;
  - but with stale classes shown above, H-V1 cannot say where such a texture really ends. Not settled by address.

**Answer to the stage:**
- MISSES 0, but the restricted look answers only 1.5 % of the looks without a digest (0.30 of 19.9 a frame,
  0.011 of 2.73 MiB).
- And its class source is unsafe: 4 untold changes in slots classed physical, all title metadata.
- Going live would delete ~0.3 looks / 0.01 MiB a frame of the textures' fallback and nothing of the views' looks.
  **Not worth going live; not safe as is.**
- What would make it both: authoritative classes.
  - Clear a slot's class at the resource's free (the allocator's free path, the counterpart of H-V1's 0x14014c800).
  - Keep classes across the queued map, so the 98 % unclassed pages get one.
  - That is H-V1 / views-class work; then re-verify with this same switch.
- Not done: the views' look (other path), `1`, a timing run.

## 10. Task A: both hooks together in the open world and the prison (engineer U4, 2026-12-02) [M]

Build uploads-6 (113e1a6), the sets `tools\up\both1-s-ow.set` / `both1-s-prison.set` = U2's `cbon1-s-*` sets +
`VICTORY_DE_AFTER=1;VICTORY_DE_AFTER_KEEP=0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`. Told and card checks,
captures at the controls' frames; series-s, 600 s each.

| | `up-both1-s-ow` (13:05) | `up-both1-s-prison` (14:03) |
|---|---|---|
| run | complete, exit 0, 18.9 fps with the checks | complete, exit 0, 29.5 fps with the checks |
| left out hook / ERROR / device removed | 0 / 0 / 0 | 0 / 0 / 0 |
| told check | stale 0; gate PASS 141, FAIL 0 (no let-offs) | stale 0; gate PASS 141, FAIL 0 |
| card check | THE BUG 0 | THE BUG 0 |
| pool (bound) K1-K3 | 0 (K4 42,103 words) | 0 (K4 1,022 words) |
| pool pages, fewest free of 216 | 96 | 109 |
| table constants bound in place a frame (median) | 9,982 | 5,353 |
| E in flight at the check | 1.85 a frame (DE alone 1.81, CB alone 0.75) | 0.38 (DE alone 0.38, CB alone 0.19) |

- **Pictures, full size, clean:** open world: matched view 1750 against `cbon1` (the player on the deck rail; pose
  differs by animation time only), the face close up 3950, the deck 5950. Prison: matched view 2825 against `cbon1`
  (the cell window, the yard behind the glass), the dormitory 4950, a cutscene face 1750.
- Meters (census.py, warm lines; not timing figures, the checks run): OW ledger ring entries 15.7k a frame, drain 1.74
  ms, D/E read as told 12.2 MiB; prison ring entries 5.2k, drain 0.86 ms, fills 1,138 a frame (427 KB).
- **Both hooks together pass every gate in the open world and the prison.** With 5.3 (city) they pass in all three scenes.

## 11. Task B: vertex and index data outside the shared section (engineer U4, 2026-12-02)

**Existing counters first [M, `up-both1-s-city`, `up-both1-s-ow`, medians of the lines after 100]:** `refresh steps
queued per frame by what asked them` gives VB/IB refresh steps (new / already queued in the list), and `wc in place`
gives the new ones bound in the arena. Neither line says where the rest lies, or which path takes it:

| | VB new steps (MB) / again | of them in the arena | IB new steps (MB) / again | of them in the arena |
|---|---|---|---|---|
| city | 24 (0.1) / 59 | 9 | 29 (0.0) / 349 | 28 |
| open world | 26 (1.1) / 55 | 9 | 29 (0.2) / 488 | 27 |

**So a census switch [D, my code]:** `VICTORY_VB_CENSUS=1` (branch `upload-hooks` **f7d94be** = folder **uploads-7**,
diagnostics only, default off, `vbcensus.rs`). `Draw::prepare_for_once` is the only IASetVertexBuffers /
IASetIndexBuffer path. The switch counts each bind there by kind and by `refclass::class_of` (section-group members
apart): binds, the bound range's bytes, the time of its `Shadow::refresh` call, and samples outside the arena and the
section. Reader: `tools\up\vbcensus.py <label>`.

**Run `up-vb1-s-ow`** (uploads-7, open world, both hooks: `VICTORY_CB_PLACE=1;VICTORY_DE_AFTER=1` + the 4-site list,
`VICTORY_REFCLASS=1;VICTORY_VB_CENSUS=1`, no checks; set `tools\up\vb1-s-ow.set`; 600 s, 15:14-15:25 UTC; complete,
exit 0, left out hook 0, ERROR 0, device removed 0) [M; 665 lines after the first 2 min]:

| kind | class (path) | binds a frame | bound range MiB a frame | how it reaches the card | told? |
|---|---|---|---|---|---|
| vertex | in place (the wc arena) | 47.0 | 0.023 | bound in place, nothing copied (a clean look per refresh step) | yes (wc tells) |
| vertex | pool C (per-draw tables) | 12.9 | 0.053 | the pool's copy (pull) | yes (pool submit tell) |
| vertex | **cached GPU memory (old path)** | **7.6** | 6.06 (ranges to the buffer's end) | refresh takes after write-watch askings | **no** |
| index | in place (the wc arena) | 459.7 | 0.073 | bound in place | yes |
| index | **cached GPU memory (old path)** | **7.6** | 2.62 | as above | **no** |
| either | section members (the shared section) | **0** | 0 | (the section is read through views, never bound as VB/IB) | - |
| all | refresh calls at the bind (translating threads) | 535 | | 0.053 ms a frame in all | |

- **What is left:** ~15 VB/IB binds a frame in the title's cached GPU memory (heaps 0/4). Sample addresses
  0x9047_xxxxx-0x9048_xxxxx and 0x91e6_xxxxx-0x91e8_xxxxx; VB strides 12-16 B; VB starts step through one block a few
  KiB apart (0x904828910, 0x90482a9b0, 0x90482d210, ...): sub-allocations of one block [M samples; I].
- **Its cost** is inside the cached class: 74.7 refresh parts a frame for all kinds, 0.36 thread-ms (0.05 on the
  submitting thread), 0.36 MiB taken, 22.5 kernel askings (42.6 MiB) a frame. The VB/IB binds are ~15 of those 75
  parts, so ~0.07 thread-ms and ~0.01 ms on the submitting thread [I, a share by count].
- **Writers [D: ledger-implementation-notes.md, item 2 and 2b; I for the match]:** the dynamic-vertex sub-allocator
  **0x14517a290** (82 callers), hooked by the existing `VICTORY_TOLD_DYN_VERTS=1` (default off, not in the bench
  configuration): it tells the sub-blocks it hands out of its cached block. It measured 0.9 sub-blocks a frame told
  against 16.5 calls taking a new block through 0x14517a480 in the open world. The rest of the cached writers are
  round 32's list (chunk tables 0x144dbd700 / 0x144dbda30, memcpy sites; `VICTORY_TOLD_CACHED_WRITERS`).
- **Verdict:** there is **no vertex/index class of its own left to hook**.
  - IB binds are 98 % in place; VB binds 89 % in place or in pool C; both told.
  - The rest (~15 binds, a few KiB changed, ≤ 0.05 ms on the submitting thread for the whole cached class) is the
    cached GPU memory class's.
  - The hook that would tell it exists: `VICTORY_TOLD_DYN_VERTS` (with 0x14517a480's new-block path). The next step
    belongs to item 4 of section 7 (cached GPU memory): `VICTORY_TOLD_CACHED` verify with `VICTORY_TOLD_DYN_VERTS=1`.
  - A separate VB/IB hook would cost more than the ~0.01 ms it could remove (scalpel rule).
- Side note [M]: the in-place binds still cost a clean look per refresh step (the in-place class: 3,896 clean looks,
  0.81 ms a frame of thread time, all kinds; VB/IB are ~13 % of them). Not this lane's (round 28's in-place path).
- **Not verified:** the city and the prison were not censused with the switch (their old counters above agree in
  size); that the cached VB/IB blocks are 0x14517a290's (a stack at the bind, or the DYN_VERTS verify, would show it).

## 12. H-V1's free: the counterpart of 0x14014c640 (engineer U4, 2026-12-02; static design; built and run later on the lead's word: 12.1-12.3)

Tools: `tools\vw\fn.py`, `tools\up\dis.py` (run with `python -I`), `tools\calls.py`, `tools\xref.py` (run without
`-I`: they import `pe.py` beside them), and an 8-byte search of the exe for vtable entries. [D] unless marked.

**The function: 0x144f8ed40(rcx = ctx, rdx = M), the resource map's free.** Sure: high. Why:
- It is the exact mirror of the allocator 0x14014c640(ctx, M):
  - the same lock: both take and give back 0x1471bfad8 (0x140004b40 / 0x144d9dab0);
  - the same M: byte V at +0, byte P at +1, chunk i = {src, DestAddr, Size} at +0x10 + 0x18·i;
  - the same split: Size + 0xfff below 0x10001 is a small chunk of 4 KiB slots, otherwise whole 64 KiB pages.
- It is reached only through two 6-instruction thunks, 0x1428c7050 and 0x144f8ec10 (tail `jmp`, no `E8` caller, no
  rip-relative reference). Each has the shape of an allocator thunk (0x1428c7020 / 0x1450143f0: `call 0x144f8ec40`,
  then ctx = rdx + 0x40 / + 0x38) and **sits in the slot right after it in the same vtables**: alloc at +0x268, free at
  +0x270 (vtables at 0x1462fc610 and 0x1462fc8a0 with 0x1428c7020 / 0x1428c7050, 0x1462fc350 with 0x1450143f0 /
  0x144f8ec10, among six with the first pair).
- What it does, per chunk i in 0..V+P:
  - small: **0x144f8ef80(ctx, DestAddr, ceil(Size / 4 KiB))**, the slot free, the mirror of 0x1452384c0;
  - large: unmap `[DestAddr, + align64K(Size))` through 0x1400f7c20 with kind 3 / 4 / 5 (both views, CPU only, GPU
    only: chosen from the page word's bits 62 / 63, read by 0x144f8ef60 / 0x144f8ef40), then 0x144f8f330(DestAddr,
    bytes) gives the pages back.
- A second path, taken when the word at M+2 is not 0, treats the LAST VIRTUAL chunk (V−1) apart: its pages past
  align64K(w·4 KiB) go back as above, and 16 − (w & 0xf) slots at DestAddr + w·4 KiB through 0x144f8ef80; the loop then
  skips chunk V−1. The allocator never writes M+2; who does is NOT found [open; I: a later trim of a large virtual
  chunk whose tail page became slots].

**The slot free 0x144f8ef80(rcx = ctx, rdx = CPU-view address, r8d = 4 KiB slots).** It checks the address against
the CPU view (base 0x149e1dac0, size 0x149e1dac8; outside: `int3`), asks 0x144f8f040(slot, n) whether the 64 KiB page
is now empty (then unmaps it, kind 3, as re-view-writers.md 3b says), and tail-jumps to 0x144f8f0a0(slot, n). Its
only callers: 0x144f8ed40 (twice: 0x144f8ee22 the loop, 0x144f8eec3 the M+2 path) and 0x14014c640's failure cleanup
(0x14014c86a, slots H-V1 was never told). **Every release of a 4 KiB slot passes it.** 0x144f8f040 and 0x144f8f0a0
have no other caller; 0x1452384c0 (the only slot allocator) is called only from 0x14014c640.

**Callers of the free.** Virtual calls through slot +0x270; not resolved: `.text` has 30 `call [reg+0x270]` sites; the
five I read belong to other classes (UI, float state). [open; a runtime stack at the hook would name them in one run]

**Two facts from the H-V1 code (views-writer branch, `ledger\told.rs`) the design must meet [D]:**
- `chunks_told` marks EVERY chunk, large ones too (whole 64 KiB pages), in `SLOT_MASKS` (a u32 per 64 KiB page: low
  16 bits virtual, high 16 physical) and stamps the page (`stamp_tell`).
- A class is cleared only by `view_unmapped` (an unmapping, or a queued map with no recent tell). The title queues
  its map commands (0x14221bad0), so a free's unmapping reaches the layer later than the free, and a slot freed
  without its page going empty is never cleared at all.
- And one fact from the exe: 0x1443c4830 (callers 0x140122ce0, 0x14034bc70) takes whole 64 KiB pages from the same page
  allocator 0x14221b9e0 and returns them as GPU-view addresses; H-V1 never sees those allocations.

**The hook's design (H-V1F):**
- **Where:** the entry of 0x144f8ed40, one patch, the counterpart of H-V1 (one tell per resource, the same M).
  - Entry `41 57 41 56 41 55` (push r15 / r14 / r13, 6 bytes) -> `E9 rel32 90`.
  - Stub: `push rcx; push rdx; sub rsp, 0x28; mov rcx, rdx; call chunks_freed; add rsp, 0x28; pop rdx; pop rcx;
    push r15; push r14; push r13; jmp 0x144f8ed46`. At 0x144f8ed46 the function's own unwind codes (offset 6, the three
    pushes done) hold.
  - Pattern: the function's first 0x30 bytes up to the `lea rcx, [rip+..]` of its lock; check one hit.
  - Alternative H-V1Fb: the slot free's entry 0x144f8ef80, `41 57 41 56 56` (5 bytes, an instruction boundary) ->
    `E9 rel32`; pattern `41 57 41 56 56 57 53 48 83 EC 20 4C 8B 3D ?? ?? ?? ?? 44 89 C6 48 89 D7 48 89 CB` (27 B, 1 hit
    at 0x144f8ef80). It sees every slot release (also the M+2 path's) but not the large chunks.
- **What:** `chunks_freed(M)` = `chunks_told` with the masks' bits CLEARED (both classes) over the ranges the function
  gives back (the M+2 path's too). A slot that was virtual gives its alias guard back, as `mark` does when a slot
  turns physical (under `VICTORY_VIEW_SLOTS=1` a stale VIRTUAL class leaves a 4 KiB page unguarded [I]). Done in line,
  in the title's thread, under the title's lock 0x1471bfad8, which the allocator takes too: a free and the next
  allocation of the same slots are ordered exactly (clear, then H-V1's mark). Never through a queue. No tell stamp:
  the page's other slots keep their classes through a later queued map as today.
- **Cost:** one Rust call per resource freed, on the title's unloading thread (whoever calls the vtable's +0x270): V+P
  atomic AND-NOTs on u32 masks, a few ns each. **Nothing on the submitting thread**; the looks' cost is U3's (section 9).
- **What it fixes and what it cannot:**
  - It ends classes left on freed slots and freed large pages (the slot that keeps a dead resource's PHYSICAL class
    while it is free, or while it is reused by an allocation H-V1 does not see, such as 0x1443c4830's pages). [I]
  - It does not add classes: the 98 % of looks with an unclassed page (section 9) are the queued-map problem, not this.
  - If the title runs a resource's destructors BEFORE it frees the map (the usual teardown order) [I], stores of
    those destructors into the resource's own slots still meet the slot's live class. If that class is PHYSICAL, the
    title keeps objects in a physical chunk, and no class per slot can separate texels from metadata. The verify
    below tells the two cases apart.
- **Verify (one run, U3's switches, the views-writer branch plus the hook in verify form):**
  - Counters to add: classes cleared at the free per 5 s, beside `view slots`' "cleared at an unmapping".
  - Per untold change: was its slot freed since its class was set?
  - Gate: in `VICTORY_VIEWS_WRITER`'s table, "UNTOLD changes by slot class: PHYSICAL" = 0 (it was 4 in `up-vw2-s-city`).
  - If it stays above 0 with every such slot NOT freed since its tell: the stores are into a live physical chunk.
    Then per-slot classes are not enough, and the look must test the texture's own chunk range per resource, which
    H-V1 can keep from M.
  - `VICTORY_TEX_SLOT_LOOK=verify` must keep MISSES 0; its coverage is not expected to move.
- **Not verified (at design time):** the virtual callers of +0x270; the writer of M+2; whether the layer sees kinds 4
  and 5 as unmappings.

### 12.1 H-V1F built and verified once in the city (the lead's go-ahead, 2026-12-02) [M; D = my code]

**Built [D]:** branch **`hv1-free`**, cut from `views-writer` 9df4e35 (not merged into `upload-hooks`: the two diverge
by 18 / 31 commits), commit **9c242d7** = folder **views-writer-3** (sha256 cc97515b...c5; `tools\vw\vw-build-new.sh`,
clean). `VICTORY_VIEW_SLOTS_FREE=1` (default off), in `ledger\told.rs`:
- the entry stub at 0x144f8ed40 (pattern of its first 0x2a bytes, one hit; `push r15/r14/r13` replayed with their
  unwind codes, as Bink's prologue is);
- `chunks_freed(M)` clears both class bits over exactly what the function gives back (the M+2 path's tail too), and
  stamps each 4 KiB slot's free on the slots' clock;
- a slot that was virtual gives its alias guard back (re-armed by the classes as they are now);
- line `view slots freed (H-V1F ...)`.
- `VICTORY_VIEWS_WRITER` now keeps each title fault's slot class AT THE FAULT and counts whether the title gave the
  slot back between the fault and the look.

**Run `up-hv1f-s-city`** (views-writer-3; `up-vw2-s-city`'s exact switches + `VICTORY_VIEW_SLOTS_FREE=1`, set
`tools\up\hv1f-s-city.set`; city, series-s, 600 s, 14:36-14:48 UTC): complete, exit 0, 19.2 fps (diagnostics); left
out hook 0, ERROR 0, device removed 0; hooked at +0x4f8ed40. Told check stale 0, gate PASS 142 / FAIL 0, THE BUG 0.

| | `up-vw2-s-city` (U3, no free hook) | `up-hv1f-s-city` (H-V1F) |
|---|---|---|
| **UNTOLD changes in PHYSICAL slots** | **4** | **0** (untold: no class 13, virtual 7) |
| title faults on watched pages | 259 at 46 sites; 34 into slots classed PHYSICAL at the look | 40; 10 into slots PHYSICAL at the look, all >1 KiB and told |
| the same, by class AT THE FAULT | (not recorded) | **virtual 40 (given back after the fault 30, not 10); PHYSICAL 0** |
| classes cleared at an unmapping, run | 247,775 | **0** (each page's classes were already cleared at the free) |
| classes cleared at a free | - | 143 virtual + 183 physical 4 KiB slots a frame (run mean; 9.3 maps freed a frame after 120 s, 294 slots) |
| slot-restricted look: MISSES / applicable | 0 / 0.34 of 19.9 a frame | 0 (246,680 looks) / 0.14 of 18.3 a frame (no class on a page: 18.1) |

- **Answer: 0 untold changes in PHYSICAL slots, and every title metadata store hit a slot that was VIRTUAL when the
  store was made.** None was a store into a live physical chunk (caveat 2 does not occur in this run). 30 of the
  40 were a teardown: the title gave the slot back after the store. 10 such slots were PHYSICAL by the look, because
  a new resource took them (their changes are texel-sized and told). So U3's 4 were stale classes (case 1), and H-V1F
  ends them. **(Corrected in 12.3: the off control also had 0, so these runs do not show that H-V1F removed them.)**
- The 247,775 clears at an unmapping drop to 0: the free comes before every unmapping of a classed page, so the hook
  covers the unmapping path too [I from the counts].
- Cost [M counts, I time]: ~9 maps and ~300 slots a frame on the title's unloading thread (an atomic AND per slot);
  nothing on the submitting thread.
- **Not settled:** one run, the city only, 10 pages watched (U3: 16), 40 title faults (U3: 259): the PHYSICAL-at-fault
  count of 0 rests on fewer faults than U3's run saw. Coverage is unchanged, as expected: 99 % of the looks still meet
  a page with no class (the queued-map step, below). Pictures: 4000 matches `up-vw2-s-city` (shirt print right);
  frames 8000 / 9000 show the player standing in a road (the route went elsewhere than in U3's run). The asphalt
  there has dark blocky patches and black spots; no control of that view was found, so NOT verified.
- **The unclassed 99 % (superseded by 12.2: the queued map is NOT the cause):** H-V1 tells at allocation and the title queues the page's map
  (0x14221bad0), so `view_unmapped(mapped=true)` keeps a tell only if it is newer than the page's last map event and
  at most 8 frames old (`SLOT_KEEP_FRAMES`). What it would take: the map path keeps a page's classes unless an
  unmapping came after the tell (with H-V1F the free clears them first, so a map no longer needs to clear stale ones),
  i.e. drop the "recent" and "newer than the last map" conditions for maps, and keep clearing at unmappings. Then
  re-run `VICTORY_TEX_SLOT_LOOK=verify` for coverage and MISSES.

### 12.2 KEEP and the unclassed looks' split (the lead's next step) [M; D = my code]

**Built [D]:** `hv1-free` **da53aae** = folder **views-writer-4** (sha256 2ee31b35...dd5, clean).
- `VICTORY_VIEW_SLOTS_KEEP=1` (default off; only with `VICTORY_VIEW_SLOTS_FREE=1`): a queued map keeps the page's
  classes whatever their age; only a free or an unmapping clears.
- `VICTORY_TEX_SLOT_LOOK=verify` splits the unclassed looks by why (`ledger::view_slot_state`):
  - a page outside the views;
  - a page given back by the title (H-V1F's stamp) and untold since;
  - a page in the views never told;
  - no classed page at all;
  - classed pages followed only by unclassed ones (the range runs past its classes).
  The first 24 are named with their ranges.

**Before the run [M, `up-hv1f-s-city`]:** queued maps cleared NO class in the whole run (0 in 142 lines; U3's run
had 247,775 clears). So KEEP was expected to change nothing.

**Run `up-hv1k-s-city`** (views-writer-4, `up-vw2-s-city`'s switches + `VICTORY_VIEW_SLOTS_FREE=1;
VICTORY_VIEW_SLOTS_KEEP=1`, captures 4000-13000; set `tools\up\hv1k-s-city.set`; city, 600 s, 15:38-15:50 UTC):
complete, exit 0, 20.3 fps; left out hook 0, ERROR 0, device removed 0; told stale 0, gate PASS 141 / FAIL 0, THE
BUG 0.

| per frame, lines after the first 2 min | `up-hv1f-s-city` (FREE) | `up-hv1k-s-city` (FREE + KEEP) |
|---|---|---|
| looks over memory shown twice | 20.5 (2.86 MiB) | 18.6 (2.66 MiB) |
| the restricted look answers "same" (a digest saved) | 0.64 (0.070 MiB) | 0.69 (0.109 MiB) |
| it says "changed" | 0.14 | 0.11 |
| not applicable: a page with no class | 19.7 (96 %) | 17.8 (96 %) |
| MISSES (run) | 0 of 246,680 | **0 of 244,177** |
| UNTOLD changes in PHYSICAL slots | 0 | **0** (no class 8, virtual 20) |
| title faults by class AT THE FAULT | virtual 40, PHYSICAL 0 | **virtual 80 (36 given back after), PHYSICAL 0** |
| classes cleared by a map or an unmapping (run) | 0 | 13 |

- **KEEP changes nothing that matters** (0.64 -> 0.69 "same" a frame, within run-to-run noise). As expected, because no
  map was clearing classes. No kept class outlived its resource: no title store hit a slot classed PHYSICAL at the store.
- **Why the looks have no class [M, the split]:** 17.6 unclassed looks a frame; **17.6 of them have no classed page at
  all**. Outside the views 0; the range running past its classes 0. Their pages: given back by the title and untold
  since, 9.8 a frame; never told, 8.0 (a look counts under each it holds). Named examples are in the GPU view (0x5_0000_0000 +): serial 1624
  128x128 f99 at 0x573c00000 +0x10000, serial 1630 at 0x573e00000 +0x10000 (whole 64 KiB pages), serial 1632 128x128
  f71 at 0x56fcbc000 +0x3000.
- **So the cause is "never told": these textures' memory is not allocated through 0x14014c640.** Often it reuses
  pages a resource map gave back. **Allocator candidates [D, static; I for the match]:**
  - **0x1443c4830**: whole 64 KiB pages from the same page allocator 0x14221b9e0 that 0x14014c640 uses for large
    chunks, returned as GPU-view addresses (`page - [0x149e1dac0] + [0x149e1dad0]`). Callers: 0x140122ce0 (from
    0x144fd22d0) and 0x14034bc70.
  - **0x14034bc70**: takes a lock, gives sizes >= 0x10000 whole pages through 0x1443c4830, and sub-allocates smaller
    ones through 0x1428cb9b0. Callers: 0x140122ce0 (twice) and 0x145204d60. That fits both shapes above: whole pages,
    and 0x3000 pieces inside a page.
  - Their free is probably 0x144f8f330, reached through the tail jump at 0x14041dbee (code with no unwind data) [I].
  - **Stopped here, as the lead asked.** A tell of these allocations (address, size: GPU texture memory) would give
    the textures' pages a class, PHYSICAL in effect. Not designed or built.
- Pictures [M]: frames 4000 and 11000 show the shirt print right. The road view of `up-hv1f-s-city` 8000 / 9000 did
  not recur in this run. The control follows in 12.3.

### 12.3 The off control `up-hv1k0-s-city` (views-writer-4, the same switches and frames, FREE and KEEP off) [M]

Set `tools\up\hv1k0-s-city.set`; city, 600 s, 16:02-16:14 UTC: complete, exit 0, 17.6 fps; left out hook 0, ERROR 0,
device removed 0; told stale 0, gate PASS 142 / FAIL 0, THE BUG 0.
- **UNTOLD changes in PHYSICAL slots 0 here too** (untold: virtual 50). Title faults 67, by class AT THE FAULT: virtual
  67, PHYSICAL 0.
- Slot look, off: 25.6 looks a frame, "same" answered 0.49 (1.9 %), a page with no class 24.9 (97.5 %), MISSES 0 of
  288,031. With FREE + KEEP (12.2): 0.69 of 18.6 (3.7 %). The coverage stays near nothing either way.
- **Correction to 12.1:** U3's 4 (one page, frames 13418-13437 of one run) are rare. Three runs, with and without the
  hook, show none, so these runs do not show that H-V1F removed them. What they do show, over 187 title faults:
  every title metadata store hit a slot that was VIRTUAL at the store. Stores into a live physical chunk (the case that
  would make per-slot classes useless) never occur.
  - U3's 4 were either stale classes, which H-V1F ends [D], or a slot reallocated PHYSICAL between the store and the
    look [I]. The second is harmless: the store belongs to the old owner's lifetime.
  - The look-time gate cannot tell the two apart. The class-at-fault count can, so it is the measure to keep.
- **The road view: not settled.** Neither `up-hv1k` nor this control walked into that road. A colour search of every
  capture folder for its yellow lines found no other capture of it (best overlap 0.10), so no control exists.
  - For "old": H-V1F only clears classes and gives alias guards back, which means more guarding, and it writes no
    texture or buffer bytes [D].
  - Also for "old": the patches look like the city's known asphalt fault (binding-rewrite-design.md, `th-cw1`: dark
    pieces with straight polygon edges, lane markings drawn on top, following draws).
  - Against: one run, seen once.
  - To settle it: a replay that walks into that road (not found in the existing save routes), with H-V1F on and off.

## 13. H-V2: the textures' streaming memory, told at its allocation and its free (engineer U5, 2026-12-02)

### 13.0 Static [D] (`tools\vw\fn.py`, `tools\up\dis.py`, `tools\calls.py`, `tools\xref.py`; two byte tables read from the exe)

**The allocator: 0x1443c4830(rcx = bytes) -> GPU-view address.** Sure: high.
- Body: `sub rsp, 0x28; call 0x14221b9e0; add rax, [0x149e1dad0]; sub rax, [0x149e1dac0]; add rsp, 0x28; ret`, i.e. whole
  64 KiB pages of the page allocator 0x14221b9e0 (`n = bytes >> 16`: callers pass whole pages), the one 0x14014c640
  takes its large chunks from, returned in the GPU view.
- Its only four calls (no `jmp`, no other reference): 0x140122e66, 0x140122f52 in the texture streamer 0x140122ce0
  (a texture's full size `[desc+0x2c]`; the address it keeps is page + word `[desc+0x30]`), 0x14034bcaa, 0x14034bd61
  in the sub-allocator.
- The streamer 0x140122ce0 (from 0x144fd22d0) walks a ring of requests `{tagged texture pointer, new address}`; each
  asks a mip-level count (`desc+0x20`: a word per level count, in 4 KiB) and gets new memory for it [D for the
  shape, I for "mip levels"].

**The sub-allocator: 0x14034bc70(ecx = bytes, rdx = &counter) -> GPU-view address**, lock 0x149c3e0e8. Callers:
0x140122edc, 0x140123021 (the streamer) and 0x145204d83 (0x145204d60, called by the streamer). Sure: high.
- Sizes come rounded by 0x144fd2840: up to 96 KiB to a class (table 0x1465f6d20): 4, 8, 16, 32, 48, 64, 96 KiB;
  above, to 64 KiB.
- 64 KiB and more, but 96 KiB: whole pages, 0x1443c4830(bytes).
- Otherwise a piece: a tree keyed by piece size (root 0x149c3e0d8) of blocks `{next, base, free mask, total, piece
  size, free count, count}`. A new block is 0x1443c4830(count x size), count from table 0x1465f6d40:
  **16x4, 8x8, 4x16, 2x32 KiB (one page); 4x48, 2x96 KiB (three pages)**. A piece = base + index x size, the lowest
  free bit. **Each block holds pieces of ONE size and nothing else, and they fill its pages exactly.**

**The frees.** Sure: high (the byte mirrors: same lock, same counters 0x149c3e0c8 / 0x149c3e0d0, the inverse view
arithmetic).
- 0x1403716a0(rcx = address, edx = bytes, r8 = &counter), the sub-allocator's free, same lock. Callers 0x140121ee7
  (0x140121c70, the streamer's free) and 0x14521d54e (0x14521d530). Whole pages go to 0x14041dbe0; a piece sets its
  bit; a block whose pieces are all free is unlinked and its pages go to 0x14041dbe0.
- 0x14041dbe0(GPU address, bytes) = GPU -> CPU view, tail jump to **0x144f8f330(CPU address, bytes), the page free**
  (U4's "probably" confirmed). 0x14041dbe0's callers: 0x140121e62 (the streamer's full-size free), the two above,
  0x14041dbc2, 0x1443c501e (0x1443c4fc0, which reads the sub-allocator's tree and counters: a trim [I]; not read).
- 0x144f8f330's other callers: 0x14014c859 (0x14014c640's failure path), 0x144f8edf1 / 0x144f8ef20 (H-V1F's large
  chunks). **Every whole-page free passes it.**
- 0x1428cb9b0(2 | 5, CPU address, bytes) at each allocation / free: a tracker's event [I].

**Resource bytes only?** [D for the paths, I for "only"]: every caller of both allocators is the texture streamer,
and no other code places anything in their pages. Open: in the streamer's full-size path the texture's address is
page + word `[desc+0x30]`; what the first `[desc+0x30]` bytes hold is not read. The verify's gate (title stores into
slots H-V2 classed) answers it by measurement.

### 13.1 H-V2 built and verified once in the city [D = my code; M]

**Built [D]:** branch `hv1-free` **19cd97b** = folder **views-writer-5** (sha256 28b54cd2...13d6; `vw-build-new.sh`
through safe-build, clean). `VICTORY_VIEW_SLOTS_TEX=1` (default off; needs `VICTORY_VIEW_SLOTS_FREE=1`), `ledger\told.rs`:
- **Allocation:** the four `call 0x1443c4830` are retargeted (`redirect_call`, one 16-byte store each) to a wrapper
  of ours (`push rbx; sub rsp, 0x20; call 0x1443c4830; tex_told(address, bytes); ret`, its own unwind entry). It
  classes `[address, + align64K(bytes))` PHYSICAL (H-V1's `mark`, with its tell stamp) and flags each page "H-V2". Runs
  on the allocating thread; for two of the calls it is under the sub-allocator's lock.
- **Free:** an entry stub at 0x144f8f330 (Bink's prologue replayed, as the generic lock's hook) clears both classes
  over `[address, + align64K(bytes))` (U4's `unmark`, with the free stamp) on the freeing thread, before the pages go
  back. It is hooked before the calls are retargeted.
- Found by patterns, one hit each; the views' globals in both functions are checked; 4 calls exactly or none.
- Granularity: whole pages. A free piece inside a live block keeps PHYSICAL; only a piece of the same size can come
  there.
- `VICTORY_VIEWS_WRITER` also counts untold changes and title faults into slots PHYSICAL by H-V2 (at the fault).
- Line `view slots of the textures' pages (H-V2 ...)`.

**Run `up-hv2-s-city`** (views-writer-5; `hv1k-s-city.set` + `VICTORY_VIEW_SLOTS_TEX=1;VICTORY_PIPELINE_SLOW=0`, set
`tools\up\hv2-s-city.set`; city, series-s, 600 s, 18:32-18:45 UTC): complete, exit 0, 16.9 fps (diagnostics;
start-up pipelines made in play to +84 s); hooked: free +0x4f8f330, calls +0x122e66 +0x122f52 +0x34bcaa +0x34bd61,
redirected 4. Left out hook 0, ERROR 0, device removed 0.
- **Gates [M]: all pass.**
  - Slot look MISSES **0** in 233,148 looks.
  - UNTOLD changes in PHYSICAL slots **0** (untold: no class 3, virtual 23); in H-V2 slots 0.
  - The title's faults: 58, by class AT THE FAULT **virtual 58 (given back after 25), PHYSICAL 0; into H-V2 slots
    0**. No metadata store into a slot H-V2 classed.
  - Told check stale 0 (143 lines), gate PASS 143 / FAIL 0, card check THE BUG 0 (143 lines).
- **H-V2's own counts [M, after 2 min, 10,216 frames]:** 2.27 allocations and 20.9 pages classed a frame, 4.88 page
  frees a frame (47 % of them H-V2's pages, the rest older than the hook or H-V1F's large chunks, already cleared).
  ~89,600 pages (5.5 GiB) classed by H-V2 at a time.
- **Coverage [M, means of the 600 one-second lines after 2 min; `up-hv1k-s-city` by the same script]:**

| per frame | `up-hv1k-s-city` (H-V1 + FREE + KEEP) | `up-hv2-s-city` (+ H-V2) |
|---|---|---|
| looks over memory shown twice | 17.2 (2.70 MiB) | 20.6 (3.23 MiB) |
| the restricted look applies | 0.32 (2 %) | **18.3 (89 %)** |
| it answers "same" (a digest saved) | 0.28 (0.006 MiB) | **11.8 (1.06 MiB)** |
| it answers "changed" | 0.04 | 6.45 (the digest found the same after it: 0.41) |
| not applicable: a page with no class | 16.9 | **2.35** |
| MISSES (run) | 0 of 244,177 | **0 of 233,148** |
| "same" while only virtual slots changed (run) | 0 | **9** |

- **What is still unclassed [M, the split; a look counts under each reason it holds]:** 3.17 unclassed looks a frame
  by the split's own count: **the range runs past its classes 2.87**, a page in the views never told 1.95, a page
  given back and untold since 1.29; no classed page at all 0.00, outside the views 0.00. So the rest is the layer's
  computed extent running past the texture's real allocation [I: a streamed texture holds fewer mip levels than
  its shape; e.g. serial 4736 512x512 f71 mips 8 = 0x2b000 has PHYSICAL +0x0..+0xc000 (a 48 KiB piece) and
  +0x1c000..+0x29000 (other pieces), VIRTUAL +0x29000..+0x2a000]. That is also where the 9 "same over virtual-only
  changes" come from: title object bytes in a neighbour's slot inside the over-long extent.
- **Pictures [M]:** frames 4000, 8000 and 11000 at full size: the floral shirt print right in all three (4000 close
  up beside the green-shirted pedestrian; 8000 and 11000 by the white fence in the alley). Verify mode: the digest
  decided every upload.

### 13.2 What going live would delete (design only; nothing run live) [I unless marked]

- **The textures' digest fallback (`VICTORY_TEX_SLOT_LOOK=1`):** for 18.3 of the 20.6 looks a frame [M] the slot
  answer replaces the read-and-digest: "same" 11.8 a frame / 1.06 MiB not read again [M]; "changed" 6.45 a frame
  uploaded without a digest first. The digest stays for 2.35 looks a frame (the over-long extents above). Before
  going live:
  - the 9 "same" over virtual-only changes [M]: right by the classes, but the layer's copy of the extent's tail (a
    neighbour's object bytes) would stay old. Harmless only if no sampler reads past the texture's real levels: NOT
    verified. Scalpel: end the restricted look's range at the texture's last PHYSICAL slot, or at the allocation's
    end once H-V2 keeps it.
  - 0.41 a frame "changed" where the digest found the same [M]: a cost (one upload the digest would have saved), not
    a wrong picture.
  - a timing pair and pictures with `=1`.
- **The views' "anything new?" look** (another path: the ledger's copies; 1,754 looks / 1.30 ms of path a frame in
  the city, 96 % find nothing): give each 64 KiB page a generation bumped only by a tell (or one of our kernel writes)
  that covers a PHYSICAL slot of it (H-V1 or H-V2). A copy keeps the highest generation of its pages at its last look;
  "nothing new" = no page of its range has a newer one (per copy: O(1) with a copy-level generation bumped by the
  tell's walk). Title metadata stores (virtual slots) bump nothing; pages with no class keep today's look. Cost on the
  tell path (title threads, at a tell), nothing on the submitting thread but the compare. Verify like the textures':
  a MISS = "nothing new" while a physical slot's bytes differ.

**Not verified:** one run, the city only (open world and prison not run); 9 pages watched by the views writer; the
header bytes of the streamer's full-size path (no title store hit them in this run, by the gate); the callers of
0x14041db90 / 0x1443c4fc0 (covered by the hook at 0x144f8f330 anyway); `=1`; a timing run.
