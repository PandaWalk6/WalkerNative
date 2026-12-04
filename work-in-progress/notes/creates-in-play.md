# Creates in play: which of our sites make card resources during play (engineer F, from 2026-12-01 afternoon)

## Hand-over (kept current; read this first)

- **State (14:47):** fixes 1 and 2 (the list buffer pool) BUILT: commit **3c408b8**, build `freeze-2` (14:39, exe sha256
  66ee6d2a1ab7085c..., no new warnings), unit tests `listpool::tests` 4/4 passed (log `fault-sites\tools\f\build2.log`).
  Three runs QUEUED (run.ps1 waiters): `fz-sites2-s-prison` pid 16460 (freeze-1), `fz-pool-chk-s-prison` pid 35056
  (freeze-2, settings `f\settings-fz-pool-chk.txt`), `fz-pool-ab-s-prison` pid 33408 (freeze-2, `f\settings-fz-pool-ab.txt`);
  outputs `f\run-<label>.out`. NEXT: read each as below when done. Fixes 3-5 NOT to be built.
- **fz-pool-chk-s-prison READ (17:15) [M]:** complete, exit 0. Gates: "left out hook" 0. Told check: stale ranges 0
  over 106 lines, and the same FAILED-string counts as int-chk-s-prison (FFX lines that were already there). Card check:
  the THE BUG counts sum to 0 over 824 lines, as in int-chk-s-prison (whose 130 lines matching "THE BUG" are labels).
  Pool: ~125 taken/s and 0 made in steady 5-s lines, 0 released at the cap; holds 53 buffers (14 MB) in 13 sizes.
  NO PICTURES: CAPTURE_FRAMES without `VICTORY_CAPTURE=<dir>` captures nothing; int-chk-s-prison had none either. The
  picture gate needs a run with `VICTORY_CAPTURE` set, as in bench-int-pic-full-s-prison. fps 20.5 under checks.
- **Branch / worktree:** `freeze-sites` (from `integrate` ca37d3c) in `E:\crash\victory-scarlett-5080-runs\candidate-5080-freeze`.
  82e5f4c = create-site diagnostic (drvmeter.rs, +207/-7); 3c408b8 = list buffer pool (new `listpool.rs` 219 lines
  with 4 unit tests; host.rs +39, list.rs +2, lib.rs +1). Not pushed.
- **Switches:** `VICTORY_CREATE_SITES=1` (diagnostic; needs `VICTORY_DRIVER_SLOW_MS`); `VICTORY_LIST_BUFFER_POOL=1`
  (the fix; default off; read per phase when named in `VICTORY_AB`). The pool keeps the buffers of
  `HostList::upload` (s47) and of the read back (`HostList::read_back_buffer` <- `list::read_back`, s93) by kind and
  exact size; a buffer goes back when the list's `Deferred` is dropped at its reset (when it was released before);
  caps 32 MiB / 32 a size; log line "list buffer pool in the last 5 s (VICTORY_LIST_BUFFER_POOL): N taken from the
  pool, N made, N kept at a list's reset, N released at the cap; holds ...". In off phases nothing is taken or kept.
- **Builds:** `freeze-1` = 82e5f4c (`f\build.sh 1`); `freeze-2` = 3c408b8 (`f\build2.sh`). Target dir
  `E:\crash\victory-scarlett-5080\target\freeze`. Cache for all my runs: `pipes-caches\fz-1` (my hard-linked copy).
- **Runs:**
  - `fz-sites1-s-prison` (freeze-1) DONE, read (sections 2-4). Did not freeze. Its log has ANSI codes (started from Git
    Bash without NO_COLOR; run.ps1 now sets NO_COLOR=1 itself), result.json incomplete; scored start derived from the
    log by the harness's rule: first "N draws/frame" line with N >= 1000 (19:03:35.28 UTC) + 60 s = 19:04:35 UTC =
    108 s after the first present, so `stability.py fz-sites1-s-prison --skip 108`; `sites.py` does the same itself.
  - `fz-sites2-s-prison` (freeze-1, same set) QUEUED 14:24:16 (waiter pid 16460; placed after tx-ab2-s-city), to try
    to catch a freeze cluster. Read: `stability.py` (pacing first), "left out hook" 0, ERROR/"THE BUG", then
    `python fault-sites\tools\f\sites.py read fz-sites2-s-prison` (+ `--skip S` to start after the pipeline phase);
    if it froze (a gap near 1 s; slow ExecuteCommandLists / several threads ending together), that cluster in full:
    which call began first (begin = end - ms), and whether a create of ours (its `site sN`) is in it.
  - `fz-pool-chk-s-prison` (freeze-2) QUEUED 14:46:04: 420 s, the combined set (`f\settings-fz-sites1.txt` minus
    VICTORY_CREATE_SITES) + `VICTORY_LIST_BUFFER_POOL=1` + `VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1` +
    `VICTORY_CAPTURE_FRAMES=` (the usual prison list, as in bench-int-chk-s-prison). PASS rules: told check PASS (no
    FAIL), card check "THE BUG" 0, "left out hook" 0, pictures against a same-scene run (bench-int-chk-s-prison's
    captures): `python fault-sites\tools\pb\bands.py` under 0.3 apart and no new fault you can see; and the pool's
    5-s lines show takes (hits) with "made" near 0 after the first seconds.
  - `fz-pool-ab-s-prison` (freeze-2) REQUEUED 17:13:45 (lead's order; waiter pid 2992; same label, + `VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-fz-pool-ab-s-prison`,
    the base file's VICTORY_CAPTURE_FRAMES applies): 600 s, the combined set + meter + spans + `VICTORY_CREATE_SITES=1` +
    `VICTORY_AB=20,VICTORY_LIST_BUFFER_POOL`, no checks. Read on WARM phases only (`python fault-sites\tools\cc\warmfit.py
    fz-pool-ab-s-prison`): per arm the creates a second by site (`sites.py`'s 5-s lines fall in phases: s47 and s93
    should be ~0 in on phases), the translating threads' and submitting thread's processor-ms a frame, frame
    median/mean, over 50 ms, hitches; on minus off with se over phase pairs. One run cannot say whether the pool cures
    the freeze: say only what it shows.
- **Pictures of fz-pool-ab-s-prison (the picture gate, both arms in one run):** the pictures are in
  `captures-fz-pool-ab-s-prison`, one per captured frame. Give each captured frame its arm from the log's A/B phase
  lines ("A/B phase N bits B on [...]", one at each phase's end, 20 s apart): the phase whose time span holds the
  capture's time (or frame) has the pool ON when bit 0 of B is 1, else OFF. Captures in a phase's first second, or
  within a frame of a switch, count for neither arm. Run `python fault-sites\tools\pb\bands.py <png>` on each and
  give the on and off lists side by side, frame by frame where the same place is captured in both arms. Compare
  with bench-int-pic-full-s-prison's pictures at the frames both runs captured (`captures-int-pic-full-s-prison`).
  PASS: bands within 0.3 of each other, and no visible difference between the arms (name any you see: missing or
  stale texels, black or garbage blocks, wrong exposure; a read back gone wrong would show as wrong exposure or
  wrong auto-exposure lights).
- **Tools:** `f\sites.py read <label> [--skip S]` (per site + clusters; resolves chains against freeze-1's pdb by
  default: pass `--build freeze-2` for freeze-2 runs); `f\sites.py selftest <build>`.
  Site numbers (sN) are given in first-seen order in each run: match sites across runs by their resolved chain
  (s47 = `HostList::upload`, s93 = `read_back_buffer` in run 1), not by number.
- **Rules kept:** at most two runs without asking (fz-sites1, fz-sites2 used; the two pool runs are the lead's order).
  No fixes 3-5. Never touch the owner's builds/launchers or the game's files.

## 1. Before the run: what freeze1's meter already shows [M], and the sites named from the source [I]

**Rates in freeze1's steady play [M]** (`bench-int-freeze1-s-prison`, the meter's 5-s lines from scene_at+5 s to the
end, 131 lines, ~655 s): CreateCommittedResource **163/s, 0.59 ms each on average, ~97 ms of thread time per
second**; CreatePlacedResource 180/s (0.02 ms each); CreateHeap 1.0/s (2.0 ms each); ExecuteCommandLists 1352/s.
So committed resources are made all through play, not only at load, at about five per frame.

**The five buffers of I4.4, named by reading `integrate` (82e5f4c = ca37d3c + the diagnostic) [I]:**

| buffer (I4.4) | our site (most likely) | path | threads | sure? |
|---|---|---|---|---|
| readback 256 B (list-1, f2454 and f15650) | `Host::read_back_buffer` (host.rs:11742) from `list::read_back` (list.rs:1454) | the title's CopyTextureRegion texture -> buffer footprint: a NEW read-back buffer per copy, kept until the list resets; 256 B = one row of a small texture at the 256-B pitch | list-N (the title's lists are recorded there) | likely; texback.rs:180 is the other read_back_buffer caller in play |
| custom 32 KiB (list-5 f2454, list-0 f15650) | `Host::shared_buffer` (host.rs:12823) from `shadow::lookup` (shadow.rs:7724): the CPU side of a title BUFFER OBJECT's host copy | first use of a title buffer that has no copy (or whose copy was let go); 32 KiB < `VICTORY_CARD_BUFFERS_MIN_KB=64`, so no card side | list-N | likely; other shared_buffer callers of a title size: shadow::copy_of, by_address, demand.rs, cardfill.rs |
| default 64 KiB (list-2 f2454) | `Host::uav_buffer` (host.rs:12973) from `shadow::card_room_for` (shadow.rs:553) via `card_for` in `shadow::lookup` (shadow.rs:7737): the CARD side of a title buffer of >= 64 KiB | same event as above for a 64 KiB title buffer (which also makes a custom 64 KiB CPU side) | list-N | likely; alternatives place.rs:647 (`between`, 64 KiB multiples), shadow::exact, resource.rs:597 |
| upload 64 MiB (list-2 f15179, f15740) | `Host::upload_buffer(BLOCK)` (pool.rs:870) in `pool::staging`: a new 64 MiB staging block when the texture staging pool has no room | texture uploads from translation; blocks beyond the kept count are freed after a rest and later made again | list-N | strong (64 MiB = `pool::BLOCK`; also I4's reading) |
| custom 4 MiB (views-2 f15179) | `Host::shared_buffer` from `shadow::loose` (shadow.rs:8131): the CPU side of a 4 MiB WINDOW of title memory outside any buffer object (`WINDOW = 4 << 20`), made when no in-place window serves it; its card side `window_room_for` -> uav_buffer 4 MiB (`VICTORY_CARD_WINDOWS_MB=768`) | a view (descriptor) naming title memory not yet windowed | views-N (descriptor views) and list-N | likely |

None of these sites pools or pre-makes (read_back_buffer, shared_buffer, uav_buffer create a committed resource each
call); the staging pool keeps some blocks but grows/shrinks in play. The diagnostic run decides each row.

**freeze1's own census lines, steady play 17:40:23-17:46:30 (367 s) [M]** (`copystat: memory: ... made so far: N upload
buffers, N shared buffers, N card buffers`; cumulative counters in `Host`): shared (custom-heap) buffers made **97/s**
(35,565; 2,194 MB, ~62 KiB each on average), card buffers (default) 6.6/s, upload buffers 0.1/s; host copies of title
memory alive stay ~1,100-1,200 (of them ~790 windows). So the custom-heap creates are mostly SHORT-LIVED buffers, not
title-buffer copies kept alive (Little: ~1,200 alive cannot hold 97/s for more than ~12 s each; the per-site figure
will say which). A third candidate for the custom 32 KiB on list threads, then: **`HostList::upload` (host.rs:8607),
which with `VICTORY_CARD_STEPS=2` makes a `shared_buffer` per copy** (doc: "shortcut: one buffer per copy; pool them
once uploads are frequent"), held until the list resets; callers list.rs:1262, texture.rs:1352, texture.rs:1418.
**Around the 230 ms freeze (f15650, 17:48:01)** [M]: between the 17:47:31 and 17:48:33 census lines host copies alive
went 1,172 -> 1,576, windows alive 772 -> 1,150 (+378 windows of 4 MiB), shared-buffer MB +3,856: a burst of new
windows (a part of the prison coming into view) with ~1.5 GB of new CPU-side buffers and their card sides. The slow
creates at f15179 and f15650 sit in that burst [M]; that the burst causes the stall is [I].

## 2. Run `fz-sites1-s-prison` (freeze-1 = 82e5f4c, 14:02-14:18, exit 0, 25,660 frames) [M unless marked]

**Harness note (my mistake, now known):** I started run.ps1 from Git Bash, whose environment has no `NO_COLOR=1`
(the PowerShell tool's has). The game then logged with ANSI colour codes, the harness could not read its log, and
`result.json` says complete False, scene_at empty, fps null. The run itself went to the end. I took the scored start by
the harness's own rule from the log (first 1000+ draws line 19:03:35 + 60 s = 19:04:35 UTC = 108 s after the first
present); `f\sites.py` now strips the codes. **Start run.ps1 from PowerShell (or set NO_COLOR=1).**
Checks: "left out hook" 0, ERROR lines 0, "THE BUG" 0, panics 0.

**Pacing (stability.py):** from the scored start (`--skip 108`): median **33.3** ms, mean 35.5, p99 79.0, over 50 ms
**5.66 %**, over 100 ms 0.21 %, 50 hitches, longest 831 ms; i.e. it paces like the quiet runs that froze (33.4,
6-7 %) or a little better. Its longest frames (499-831 ms, 19:05:51-59) fall while pipelines were still being made.
After pipelines stopped (`--skip 257`, from 19:07:04): median 33.3, p99 77.2, over 50 ms 4.66 %, longest 192 ms.
**Pipelines after play began:** yes, for the first ~2.5 min of the scored part (19:04-19:06: 830 lines of shader
translated / host pipeline made, 998 first binds, 28 "draws begin to be dropped"), none after 19:07. int-freeze1
(shared cache) did the same for its first ~3 min (2,334 such lines, 17:38-17:41), none after. So the cache was as warm
as freeze1's.
**No freeze in this run:** no ExecuteCommandLists over 20 ms, no 1-s gap. Hitches cluster 19:12:19-19:13:14
(frames 15070-16358), the same part of the prison where freeze1 stalled (f15179-15740).

**Per site, steady play 19:07:04-19:18:24 (680 s), all creates: 267/s, 97.4 ms of thread time a second**

| site | heap, size | creates/s | ms each | ms/s | threads | our path (resolved from the pdb) | I4.4 buffer |
|---|---|---|---|---|---|---|---|
| s47 | custom, 32-80 KiB | **86.4** (3 a frame) | 0.63 | **54.1** | list-0..5 | `HostList::upload` (host.rs:8609, shared_buffer because CARD_STEPS=2) <- `list::copy_texture_region` (list.rs:1262): the title's buffer->texture copy, one new buffer per copy | custom 32 KiB: **CORRECTED** (not shadow::lookup) |
| s93 | readback, 256 B | **57.6** (2 a frame) | 0.50 | **28.9** | list-0..5 | `Host::read_back_buffer` <- `list::read_back` <- `copy_texture_region` (list.rs:1218): the title's two tiny targets read back every frame | readback 256 B: **CONFIRMED** |
| s87 | custom, 256-1536 B | 10.2 | 0.64 | 6.6 | list-0..5 | `shared_buffer` <- `shadow::exact` (shadow.rs:8230) <- `descriptor::host::view_home` <- `buffer_srv` <- `make_twinned_on`: own copies of buffer views off their copy's elements (ring positions move every frame) | new |
| s54 | custom, 4 or 8 MiB | 1.5 (up to 25/s in the heavy stretch) | 1.21 | 1.8 | aside, views-1..3 | `shared_buffer` <- `shadow::loose` (shadow.rs:8131) <- `lookup` <- `find` <- `descriptor::host::buffer_srv`: CPU side of a window of title memory | custom 4 MiB: **CONFIRMED** |
| s51 | default, 64 KiB | 1.0 | 0.74 | 0.7 | list-0..5 | `Host::uav_buffer` <- `HostList::batch_place` (host.rs:8829) <- `indirect::open_batch` <- `list::execute_indirect` | default 64 KiB: **CORRECTED** (not the card side of a title buffer) |
| s9 | upload, 64 MiB | 1 in 680 s | 66.5 | - | list-5 | `Host::upload_buffer` <- `pool::staging` (pool.rs:870) <- `Pool::grow`: a new texture staging block | upload 64 MiB: **CONFIRMED** |
| s14, s98, s7, s120 | CreateHeap default 64 MiB | 0.47+0.26+0.19+0.06 | 1.9-2.0 | 1.9 | list-0..5 (s120 views) | `pool::pages::Pages::make` (pages.rs:262) and `pool::Pool::grow` via `pool::texture` | - |
| s55, s8 | CreatePlacedResource | 58.0 + 43.5 | 0.02 | 2.1 | list-0..5 | `pool::texture` (pool.rs:1591) <- `resource::host_texture_as` <- `draw::State::heap_textures` | - |

Every other site is under 0.4/s. Committed creates come to ~158/s (freeze1: 163/s). The two per-frame sites, s47
and s93, are 144/s and 83 ms/s of the 97: **exactly 450 and 300 per 5 s in every quiet 5-s line = 3 and 2 per
frame**. The heavy stretch (19:12:19-19:13:14) adds window creates (s54 44-123 per 5 s), placed resources (up to
9,000 per 5 s) and 64 MiB pool heaps (20-30 per 5 s); create time went from ~480 to up to 770 ms per 5 s.

**Reuse picture (lead's item 4):**
- s93: ONE size (256..256 in all 137 5-s lines), 2 a frame. Release not visible to the meter; by code the buffer lives
  until its HostList is reset (`defer_read_back`: after every submission of the list has run), i.e. 1-3 frames [I].
- s47: sizes 32,768..81,920 in EVERY 5-s line (min and max identical all run): a small fixed set repeated each frame
  (3 a frame) [I]; lifetime by code the same as s93 (`hold_upload`, until list reset) [I].
- s87: 256..1536 B in 256-B steps (5-s lines mostly one size, 1024 or 256): ~5 sizes. Kept in `EXACT` by (start, len)
  while a list or slot holds it; idle ones dropped once 256 are kept and unused for 512 askings: seconds, not frames [I].
- s54: two sizes, 4 and 8 MiB. Windows made 1.6/s, let go 1.2/s, 723-1,117 alive (census): long-lived (minutes) [M/I].
- One counter that would measure the lifetimes: at the HostList reset drain, `frame now - frame at push` for each
  `backs` (s93) and `hold_upload` (s47) entry, into a 4-bucket histogram (1, 2, 3, >3 frames), said every 5 s; for
  s87/s54 the same at `EXACT`'s retain and at the window let-go.

## 3. Clusters of slow calls (>= 20 ms) in steady play [M]

Only four slow calls after the scored start, none a freeze:
- 19:06:01.826 (f4449): s47 create 26.2 ms on list-3, alone (nothing else in flight), during the pipeline phase.
- 19:12:21.673 (f15125): s9 staging block (upload 64 MiB) 66.5 ms on list-5, alone; frames of 125-156 ms at
  19:12:20-21 [co-timed within ~1 s; cause I].
- 19:12:52.798 (f15908): two `Signal`s BEGAN together (texture pages queue 25.0 ms, relay 33.3 ms); a
  CreateCommittedResource of ours on another thread had been in flight 12.2 ms at the first end, i.e. it began
  ~13 ms AFTER the Signals. So the first call was a Signal, and our create joined later.
The run did not freeze, so there is no 1-s cluster here.

## 4. Fix proposals, ranked by what they remove (NOT built; waiting for the lead)

| # | site | proposal | removes (steady) | size | risk |
|---|---|---|---|---|---|
| 1 | s47 `HostList::upload` | keep, don't drop: at the HostList reset drain, put each held upload buffer (size, buffer, mapping) in a small pool keyed by exact size (cap ~32 buffers / 8 MiB); `upload` takes one of the same size before making one. The sizes are a fixed set seen every frame | ~86 creates/s, ~54 ms/s of list-thread time | ~40 lines (host.rs) | low: a buffer comes back only at reset, after every submission of its list ran (today's lifetime); the CARD_STEPS fill (`defer_fill_buffer`) writes it before use as now. Watch: a size that changes every frame would only fill the pool (cap) |
| 2 | s93 `read_back_buffer` from `list::read_back` | the same pool for read-back buffers (one size, 256 B, 2 a frame), given back after the drain has copied the rows to the title | ~58/s, ~29 ms/s | ~25 lines (shares #1's mechanism) | low: same lifetime as today |
| 3 | s87 `shadow::exact` | when `EXACT`'s retain drops an idle copy, keep its buffer in a free list per 256-B size (~5 sizes, cap ~64) and make new copies from it | ~10/s, ~6.6 ms/s | ~30 lines (shadow.rs) | moderate: the retain already proves no list or slot holds it; the copy's contents must be refreshed in full on reuse (it is, as a new copy) |
| 4 | s54 `shadow::loose` windows | keep let-go windows' buffers (two sizes, 4/8 MiB, their card sides too) in a free list of ~64-128 MiB for reuse; or move the CPU side to placed buffers in pre-made custom heaps (placed create 0.02 ms vs committed 1.2 ms here) | ~1.2/s steady, and much of the 25/s in the heavy stretch | ~40 lines (free list); ~100 (placed) | moderate: memory held; the card side's contents and the window's tracking must start clean |
| 5 | pool heaps / staging blocks | keep empty blocks instead of giving them back (STAGING_PACKED_KEPT 2 -> e.g. 6) and make 2-4 page heaps ahead at start | ~1/s, ~2 ms/s; the rare 66 ms staging create | ~10 lines | memory (64 MiB a block, PC memory for staging) |
| - | s51 batch_place | leave it (1/s, 0.7 ms/s) | - | - | - |

1 + 2 remove ~144 of ~158 committed creates a second (~83 of ~97 ms/s) [I from M]. Whether that removes the freeze
is NOT shown: this run did not freeze; in freeze1's 230 ms stall our per-frame creates (exactly these two kinds) were
in flight but began 10-30 ms AFTER the two ExecuteCommandLists [M, I4.4], so they may be victims rather than the
trigger [I]. Suggest building 1+2 behind one switch (default off) and an on/off pair of quiet runs counting frames over
50 ms and 1-s stalls.
