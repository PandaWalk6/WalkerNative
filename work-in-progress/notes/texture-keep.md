# Texture keep: the churn while the player moves (engineer M1, 2026-12-03/04)

Branch `keep` (worktree `candidate-5080-keep`, from `chainscan` b4c94cc), commit `5978261`, local only.
Build folder `keep-1` (sha256 04277fa7...643e3), built by `fault-sites/tools/keep-build.sh` through safe-build.
Reader for the new counters: `python fault-sites/tools/keepcost.py <label> [...]` (also prints the old counters for
older runs).

## Summary
- Every copy let go in a moving run is let go by the room rule (88 % -> 85 % of ADJUSTED use), in sweeps of ~470 MB
  (~9,600 copies) every ~12-15 s. The minimum idle (5 s) never limits it: the copies it takes were idle 20-160 s, the
  last one per sweep ~50 s on average.
- `VICTORY_KEEP_AGAIN=4` (my switch: made-again copies go as if idle 4x shorter) did NOT cut made-again: inside the
  replay spread on every ratio. It moves churn from repeat offenders to first-timers. Leave it off.
- The room sweep's cost is the clearer finding: 43 ms whole on average, 70 ms at worst, growing with play time (23 ->
  60 ms over 10 minutes), because each sweep re-sorts and walks every texture ever let go (150,000 of 159,000 entries
  walked per sweep find no copy). The existing `VICTORY_SWEEP_USED_ZERO=1` removes those: 23.9 ms average, 46.5 ms
  worst, flat at ~27 ms after the first minutes; it changes no choice of copy. One run; frame figures improved but
  inside the replay spread.
- The headline "made again" counter also counts "grown" replacements: ~20 % of it is not eviction churn.

## 1. What the logs said before any change (owner's play and replays; read-only)
Runs: `lead-rec-owner-x-city` (owner, 10 min moving), `lead-rep-owner1/2-x-city`, `lead-mv-split/texpar-x-city`
(replays of that route), `lead-lto-base2-x-city` (standing, 7 min).

Who lets copies go - owner: 442,229 let go (22,688 MB), 442,227 by the room rule in 46 sweeps; made again 142,341
(7,254 MB), 142,292 of them let go by the room rule; idle sweep / unmap / free release: 0 (the last two are off in
this base). Standing: 86,882 in 9 sweeps, 8,804 made again. "Passes that made none for lack of room": 0 (owner), 0-1
(replays): the 90 % admission limit is almost never reached because the room rule fires at 88 % first.

The room rule's sawtooth: ADJUSTED use climbs to 88 % (~12,940 MB of ~14,700), one sweep frees 3 % of the budget
(440-600 MB, ~9,600 copies of 51 KB on average), the texture pass refills it in ~12 s. Owner: first room sweep 2.5
min in, 46 sweeps in 9.3 min. rep-owner1 once ran 7 sweeps in one 5 s window (2,346 MB; use fell to 77.6 %), its one
"pass that made none for lack of room" (draw.rs retry).

Made again climbs during the run: per minute, made-again / let-go 0.03 -> 0.13 -> 0.26 -> 0.30-0.53 (owner); made
again is 22 % of all copies made over the owner's run (647,863), 30-42 % a minute at the end.

What holds the card when the rule fires (owner, last sweep): raw 13,922 MB of 14,705 (94.7 %), ADJUSTED 12,635
(85.9 %). Title-filled texture copies 4,066 MB (49,745); render-target / host-written copies 3,444 MB (956); card
copies of title buffers 1,426 MB (388); free space inside our texture blocks and page heaps, counted as free by the
rule, ~1,290 MB (blocks: 2,688 MB, 1,646 held, 322 resting, 590 holes; pages: 3,008 MB, 581 free); write-combined
arena 2,199 MB (setting); ~1.5 GB other (section tiles 359 MB, ahead pages 331 MB, heaps, swap chain...). In my
baseline run raw was 14,273 of 14,702 MB (97 %) with 1,770 MB of it free pool space.

Replay spread with today's policy:
| run | let go | made again | again / let go | again / made | none for room | due med / p90 | >100 ms |
|---|---|---|---|---|---|---|---|
| lead-rep-owner1 | 356,335 | 109,335 | 0.307 | 0.200 | 1 | 67 / 394 | 4.12 % |
| lead-rep-owner2 | 380,466 | 112,005 | 0.294 | 0.192 | 0 | 59 / 458 | 2.72 % |
| lead-mv-split (A/B) | 421,435 | 123,009 | 0.292 | 0.200 | 0 | 56 / 635 | 3.63 % |
| lead-mv-texpar (A/B) | 339,416 | 87,694 | 0.258 | 0.167 | 0 | 64 / 655 | 2.44 % |
| lead-mv-upfix (other change) | - | - | - | - | - | - | 3.73 % |

Missing counters (added in `keep`): how soon a made-again copy comes back; how long the copies the rule takes were
idle; whether the same textures cycle; the whole cost of a room sweep (the old "looks" meter times only the walk,
after the scan and sort); the housekeeping line printed fixed 88 / 85 % marks.

Sweep cost, from the code: under the room rule `resource::let_go_idle` orders every texture whose `used` stamp is
older than 5 s, including every texture whose copy was already let go (the stamp stays unless
`VICTORY_SWEEP_USED_ZERO=1`). Those are the oldest, so each sweep sorts them and walks them first (global
`HOST_WRITTEN` lock + hash lookup + the copy's mutex, finding nothing). Owner's walk alone: 11 ms at the first room
sweep, 45-53 ms at the last.

## 2. The change (commit 5978261)
Counters, always on (a few atomics per copy let go / made again; two u32 fields per title texture, `gone_at` and
`again`). A new line every 5 s after "made again by who let the copy go":
`memory housekeeping, the room rule's picks (engineer M1; VICTORY_KEEP_AGAIN=K; marks s / t / h %), since the start:
room sweeps N, X ms each whole (table lock, scan, order, walk), the longest Y ms; per sweep A in the order (B of them
copies made again), C walked, D of those let nothing go (no copy or held); the last one let go idle S s on average;
let go by how long idle: <=5 s .., <=10 s .., ... >320 s ..; of them copies made again before n (MB); made again by
how soon after the copy was let go: <=5 s .. >320 s ..; made again for the 1st time a, 2nd b, 3rd-4th c, 5th or later d`.
The main housekeeping line's high / low now print the real `VICTORY_VRAM_KEEP_PCT` marks
(`host::vram_keep_marks`, parse in `host::keep_marks`, tested).

Switch `VICTORY_KEEP_AGAIN=K` (2..64; unset / 0 / 1 = off): under the room rule an idle copy whose texture was made
again before (and holds its copy) is ordered as if idle K times shorter (`resource::keep_key`). Same target bytes,
same minimum idle, same admission. Off = the old order key exactly. Unit tests: `resource::keep_tests` (4) and
`host::batch::keep_marks_take_three_ordered_percents`, plus the old `textures_are_kept_while_the_card_has_room`: 6/6
pass (`fault-sites/tools/keep-test.log`).

Why that candidate, from section 1: in steady moving play the rule frees a fixed 3 % per sweep and the copies made
per minute are set by the route, so a nearer target only lifts the average texture room by ~1 % of the budget (~150
MB of ~4.3 GB), well inside a +-15 % spread; a longer minimum idle cannot matter (copies taken are idle >= 20 s) until
it stops the rule reaching its target, and then new textures wait at the 90 % limit; counting the pool's free space
differently moves when the rule fires, not what it takes. Which copies go was the remaining lever. K = 4 was chosen
from the warm-up run before any ON run: cut ~50 s idle, re-makes mostly within ~160 s of the let-go, so 4 x 50 s
covers most returns without keeping such copies for ever.

Counter caveat: the existing "made again" (KINDS[4], the headline 142,341) counts at the place a copy is made when
the texture's `gone` flag is set, and `gone` stays set for good. A "grown" replacement (a copy with more levels
replacing one with fewer) of a texture that was ever let go counts as made again too. My "how soon" counts only
re-makes after a stamped let-go; my "1st / 2nd / ..." shares the headline's place and the contamination. NOT fixed in
code (count only when `gone_at != 0`: a one-line change for the next build).

## 3. Runs (route-run.ps1, owner's route, Series X city, build keep-1)
| label | setting | let go | made again (true re-makes) | again / let go (true) | again / made | made in all | none for room | due med / p90 | room sweeps: whole ms avg / max | walked / for nothing per sweep | >100 ms | p99 ms | median ms |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| mk-keep-warm-x-city (240 s, COLD, not counted) | off | 165,492 | 29,467 (23,212) | 0.178 (0.140) | 0.096 | 307,439 | 0 | 52 / 552 | 18: 32.0 / 46.7 | 99,239 / 90,045 | cold | cold | cold |
| mk-keep-off-x-city | off | 336,433 | 93,096 (74,611) | 0.277 (0.222) | 0.181 | 514,024 | 0 | 50 / 533 | 36: 43.2 / 70.2 | 159,365 / 150,020 | 3.82 % | 147 | 40.3 |
| mk-keep-k4-x-city | VICTORY_KEEP_AGAIN=4 | 404,393 | 118,602 (94,057) | 0.293 (0.233) | 0.193 | 615,580 | 0 | 44 / 376 | 44: 49.0 / 86.8 | 182,955 / 173,764 | 5.31 % | 158 | 44.0 |
| mk-keep-zero-x-city | VICTORY_SWEEP_USED_ZERO=1 | 403,932 | 111,647 (91,706) | 0.276 (0.227) | 0.186 | 601,614 | 0 | 60 / 455 | 38: 23.9 / 46.5 | 28,813 / 18,184 | 2.66 % | 132 | 35.3 |

Room sweep whole cost by quarter of the run (ms): off 23 / 38 / 51 / 60; K=4 28 / 43 / 55 / 69; USED_ZERO 16 / 23 / 27 / 27.

Baseline details (mk-keep-off): idle when let go <=20 s 2 %, 20-40 s 16 %, 40-80 s 60 %, 80-160 s 20 %, longer 2 %
(cut 50.3 s); 17.6 % of the copies let go were made-again copies; true re-makes came back <=5 s 5 %, 5-10 s 6 %,
10-20 s 7 %, 20-40 s 12 %, 40-80 s 18 %, 80-160 s 23 %, 160-320 s 21 %, >320 s 8 % after the let-go.

K = 4: ratios inside the spread (also by phase: minutes 8-11 again / made 0.28 against 0.27-0.31 in three
baselines). Its counters: 5th-or-later re-makes 1,897 -> 793, 3rd-4th 9,673 -> 8,397, but 2nd 24,906 -> 31,563;
first-timers went younger (47 % of let-go at 20-40 s idle against 16 %). Nothing starved. Its frame figures were
worse (5.31 % over 100 ms, outside the earlier 2.4-4.1 %), but its replay made 18 % more first-time copies (497k
against 421k), which no eviction policy controls: not attributable from one run. Inferred: made-again copies are not
a separate reusable set as 2Q assumes; when the player moves on they are left behind like the rest, so the order
does not change how much comes back. The room is what sets it.

USED_ZERO: made-again unchanged (as it must be); the room sweep 45 % cheaper on average, 34 % at worst, and no
longer growing with play time, although this replay let go 20 % more than the baseline. What remains (~25 ms) is the
scan of every title texture (~400k, most with no copy) plus ordering ~65k entries and walking ~29k, of which ~18k
are copies still held by a slot or list. Frame figures were the best of my three (2.66 % over 100 ms, p99 132, median
35.3) but inside the replays' spread (2.44-4.12 %): not proven by frame time, only by the sweep counter.

## 4. How to switch
- `VICTORY_KEEP_AGAIN=4` (any 2..64) turns my order on; unset = off (default). Recommendation: leave off.
- `VICTORY_SWEEP_USED_ZERO=1` (existing, Fox port round 1) is the measured sweep-cost cut; candidate for default after
  a second run (one run only here).
- The counters need no switch (branch keep).

## 5b. More room for textures: options, MB and risk (lead's request 2026-12-04; written only, nothing built or run)
Card at the end of mk-keep-off-x-city (keep-1, off): system count (raw) 14,273 MB of a 14,702 MB budget (97.1 %);
the rule's ADJUSTED use 12,503 MB (85 %). Held: title-filled texture copies 3,906 MB (48,349; 1,767 MB in 56 texture
blocks of 64 MB = 3,584 MB, 2,140 MB on pages in 38 page heaps = 2,432 MB); host-written / render-target copies
3,430 MB (936); card copies of title buffers 1,462 MB (395; cap `VICTORY_CARD_BUFFERS_MB=1536`); section tiles 359
MB; ahead pages 320 MB; the rest (~2.6 GB: descriptor heaps, swap chain, committed pool 256 MB, card windows, driver)
not broken down by any line. The textures get what the 88 % mark leaves: ~3.9-4.6 GB.

| option | MB it could give the textures | what it would risk |
|---|---|---|
| A. Pack or drain the texture blocks (`VICTORY_HEAP_PACK=place` or `=1`, `VICTORY_POOL_DRAIN=1`, both existing) | 0 by itself: the rule counts the holes (1,683 MB in blocks, 17 of 56 blocks under 25 % full; 291 MB free pages) as free already, so textures cannot grow past 88 % of ADJUSTED use. It frees up to ~1.6 GB of RAW use (blocks at 90 % would need ~31 blocks, not 56): raw 97 % -> ~86 %. | `=1` also changes the room rule's victim order (sparsest block first: may raise made-again); drain makes new pieces pick marked blocks last (placement cost); turnover may refill sparse blocks, so the gain may not hold - measure raw, not net. |
| B. Raise the marks (`VICTORY_VRAM_KEEP_PCT`, e.g. 92,89,96) | +4 points of the budget = ~590 MB (+15 % texture room), and the made-again ratio should fall with it (section 3: capacity sets it) | Today raw is already 95-97 % of the budget; +590 MB would put raw past the budget, and past it the system moves card memory into the PC's (runs 20 and 24 ended so). Only safe together with A actually lowering raw, and with a raw guard (`VICTORY_VRAM_RAW_PCT`, exists, off). |
| C. Fewer card copies of title buffers (`VICTORY_CARD_BUFFERS_MB` below 1536) | up to 1,462 MB | Those buffers are then read by the GPU over PCIe from the PC's memory every frame: GPU time and frame time; they were put on the card for that reason. |
| D. Render-target / host-written copies | ~0: census in the same log: none idle 30 s, none with title memory unmapped | Their contents exist only on the card: letting one go loses the picture unless copied back first. |
| E. The write-combined arena (`VICTORY_WC_ARENA_MB=2199`) | 0 on the card, by the code: `victory-hle/src/modules/xmem/wc_arena.rs` makes it a committed file-mapping section in the PC's memory (not card memory). Inferred from code, not from a census. | - |
| F. `VICTORY_CARD_ROOM_FOR_TARGETS_MB` (3,072 kept for targets) | 0 in play: once targets hold half of it and stop growing for 20 s nothing is kept (targets were 3,430 MB) | Only matters while the world loads. |

| G. 4 KiB placement of small textures (lead 2026-12-04, from the buildwatch study's reading of Darner) | 0 more: ALREADY OURS. `pool.rs:1512-1522` (since the source import, round 30b) asks every pooled texture for `D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT` and falls back to 64 KiB only when the device refuses. The pages counter "under 64 KiB" counts the size the device gave after the 4 KiB request (a refusal comes back at >= 64 KiB and is not counted there): 416,193 / 488,795 / 523,580 such copies (16.3-16.6 KB each) in mk-keep-off / mk-keep-zero / lead-rec-owner, 87 % of all copies placed in blocks. Estimated live: ~39-44k small copies taking ~630-690 MB instead of ~2.4-2.7 GB: ~1.8-2.0 GB saved today. Not counted: refusals (at most 26 % by the average-size bound, likely ~0). | Small and large pieces already share blocks (4 KiB pieces beside 64 KiB-aligned arrays/cubes/non-2D copies): the configuration Darner names as a black-wall risk; no such report seen here (pictures not judged by me). |

Judgement: the only real texture room is B, and B is only safe after A lowers raw use. So the order would be: A
(`=place` first, since it changes no victim) measured by raw use and the free space inside heaps; then B by the
amount A really freed, with the raw guard on.

## 5c. Build folders (lead's rule of 2026-12-04, BUILD-FOLDERS.txt)
Branch `keep` changes only `crates/victory-gpu` against chainscan (merge base b4c94cc: host.rs, resource.rs; keep-3
adds pool.rs): `git diff --stat chainscan...keep -- crates apps`. victory-gpu has a build.rs, so my edits were in
keep-1 and keep-2. But both were built in the shared `target/all`: their leaf crates (victory-loader etc.) may be
another worktree's last build. That holds for the off and on arms alike (same exe), so the comparisons stand; the
exes are not a clean "chainscan + keep". keep-build.sh now uses `E:/crash/victory-scarlett-5080-runs/target-keep`
(from keep-3 on).

## 5. NOT done / open
- No change found that cuts made-again. The lever left is room for textures: the free space inside our own texture
  blocks / page heaps (1.3-1.8 GB, counted as free while raw use sits at 95-97 % of the budget), render-target
  copies 3.4 GB, the 2.2 GB WC arena. Not touched.
- Nearer target (`VICTORY_VRAM_KEEP_PCT=88,87,95`) not run: expected +-150 MB of room, below the spread.
- The headline "made again" counter (and my "1st / 2nd") still counts grown replacements (~20 %).
- One run per setting on keep-1: no spread measured on my build; frame-time comparisons inside the spread.
- The remaining ~25 ms of a room sweep (full scan of all title textures) is not addressed (a list of textures with
  a live copy would avoid it).
- Commit is local (not pushed); keep-build.sh, keep-build.log, keep-test.log, keepcost.py are in fault-sites/tools.
