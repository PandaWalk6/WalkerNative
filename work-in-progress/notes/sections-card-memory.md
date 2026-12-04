# Card memory by physical section (engineer R3, 2026-11-30 / 12-01)

## R5 HAND-OVER (engineer R5, 13:55 to about 15:55, 2026-12-01; R4's block below still holds where not superseded). READ THIS FIRST.

**R5 status at hand-back (about 15:55):** all five queued runs are read, plus r3-chkl and the LET OFF scan. Details
are in "## R5" at the end of this file (R5.1-R5.7). R4's "Queued" and "Still owed" lists below are superseded by this
block; R4's builds, method and tools still hold.

**Where mode 1 stands (sections-12 = 828be3b, `VICTORY_SECTION_CARD=1;VICTORY_SECTION_CARD_AT=section+297,section+710`)**
- **S prison:** check PASSES (R4.9). Planes 0 of 93 against 16 of 77 like for like (whole shot 23 / 109; R3 5.9-5.10,
  warped-planes.md). [M]
- **Pacing, two sampler-verified pairs (3, 4; sections-11, the size chooser), on - off (se):** over 35 ms -28.1 (2.2)
  points, over 50 ms -7.2 (0.7), p99 -13.9 (0.1) ms, mean -4.2 (0.4) ms, steady +32.9 (5.1), hitches -11.5 (6.5). Pair
  4's other processes 0.62 / 0.63 (R5.3). [M]
- **Processor, four pairs:** THIN -17.5 (1.4) ms a frame, submit thread -6.3 (0.7), the game -70 (7) processor-ms a
  frame = -0.91 (0.17) processors (R5.3). [M]
- **S open world: STANDING VERDICT (the lead, 15:35).** Mode 1 is clean in every run. One old-path stale byte (1 byte
  at 0x920cc848c in an 8000-byte buffer outside the section, r3-chk-s-ow) appeared in 1 of 5 open-world told runs.
  - It was NOT reproduced quiet with mode 1 off or on (1 in 1, R5.1), nor beside the defined load with mode 1 off
    (R5.4).
  - It is a known rare open item, attributed to neither mode 1 nor today's path. **No more runs on it.**
  - **The open-world picture pair is on hold** until someone builds the narrow write-watch log on the three 8000-byte
    buffers (the write-watch owners' code).
- **S city:** mode 1 clean (R5.2). **The lead: the told gate is PASSED FOR MODE 1, with a noted item for the told
  owners** (R5.7).
  - The item: FidelityFX let-offs fail a window whatever the relook finds. 3 windows in about 6,000; one is with mode
    1 absent; 205 of 205 were taken by the copy (R5.5).
  - The lead passes it to integration.
- **Series X:** `lead-bench-x-prison` (sections-12) ran clean with exactly one 710 MiB section 0xe2c, 127 members [M].
  Its check is queued.

**Waiting for the lead's next= lines (queued by R5 at about 15:50 through `r4\r4run.ps1`, sections-12):**
- `r3-pic-s-city` (pic-city.set, 600 s, bench-saves-city, series-s) and its control `r3-pic-s-city-off`
  (pic-city-off.set; it differs only in `VICTORY_SECTION_CARD=0` and the capture folder).
  - Read: warm frames only (`th\capwarm.py`); `bands.py` under 0.3 on both arms; any visible difference named with
    crops; warped shapes counted in both arms; match frames by subtitle and camera.
- `r3-chk12-x-prison` (chk12-x.set, 420 s, bench-saves, series-x). Read: the same report as the S checks (R5.1).
- Still on hold: `r3-pic-s-ow` / `r3-pic-s-ow-off` (open world).

**The owner's paragraph:** the draft is R5.6, up to date with R5.7. The lead decides on it and on switching anything.

**Mechanics R5 used (for the next reader)**
- Result watches: R5's scratchpad `watch.ps1 <label>`, run in the background. It ends at result.json, or when the
  waiter is gone.
- `i3\loadrun4.ps1` (fixed by I4, integration.md I4.6) gives a run its one defined load.
  - Books: a plain copy from `i3-warm-cache2\pipelines\` into a fresh cache folder.
  - The waiter is started before the run; its log must say "waiting for bench-<label>".
  - safe-build now has `-BesideLabel`.
- Light reads (one run, reader scripts) run directly. The LET OFF scan over all logs ran as ONE below-normal process
  on the lead's order (`letoff_scan.py` in R5's scratchpad; output `letoff_scan.out`).
- `sections.rs` prints only the first 40 member lines (`said()`). Prove a later copy's membership from census group 1
  plus "partly 0.00" (R5.2).

Details of R4's work are in "## R4" at the end of this file (R4.1-R4.12). R3's hand-over below is history. Message the lead
("main") after each run or pair is read, numbers first. Tags: [M] measured, [I] inferred, [D] read in the source.

**Builds**
- sections-11 = 547dc02: the size chooser `VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000`. All timing pairs
  use it, so they match pair 1.
- **sections-12 = 828be3b** (branch `sections`, LOCAL; push nothing until the gates pass):
  `VICTORY_SECTION_CARD_AT=section+<MiB>`. The group forms at the first card copy wholly over the RESERVED section
  of that size (R4.4). Unit test ok, diag build ok, release check rc 0.
- Every sections-12 run uses ONE setting: `VICTORY_SECTION_CARD=1;VICTORY_SECTION_CARD_AT=section+297,section+710`.
  The chosen-sections line must show exactly one section, the run's own 297 MB (S) / 710 MB (X) reserved section.
  Check it by size against the run's "in place census, section 0x.. of N MB, reserved" line; handles differ per run.

**Results so far**
- **Processor time (3 pairs, sections-11, TIME cut, on - off, mean (se))** [M]: translation threads (THIN) -17.2
  (1.9) ms a frame, submit thread -6.1 (1.0), the game -68 (10) processor-ms a frame = -1.02 (0.19) processors. The
  time charged to no process (driver work) is also about 1 processor lower with mode 1 (R4.12).
- **Pacing, the corrected rule (R4.7, then R4.12; changed after pair 3 was read, recorded with the old verdicts):**
  - (a) other processes' time from the per-process sampler (`th\machine.ps1`) must differ by < 0.5 processors
    between the arms. "Machine less game" is NOT the instrument: it contains our own driver time.
  - (b) budget changes: tested on pair 3 and shown not to carry the difference. The lead drops it (his call).
  - Pair 1: not verifiable (no sampler); shown, not pooled. Pair 2: excluded (outside event at 11:04). Pair 3:
    counts (0.47 / 0.38).
  - Pair 3 TIME cut (+ 20 .. + 187 s): over 35 ms 44.3 -> 18.3 %, over 50 ms 11.02 -> 4.46 %, p99 82.7 -> 68.8,
    hitches 17 -> 12, mean 37.90 -> 34.06.
  - The lead makes no pacing claim on fewer than two sampler-verified pairs: **pair 4 is queued**.
- **Checks on sections-12:**
  - r3-chk12-s-prison PASSES (R4.9; it ran under build load).
  - r3-chk-s-ow: mode 1 all clean, but the told gate is 108 / **2 FAIL**, 1 byte in an 8000-byte "old path" buffer
    outside the section (R4.10). The quiet pair below decides it.
- Pair 2's off arm froze 1.7 s at 16:04:46 UTC beside a card-budget change (R4.8, for I4; mode 1 off).
- Commit not owned by a process: 17.0 GB at 10:58, 19.8 GB at 13:50. Deltas are in `commit-samples.txt`
  ("R4 DELTAS"). It rose with other engineers' runs too; mode 1 adds nothing visible.

**Queued (the lead places them with next= lines; each has one background waiter, `r4\r4run.ps1`):**
1. `r3-chkq-off-s-ow`, `r3-chkq-on-s-ow`: QUIET (prefix on the quiet list), sections-12, bench-saves-mandy, 420 s,
   `r4\chkq-off.set` / `chkq-on.set` = chk12 + `VICTORY_TOLD_CHECK_EVERY=1;VICTORY_TOLD_CHECK_KB=8192`.
   - Read: `r3\checks.py <label>`. Then grep `told check (VICTORY_TOLD_CHECK=1, round 19).*stale ranges [1-9]` for
     class, "bound as" and tell age, and grep the copy address. The failing buffer in r3-chk-s-ow was an 8000-byte
     copy, `len=8000`, at 0x920cc8480; there are three of them at 0x920cc6380 / 8480 / a580. Also the mode-1 lines:
     chosen sections, members K2-K4, non-members, takes.
   - Rule (the lead): off stale -> today's old path, to the told / watch owners, mode 1 not blocked. Off clean and on
     stale -> linked to mode 1: no open-world picture run until the link is found. Both clean -> rare and
     unresolved: give what 1-in-1 against 1-in-4 sampling implies for the runs needed; the lead decides.
   - "never told / not kept" [D, ledger\check.rs]: old-path memory has no tells; only the write watch (page guards)
     keeps it current.
2. `r3-chk-s-city`: sections-12, `r4\chk12.set`, bench-saves-city, 420 s.
   - Gate: told 0 FAIL, THE BUG 0, members K2 = K3 = K4 = 0, non-members 0, dwords sent by takes; quote the
     chosen-sections line.
   - The size chooser would have formed at the 50 MiB copy 0xa76460000 there; with the section chooser, at the first
     card copy over the section. In the census, check that the 24 MiB copies 0xa9e8f0000 and 0xaa5e70000 are
     members.
3. `r3-t4-off-s-prison`, `r3-t4-on-s-prison`: sections-11, `r3\t1-off/on.set`, bench-saves, 600 s.
   - Read: `python r4\pairtime.py r3-t3-off-s-prison r3-t3-on-s-prison r3-t4-off-s-prison r3-t4-on-s-prison`
     (TIME cut is the clean one), plus the per-process figure: mean of `outside the game ... (N)` in
     `th\machine-r3-t4-*.txt`.
   - Also `r4\gaps.py <label> --min 500 --all` for freezes.
   - Pacing over the sampler-verified pairs (3 and 4) with the se; processor figures over all pairs.
- If a waiter has died (check with
  `Get-CimInstance Win32_Process | ? CommandLine -match 'run\.ps1 r3-'`), requeue the same label with
  `powershell -NoProfile -ExecutionPolicy Bypass -File fault-sites\tools\r4\r4run.ps1 <label> <s> <set file> <build>
  <saves> series-s` from the PowerShell tool, in the background. The lead's next= lines are by label.

**Still owed (not queued):**
- Picture runs, sections-12, warm, no checks: `r3-pic-s-city` / `r3-pic-s-city-off` (600 s, bench-saves-city) and
  `r3-pic-s-ow` / `r3-pic-s-ow-off` (480 s, bench-saves-mandy). Set files `r4\pic-<scene>[-off].set`; the `-off`
  control is the same build and frames with mode 0.
  - The city ones after r3-chk-s-city passes; the open-world ones only after the chkq pair clears mode 1.
  - Judge only warm frames (`th\capwarm.py <label>`: under 50 pipelines being made), matched by subtitle and camera,
    not by frame number. Look at a few frames yourself. Nothing may differ except faults disappearing.
- `r3-chk12-x-prison`: only if ALL S checks are clean. sections-12, `-ConsoleProfile series-x`, `r4\chk12-x.set`
  (chk12 + R3's X settings from r3-cv-x-prison), 420 s, normal turn (no next= line), the only X run (X is parked).
  The census needs no new run (R4.5: X section 710 MB reserved).
- **The owner's paragraph** (after gates 1-3), in this file. It covers:
  - what mode 1 fixes and where it is proven: the warped planes, S prison, rays off, 0 / 93 against 23 / 109 doorway
    frames (R3 5.9-5.10);
  - the gains with se (the processor figures above; pacing only if pair 4 confirms);
  - what is not proven: city and open-world pictures, X, rays on, the open-world told FAIL until it is attributed;
  - the switches: `VICTORY_SECTION_CARD=1;VICTORY_SECTION_CARD_AT=section+297,section+710` (sections-12). The owner
    decides; never edit the owner's launcher.

**How**
- Runs only through `r4\r4run.ps1 <label> <s> <set file> <build> <saves> <profile>` (bench-saves = prison,
  bench-saves-mandy = open world, bench-saves-city = city). It starts `r3\cpusample.py`, `th\machine.ps1` (30 s)
  and commit samples. Labels keep the prefix `r3-`; the `r3-t`, `r3-pic` and `r3-chkq` prefixes are quiet.
- Reading tools: `r4\pairtime.py`, `r4\gaps.py`, `r3\checks.py`, `r3\nonmembers.py`, `r3\sectsum.py` (its last line
  holds DWORDS SENT BY TAKES), `r3\writers.py`, `r3\census.py`, `th\capwarm.py`, `stability.py`. Grep "left out
  hook" (must be 0) in every run.
- Build: `r4\build.sh <N|none> [test] [check]`, only through `safe-build.ps1`.

## HAND-OVER (current as of 09:25, 2026-12-01; read this first)

**Where it stands.**
- Mode 1 (one card memory per physical page of the section that holds the WC GPU views) **removes the warped planes on
  S prison, rays off.** The planes were counted by K5 and K6 on the same build and frames:
  - r3-pic10 (mode 1): 0 of 93 doorway frames;
  - the control r3-pic10off (`VICTORY_SECTION_CARD=0`): 23 of 109 (21.1 %); p = 1.2e-6.
  See 5.9, 5.10 and 5.7 for the mechanism: the near peds' skinned-vertex pages are the same physical memory as the
  screen-probe ray bins.
- Told gate: chk9 105 / 0; chk10 104 / 1 (an FFX let-off outside the section, 5.8); **chk11 (81f13a5 merged) 106 / 0**
  (5.11). The timing pair r3-t1-off / r3-t1-on is queued.
- chk11 read 0 FAIL, so the timing pair is cleared. Merging stays the owner's decision, after the pair and gates 4-5. Rays are on
  hold (the owner).

**The switches for the owner's build** (code in every build, default off; release check passes at 547dc02):
`VICTORY_SECTION_CARD=1;VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000`.

**Builds and commits.** Branch `sections` (worktree `candidate-5080-sections`), not pushed.

| build | commit | content |
|---|---|---|
| sections-9 | 474c23e | takes merge the dwords title memory changed; members' CPU sides kept alike; writers named |
| sections-10 | af3a64e | the census logs shared page runs |
| sections-11 | 547dc02 | merge of 81f13a5 (told FFX) |

**What chk11 must show** (read with `fault-sites\tools\r3\`):
- `checks.py`: told gate **0 FAIL**; card check THE BUG 0; section members K2 = K3 = K4 = 0.
- `nonmembers.py`: the group chosen at 0xaa5e70000+0x1800000; 0 non-members over the section.
- `sectsum.py`: dwords sent by takes about 0.
- `writers.py`: any event names its writer.
- If the FFX let-off FAILs again WITH 81f13a5: report its range, writer (copy #, "FFX told since the drain") and
  timing to the lead.

**The remaining gates, in order, and what each must show** (the reasons are in 5.6):

1. **Pairs 2 and 3**, judged on the common window below. The on arm should keep the same sign as pair 1 (frames over
   35 ms, mean, THIN, submit thread, machine processors). There must be no gap over 500 ms after warm-up in either
   arm. Commit deltas go into `commit-samples.txt`.
2. **Gate 4: `r3-chk11-s-ow` and `r3-chk11-s-city`** (chk11's set, with the save and label changed). The log must
   show `card memory by section: the chosen sections start=...` (the group formed). Then:
   - `checks.py`: told gate 0 FAIL, card check THE BUG 0, members K2 = K3 = K4 = 0;
   - `nonmembers.py`: 0 non-members;
   - `sectsum.py`: dwords sent by takes about 0.
   If no group forms there, mode 1 is simply off in that save (safe, no fix): say so.
3. **Gate 5: X prison.** Census first (`VICTORY_SECTION_CENSUS=1`, X's section is 710 MiB, the copy sizes may differ),
   so the chooser's sizes are checked on X before the chk run. Same outputs as gate 4.

**The owner's build:** `VICTORY_SECTION_CARD=1;VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000`, on any build
at or after 547dc02. Merging is the owner's decision after these gates.

**THE COMMON WINDOW (how every pair on this save must be judged).**
- From the scored start (result.json `scene_at`) + 20 s, to **title frame 6500**.
- Past frame 6500 the save's frame-keyed inputs (`VICTORY_KEYS_FRAME=6510-6545:S,...`) land at different game moments
  in the two arms and they play different content (5.12).
- Cut it with `python E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3\commonwin.py <off label> <on label>`.
  Optional: `--last-frame 6500 --warm 20`. It reads the present trace, cpu-samples.csv and the log.
- It prints, per arm: median, mean, p95, p99, the share over 35 / 50 ms, steady %, hitches over 100 ms, longest,
  gaps over 500 ms, the game's and the machine's processors, THIN ms a frame, and the submit-preparing thread's ms a
  frame.
- It reproduces pair 1 exactly:

| pair 1 | off | on |
|---|---|---|
| mean | 38.47 ms | 34.32 ms |
| frames over 35 ms | 47.7 % | 22.0 % |
| THIN | 170.8 ms a frame | 145.1 ms a frame |
| submit-preparing thread | 31.6 ms a frame | 23.5 ms a frame |
| machine processors busy | 15.0 of 16 | 13.2 of 16 |

**Running a pair (the successor's recipe).** The lead places the labels (`r3-t` is on the quiet list).
- Labels: `r3-t1-off-2-s-prison` then `r3-t1-on-2-s-prison`, then `-3`.
- Queue each, off first:
  `powershell -File <scratchpad or tools>\r3run.ps1 <label> 600 (Get-Content -Raw fault-sites\tools\r3\t1-<arm>.set) sections-11 bench-saves series-s`.
  `r3run.ps1` lives in `fault-sites\tools\r3\`; it calls `fault-sites\tools\run.ps1` and takes a commit sample
  right after.
- Before each run starts, arm the "before" commit sample and the sampler:
  `until [ -f bench-<label>/env.txt ]; do sleep 0.5; done; powershell -NoProfile -File fault-sites\tools\r3\commit.ps1 "BEFORE <label>"; python fault-sites\tools\r3\cpusample.py <label>`.
  The sampler reads GetProcessTimes and GetSystemTimes once a second into `bench-<label>\cpu-samples.csv`.
- After both: `commonwin.py` for both arms, `stability.py` for the record, and the commit deltas in
  `fault-sites\commit-samples.txt` (`commit.ps1` appends there).

**The timing pair** (after a clean chk11). Labels `r3-t1-off-s-prison`, then `r3-t1-on-s-prison`.
- sections-11, warm folder, **600 s each**, no captures and no checks: chk11's settings minus `VICTORY_TOLD_CHECK`,
  `VICTORY_CARD_CHECK` and `VICTORY_SECTION_CENSUS` (keep `VICTORY_REFCLASS=1`). Off = `VICTORY_SECTION_CARD=0`.
  The set files are `fault-sites\tools\r3\t1-off.set` and `t1-on.set`.
- Also answer the freeze question for both arms: any gap over 500 ms after warm-up, with what the log shows then.
- One pair first; the lead decides on two more from its size against the noise (a whole-run pair's SE has been about
  1.7 ms).
- Run `cpusample.py <label>` beside each from its start.
- Commit samples (`commit.ps1`) immediately before and after each; the three deltas (chk11, off, on) go into
  `commit-samples.txt`.
- Report, off against on:
  - `stability.py` (median, mean, p99, the share of frames over 35 and 50 ms, steady %, hitches over 100 ms with the
    log at that second);
  - `cpusample.py report` (the game's processors and the machine's of 16);
  - the THIN line (translation ms a frame) and the submit-preparing thread's "that thread worked";
  - result.json frame_ms.
- Then gates 4-5 (5.6): told and card checks on S open world and S city, then X prison.

**Tags:** [M] measured (run named), [I] inferred, [D] read in the source. The history below is in time order; the
status lines further down describe earlier states.

---

**Earlier status (kept):** census done on S prison and X prison (sections 2.1, 2.2). Mechanism built and tile-tested
on the card (section 3). Verify on X prison: everything a CPU reader could see is clean, but the lag class is not zero
(section 4.1).

Branch `sections` (from `integrate` 00d795a + merge of `refresh2` 7f99da5 = **522d210**). Commits: **8e837df**
(census), **55ce800** (the mechanism), **1a25909** (texture landing instead of refusal), **2495af3** (a shared copy's
width; the tile test), **39cc6f0** (lock-free fast path), then ce08282, 9df771a, 1979f3a (sections-8), 474c23e, af3a64e,
547dc02. Runs `r3-*`.

## 1. The census (`VICTORY_SECTION_CENSUS=1`, with `VICTORY_REMAP_METER=1`, `VICTORY_BACK_CENSUS=1`)

What it prints (diagnostics builds, `crates\victory-gpu\src\sections.rs`):
- every 5 s: the title's GPU-view mapping calls (`CopyPageMappingsBatchX` -> victory-hle `xmem::map_alias_in`, and
  `map_aliases_now`'s page path): pages mapped, unmapped, pages that now show ANOTHER physical page than before (of
  them first maps), and of those how many lie under a copy in the card's memory (what tile mappings would have to
  follow);
- every 30 s (`VICTORY_SECTION_CENSUS_S`), on a thread of its own: every copy in the card's memory of a title buffer
  whose memory is views of physical pages (the wc arena and in-place memory left out), grouped by the physical pages
  they share (two copies that show one 64 KiB page are in one group; transitively); per group: the sections its pages
  are of (size, pages shown, pages shown at 2+ addresses), today's card bytes against its distinct pages, what else
  shows its pages at addresses outside its copies (other copies, texture copies, views with no copy), per frame the
  binds (refresh asks), declared shader writes, bytes sent up (CPU side -> card) and fetched (landings), the title's
  lock windows over any view of its pages by mode (read 1/3, write 2/4/5), and the mapping changes under its copies;
  a total line (all such copies, their distinct pages, all card copies and their before twins, the sections made, the
  GPU view's extent).
- `inplace`'s own section list (30 s and 150 s) with the same switch; R2's copy-back census (pipelines by copy).

(Results: section 2.)

## 2. Census results

### 2.1 Series S prison (`r3-census-s-prison`, sections-1, full S + census switches, 300 s, complete, exit 0) [M]

Run frame figure (whole run, census on, 960x540 diag): 34.7 ms. Census blocks after 90 s: 11 (~30 s each); mapping lines
323.

**The title's physical sections (5, 4,699 MiB):**

| section (handle) | MiB | made | what it is [I from the copies over it] | pages shown | shown at 2+ addresses |
|---|---|---|---|---|---|
| 0x122c | 3,977 | reserved | the streaming pool (textures; GPU-view maps of 15 pages a frame) | 63,632 | 37,912 |
| **0xe70** | **297** | reserved | **the GPU-written transient memory: skinning output, its aliases, screen probes, ray-tracing work** | 4,370 | **4,370 (all)** |
| (220 MiB) | 220 | committed | (not under copies over views in this census) | - | - |
| (185 MiB) | 185 | committed | the graphics buffer's section (the pool pull's) | - | - |
| (20 MiB) | 20 | committed | the wc arena's default section | - | - |

**Copies in the card's memory over views of physical pages: 135 copies, 509 MiB today (rounded to 64 KiB), their
distinct physical pages 393 MiB.** All copies in the card's memory: 515 MiB. Grouped by shared pages (averages of the
11 blocks after 90 s, per frame):

| group (section) | copies | today on the card | distinct pages (one card memory per page) | binds | sent up (CPU side -> card) | fetched (landings) | lock windows over any view of its pages (read / write) | mapping changes under its copies | pages a texture's copy shows at another address |
|---|---|---|---|---|---|---|---|---|---|
| **1 (0xe70): the 50 MiB skinning output 0xa76460000 and its 55 aliases** | **56** | **209 MiB** | **125 MiB** | 1,888 | **18.3 MiB** | **19.6 MiB** | **0 / 0** | **0** | 166 |
| 3 (0xe70) | 35 | 67 MiB | 36 MiB | 82 | 1.0 MiB | 0.12 MiB | 0 / 0 | 0 | 23 |
| 10 (0x122c) | 2 (the same span twice) | 1 MiB | 0.8 MiB | 35 | 0 | 0 | 0 / 0 | 0 | 0 |
| 18 (0xe70) | 5 (small) | 0.3 MiB | 0.25 MiB | 7 | 0.05 MiB | 0.01 MiB | 0 / 0 | 0 | 0 |
| 37 copies sharing no page | 37 | 230 MiB | 230 MiB | 9,357 | 2.9 MiB | 1.3 MiB | - | - | - |

- **Mapping churn [M]:** the title's GPU-view mapping calls average 18 a frame (15.2 pages mapped, 16.0 unmapped;
  bursts to 284 pages a frame): texture streaming into the 3,977 MiB pool. Every mapped page is a "first map" (the
  address showed nothing before: unmapped, then mapped). **Under copies in the card's memory: 0.001 pages a frame**
  (3 of 323 one-second windows had any, 0.07-0.11 pages a frame), and **0 under groups 1 and 3 in every block.** So
  tile mappings would follow almost nothing in gameplay: they are set once when a copy is made.
- **CPU readers and writers [M]:** the title's inner lock opened ~8,000 windows a second (the registry of 262,144 a
  block overflowed in the first blocks, from block 3 on nothing was lost); **none over any view of a page of groups 1,
  3, 10 or 18, read or write, in any block.** So the title's CPU neither reads nor writes these pages (as C2 found by
  probe for the copies' own addresses, here for every view of the pages).
- **Shader writes [M]:** every member of group 1 declares shader writes (the 24 MiB copy 0xaa5e70000 as a root UAV
  590 times a frame: the "declared" figure is the sum of declarations, not distinct bytes). Group 1's traffic is the
  class R measured: 18.3 MiB sent up and 19.6 MiB fetched a frame (R: WC GPU views 21.5 MiB taken, S prison).
- **Today's card bytes against one card memory per page:** group 1 209 -> 125 MiB, group 3 67 -> 36 MiB, all 135
  copies 509 -> 393 MiB (-116 MiB); the before twins are 0 here (the card's rehash runs need none).
- **What else shows the pages:** at addresses outside the group's copies the pages are shown by no other copy (0 in
  every group), by views with no copy (9,293 page-addresses for group 1: the CPU-view twins), and by **texture copies
  (166 page-addresses for group 1, 23 for group 3)**: placed textures over the same physical pages (R2: "6 copies refused
  for a placed texture's copy"). Which members' pages they are, and whether those pages are shader-written, is named
  by the sections-2 census (per copy "texture pages"). With one card memory those textures would not see the shader
  writes unless their pages land first: the mechanism refuses such copies (and every copy sharing pages with them) as
  members and counts any member page a refused copy shows ("MEMBERS' PAGES A REFUSED COPY SHOWS", the give-up case).

## 3. The mechanism as built (`VICTORY_SECTION_CARD=1|verify`, `VICTORY_SECTION_CARD_AT=<hex address>|size+<hex bytes>`)

Every build, default off, not switchable inside a run (a copy's binding is made once). `crates\victory-gpu\src\sections.rs`
(second half), hooks in `shadow.rs` (the copy's creation in `lookup`, `gpu_writes`, `writing`, `update`, `take`,
`copy`), `lockmeter.rs` (the inner lock's return), `watch.rs` (`title_memory_remapping_in`), `inplace.rs`
(`title_memory_view`), `host\backonmap.rs` (`land_runs`, `compare_runs`: R2's landing and compare reused).

- **Chosen sections**: the physical sections whose pages the first copy in the card's memory made over the named address
  (or of exactly the named size) shows. From then on every copy in the card's memory that starts on a 64 KiB line and
  whose every 64 KiB page is a page of a chosen section is a **member**; a copy over the chosen sections with pages
  elsewhere too is counted ("partly"), and a copy with a texture's copy over any view of its pages is not a member.
- **`1`**: the members are ONE reserved buffer of ours (`CreateReservedResource`, 2 GiB of address space), each at an
  offset of its own (the copy's `card_bias`, as the shared-VRAM-pair experiment bound two copies), and their 64 KiB
  tiles are mapped with `UpdateTileMappings` on the host's queue onto 64 MiB default heaps of ours at ONE TILE PER
  PHYSICAL PAGE (a table (section, page offset) -> tile, tiles taken as pages are first seen). Two members that show
  one physical page are one card memory, as on the console. One resource for all members: no aliasing barriers
  between members (the layer's UAV barriers cover it as one buffer). The members' CPU sides stay per copy (today's
  sends go into the shared tiles at the member's offset).
- A member's declared shader writes stay on the card (`keep_on_card`, before R2's hook in `gpu_writes`: no flight,
  snapshot, compare pass, fetch, merge, no card-unknown marks, no before twin); its pages are **ahead** (title memory
  and the CPU sides hold older bytes) until a CPU reader needs them: (a) the title's inner lock returns a window over
  ANY view of an ahead page (the GPU view, the CPU view, another alias): the page lands first, before the title has the
  pointer; (b) a refresh of a member is about to take title memory over an ahead page (the title wrote it: written both
  ways): it lands first and the take sends the merged bytes; (c) the title remaps a page under a member: its ahead
  pages land first, and the member's tile is mapped onto the new page's tile (`view_mapped`). A landing is R2's
  (`backonmap::land`: fetch the card's bytes through the member, merge into title memory and the member's CPU side,
  a byte the card changed against the CPU side wins), and the landed page is then put into every other member's CPU
  side, so every CPU side holds title memory's bytes (the reference the next merge needs).
- A member made after its pages are ahead: its CPU side is filled from title memory at creation (the merge's
  reference), and its first take lands the ahead pages first, so its first send carries the card's bytes.
- **`verify`**: members keep their own card copies and today's copy-back; beside it the same bookkeeping, and what
  would differ between one card memory per page and today's land-and-re-take is counted and named:
  (1) **lag**: a member brought up to date for its lists (`Shadow::update`, at its submission's preparing) over pages
  that another member's declared write of an earlier submission is still in the air over (its flights not landed):
  today it reads the older bytes, with one card memory the other's; by pair, and how many of those pages the member
  itself declares a write over in the same submission (transient reuse: written before read, most likely);
  (2) **same submission**: a member's write declared in the submission another member was refreshed for, over the same
  page (list order unknown); (3) the title's lock windows over ahead pages (card bytes against title memory, words);
  (4) refresh takes over ahead pages (today: our landings re-taken, what `1` drops); (5) mapping changes under members;
  (6) "partly" copies and texture copies over members' pages.

### 2.2 Series X prison (`r3-cv-x-prison`, sections-5, full S + X tuning + census + `VICTORY_SECTION_CARD=verify`, 420 s, complete, exit 0) [M]

Run figure 43.4 ms (diag, 960x540, census and verify bookkeeping on). 17 census blocks after 120 s, 493 mapping lines.

**Sections (3, 7,131 MiB):** 0x11cc **6,236 MiB** reserved (the streaming pool; 99,776 pages shown), **0xe70 710 MiB**
reserved (the GPU transient memory: 10,710 pages shown, 10,575 of them at 2+ addresses), 185 MiB committed (the
graphics buffer). (The X wc arena, 2,199 MiB, is the in-place arena's private memory, not a physical section.)

**Copies in the card's memory over views: 136 copies, 689 MiB today, distinct pages 544 MiB; 54 groups, 10 of 2+
copies.** The groups of 0xe70 (averages of 17 blocks, per frame):

| group | copies | today | distinct pages | pages also shown by a texture's copy | binds | sent up | fetched (landings) | lock windows (read / write) | mapping changes under it |
|---|---|---|---|---|---|---|---|---|---|
| **1 (the 50 MiB skinning output 0xf28e00000 and aliases)** | **55** | **209 MiB** | **120 MiB** | 65 | 1,924 | **15.9 MiB** | **8.6 MiB** | 0 / 0 | 0 |
| 3 | 7 | 63 MiB | 50 MiB | 256 | 47 | 2.0 MiB | 8.1 MiB | 0 / 0 | 0 |
| 4 | 4 | 51 MiB | 27 MiB | 0 | 24 | 2.2 MiB | 3.0 MiB | 0 / 0 | 0 |
| 5 | 4 | 24 MiB | 18 MiB | 166 | 10 | 3.7 MiB | 4.9 MiB | 0 / 0 | 0 |
| 7 | 4 | 22 MiB | 13 MiB | 0 | 9 | 2.0 MiB | 3.8 MiB | 0 / 0 | 0 |
| 9, 10, 11, 14 | 16 | 40 MiB | 39 MiB | 59 | 17 | 0.6 MiB | 5.4 MiB | 0 / 0 | 0 |
| **all groups of 0xe70** | **90** | **409 MiB** | **267 MiB** | 546 | | **26.4 MiB** | **33.7 MiB** | **0 / 0** | **0** |

- Every copy in the card's memory whose pages all lie in 0xe70: **125 copies, 453 MiB** today (the verify's members).
- Mapping churn: 77 GPU-view mapping calls a frame, 66 pages mapped and 66 unmapped (streaming, all first maps),
  0.08 pages a frame under any copy in the card's memory, **0 under the groups of 0xe70.**
- The class is R's "WC GPU views placeholder" on X (R: 32.3 MiB taken a frame, X prison): here 26.4 MiB sent up and
  33.7 MiB fetched a frame by the copies of 0xe70.

**Card memory (Series X sizes, a 16 GB card):** today the copies over 0xe70 take 453 MiB (the groups 409); one tile per
physical page takes 267 MiB for the groups, at most the section's 710 MiB if every page of it were ever shown under a
copy (10,710 pages are shown: 669 MiB). All copies in the card's memory: 689 MiB. Either way under 5 % of the card;
the 1,536 MiB cap of card buffer copies (`VICTORY_CARD_BUFFERS_MB`) is not reached.

### 2.3 What the census settles for the design [I from 2.1, M where marked]

- **One section, one group.** On S prison the transient GPU memory is ONE physical section of 297 MiB (0xe70), not
  one per buffer: every page of it is shown at 2+ addresses, and the 56-copy skinning group (209 MiB of copies today)
  and a 35-copy group (67 MiB) both lie wholly in it. So "one section" is the whole class of R's "WC GPU views
  placeholder" landings and re-takes that matter (group 1: 18.3 MiB up + 19.6 MiB fetched a frame, all of R's 21.5
  MiB taken a frame of the class), and its card memory with one tile per page is 161 MiB instead of 276 MiB.
- **Churn does not stop tile mappings [M]:** 0 mapping changes under these copies in 5 minutes of gameplay; the
  title's mapping traffic (15 pages a frame) is texture streaming into the other, 3,977 MiB section.
- **No CPU reader or writer [M]:** 0 lock windows over any view of these pages, read or write, so no landing is ever
  needed for the title's CPU in this scene.
- **Textures do show these pages [M]:** 166 + 23 page-addresses. The mechanism lands ahead pages under a texture
  before its refresh (sections-3 on), and the verify counts how often (a synchronous fetch each time in `1`).

**Builds:** `sections-1` = 8e837df (census), `sections-2` = 55ce800 (+ the mechanism; texture refusal, superseded),
`sections-3` = 1a25909 (+ texture landing instead of refusal), `sections-4` = 2495af3 (+ a shared copy's width is its
own part; the tile test), `sections-5` = 39cc6f0 (+ lock-free fast path), `sections-6` = ce08282 (+ byte-confirmed
lag), `sections-7` = 9df771a (+ members' watch state in the line), `sections-8` = 1979f3a (+ takes leave ahead pages
out; the checks name the members). `cargo check --release -p victory` clean at 55ce800, 39cc6f0 and 1979f3a.

## 4. Verify (`VICTORY_SECTION_CARD=verify`, `VICTORY_SECTION_CARD_AT=size+0x3200000`)

Gate before `1` may drop the landings and re-takes of the section: over long runs on both saves, (a) no title lock
window over an ahead page (else the title would read older bytes than today without the landing `1` does), (b) no
member page shown by a copy that is not a member, (c) no mapping change under a member that its tile could not
follow, (d) the lag class named and understood: a member read while another member's write over the same physical
page is still in the air is where today's land-and-re-take and one card memory give the member DIFFERENT bytes
(one card memory gives the console's: the other member's write).

**Tile test on this card [M]:** `sections::tests::hardware_members_share_one_tile_per_page` (RTX 5080, through
safe-build at 01:28): two members at their own offsets of the members' reserved buffer, sharing two physical pages in
the opposite order, read each other's writes; three pages take three tiles; a tile re-mapped onto another page shows
that page's bytes. `test result: ok. 1 passed`.

### 4.1 X prison (`r3-cv-x-prison`, sections-5, verify, 420 s; 493 one-second lines after 120 s, means a frame) [M]

| what would differ | per frame | since the start |
|---|---|---|
| members (copies wholly in 0xe70) | 125 copies, 453 MiB | refused 0, partly 0, made over pages already ahead 25 (load) |
| the title's lock windows over ahead pages | **0** | **0** |
| texture refreshes over ahead pages | **0** | 0 |
| mapping changes under members | **0** | 0 |
| member pages shown by a copy that is no member | **0** | 0 |
| refresh takes over ahead pages (today's re-takes of our landings; `1` drops them) | 460 takes, 938 pages | |
| **lag**: a member brought up to date while another member's write over the same physical page is in the air | **17.6 refreshes, 790 pages (49 MiB)**; of them written by the member itself in that submission 70 pages | |
| same submission: a member's write declared in the submission another member was refreshed for, same page | 26.7 writes, 667 pages | |

Named pairs (pages over the run, top): 0xf7cec0000 read while 0xf7ede0000 wrote 1,629; 0xf80de0000 read while
0xf6e2d0000 wrote 1,476 and the reverse 1,476; 0xf86020000 read while 0xf6c920000 wrote 790; 0xf7e5e0000 read while
0xf75430000 wrote 564; 0xf80de0000 read while 0xf6a640000 wrote 540 (they come in pairs: two buffers over the same
pages, each written by one pass and read by the other).

**Reading.** Everything a CPU reader could see is clean (no window, no texture refresh, no remap, no outsider). The
lag class is not zero, and it is not noise: today a member is refreshed for its lists about 18 times a frame while
another member's shader write over the same physical pages has not landed yet (49 MiB of pages a frame), and the
member writes only 9 % of those pages itself in that submission. With one card memory those lists read the other
member's bytes (what the console's GPU reads: the write came earlier in GPU order); today they read the previous
landing. So "aliases share card memory" and "land and re-take" give different bytes to these lists whenever that
write changed the page. Whether it did is what sections-6 counts (a lag page is confirmed changed when the writer's
piece there is fetched, i.e. its compare found changed bytes; never fetched within 16 frames: unchanged).

## 6. What extending it takes, and what it removes (ceilings; ceilings are cost, not removable cost)

**One section is already the whole class on these saves [M].** On both profiles the copies R calls "WC GPU views
placeholder" lie in ONE physical section (0xe70: 297 MiB on S, 710 MiB on X); the other sections are the streaming pool
(textures, 3,977 / 6,236 MiB: no copies in the card's memory of consequence) and the committed graphics and wc sections
(the pool pull and the in-place arena's). So "extending from one section to all" is, here, nothing more for this class:
`VICTORY_SECTION_CARD_AT=size+0x3200000` already makes every copy of 0xe70 a member (125 copies on X). What would be
needed for other titles or scenes: several chosen sections (the code takes several), and a member made of pages of more
than one section (today "partly": counted, 0 here).

**What `1` would remove (R's walk, `refresh-work.md` sections 2-3, path ms, S / X prison / X open world):** the class's
front share 1.27 / 2.02 / 1.84, its sends "taken" 1.45 / 2.19 / 1.88 and "the list" 0.79 / 0.84 / 1.40: **~3.5 / ~5.0 /
~5.1 ms of the submitting thread's path**, plus off the path the relay's landings of the class (S: 19.6 MiB fetched a
frame by group 1 alone; X: 33.7 MiB by the groups of 0xe70) and their merges, on a saturated machine. What stays: the
members' refreshes still run (they find nothing: no landing writes title memory any more), the tile mappings at a copy's
making (0.0x ms, once).

**What it does to the copy-back relay [I from the census]:** the relay would land nothing of 0xe70 (S: ~20 of the ~27
MB fetched a frame; X: ~34 of ~45 MB with the demand windows), leaving the readback rings, the small both-ways copies and
the copies outside 0xe70.

## 7. The driver's commit (step 4) [M]

Samples (`fault-sites\commit-samples.txt`, mine tagged R3; the watcher `tools\r3\commitwatch.ps1` samples 2 s after any
game exits, `tools\r3\r3run.ps1` right after each of my runs). "Not owned by a process" (commit minus every process's
private bytes: where driver-held commit shows) and the nonpaged pool, with no game running:

| moment | not owned by a process | nonpaged pool | commit used |
|---|---|---|---|
| clean boot 23:18 (no game) | 5.1 GB | 0.9 GB | 12.7 GB |
| after `bench-saves-city` 23:42 | 7.5 | 1.5 | 17.8 |
| after `int-t4-on-s-ow` 23:59 | 8.0 | 1.5 | 20.0 |
| after `pl-wat-aw-1` 01:41 (just before my X run) | 8.4 | 1.3 | 34.2 |
| **after my `r3-cv-x-prison` 02:03** | **9.1** | **1.4** | 34.5 |

The drift from 5.1 to ~8-9 GB "not owned" came with the night's first runs (all engineers'), before any run of mine,
and moves by +-0.7 GB from run to run; my census and verify runs make no heap of ours (`card tiles 0` in every line:
verify keeps today's copies), so they cannot hold driver commit of this design. **The heaps of `1` (3-5 heaps of 64
MiB on S/X) were never made in a game run: the leak check of the other fork's failure mode is not done** (it needs a
run of `1` and samples after it and after the next runs).

## 8. What is not verified

- `VICTORY_SECTION_CARD=1` never ran in the game: no frame, stage, class, copy-back or picture figure exists for it;
  no commit/driver check of its heaps. Only the tile test on this card shows the sharing works.
- The lag class's byte confirmation on X (sections-5 had none); on S it is the queued `r3-v-s-prison` (sections-7).
- Open world (either profile): no census or verify run.
- The census's lock-window registry overflowed in the first S blocks (lost 94,702 of ~357,000 windows in the first
  block, 0 from block 3 on); the "0 windows over these pages" holds for the blocks with nothing lost.
- What the title's shaders actually READ of a lag page: the verify knows a member was brought up to date over the
  page for its lists, not which bytes its shaders read.

### 4.2 S prison, byte-confirmed (`r3-v-s-prison`, sections-7, verify + census, 600 s, complete; 624 lines after 150 s) [M]

Members: 125 copies (259 MiB), all of section 0xe70, 124 alive, **all guarded, 0 not write-watched**; refused 0,
partly 0, made over ahead pages 47 (load).

| per frame (means of 624 one-second lines after 150 s) | pages | of them: the writer's write CHANGED bytes there | changed nothing |
|---|---|---|---|
| **lag**: a member brought up to date for its lists while another member's write over the same physical page is in the air | 287 (87 written by the member itself in that submission) | **28.4** | 257.5 |
| same submission (one member's write, another's refresh, same page, same submission) | 345 | **7.3** | 338.0 |
| title lock windows over ahead pages | **0** | | |
| texture refreshes over ahead pages | **0** | | |
| mapping changes under members | **0** | | |
| refresh takes over ahead pages (today's re-takes of our landings) | 458 | | |

How "changed bytes" is known: each lag (and same-submission) page is noted against the WRITER's page; the relay
plans a fetch only for pieces whose compare pass on the card found changed bytes (`VICTORY_CARD_COMPARE_KB=8`: 8 KiB
pieces); when the writer's fetch covers the noted page the page counts "CHANGED", when no fetch comes within 16 frames
"changed nothing". (A page counts changed if any 8 KiB piece of it changed: an upper bound on the bytes.)

Lag pairs over the run (pages, share), with each writer's fetched bytes a frame from the census on the same run:

| reader | writer | lag pages (share) | writer fetched (MiB a frame) |
|---|---|---|---|
| 0xa96850000 | 0xa9a5c0000 | 290,406 (16.7 %) | 0.00 |
| 0xa9e8f0000 | 0xaa42b0000 | 279,945 (16.1 %) | 0.24 |
| 0xaa08f0000 | 0xa98050000 | 166,675 (9.6 %) | 0.00 |
| 0xa9d510000 / 0xa9e0f0000 | each other | 162,507 / 128,443 | 0.00 |
| 0xa9a5c0000 | 0xa96850000 | 154,245 (8.9 %) | 0.00 |
| **0xa9db40000** | **0xa76460000 (the 50 MiB skinning output)** | 81,759 (4.7 %) | **7.31** |
| 0xa9e8f0000 | 0xaa5170000 | 70,122 (4.0 %) | 2.39 |
| **0xaa04f0000** | **0xa76460000** | 60,566 (3.5 %) | **7.31** |
| 0xa76460000 | 0xa9db40000 | 53,580 (3.1 %) | 0.00 |

**Plain statement [M for the counts, I for the attribution]:** for ~28 pages a frame (plus up to ~7 in the
same-submission class) today's path hands a member the bytes of the PREVIOUS landing while a newer shader write of
another member over the same physical page, one that changed those bytes, is already submitted: today is one landing
behind for those pages. The changed-byte writers are the skinning output (0xa76460000, 7.3 MiB a frame fetched) and
0xaa5170000 / 0xaa42b0000; the most frequent lag pairs (ping-pong buffers 0xa96850000 / 0xa9a5c0000, 0xa9d510000 /
0xa9e0f0000) are writers whose declared writes change nothing (0.00 MiB fetched): there the two paths agree. With one
card memory per physical page the reader gets the writer's newest bytes in submission order (the console's), so the
verify against today can never read zero for this class: the reference itself is late. That blocks the brief's gate
as written; the lead accepted (03:3x) judging `1` against console order instead, for one picture-and-checks run.

## 5. Mode `1`: one picture-and-checks run against console order (the lead's yes, 03:3x)

**What the gate can be in `1` [D].** With one card memory per physical page a member's shaders read whatever was last
written to the page in GPU order: the console's semantics, by construction. A member can only be handed OLDER bytes
than the newest submitted write through our own sends of its CPU side over a page the card wrote. In `1` a member's
CPU side changes in two ways only: a take from title memory (`Shadow::take` / `copy`, both call `before_take`, which
lands the ahead pages there first, so the take reads the card's bytes merged with the title's), or a landing merge
(which brings the card's bytes in). Every member write is marked ahead when it is declared (`keep_on_card`, at the
list's translation, before the preparation of any later submission's takes). So the exact gate "0 pages a member reads
older than the newest submitted write" reduces to counters the run prints: takes over ahead pages (each landed first),
pages landed, lock windows and texture refreshes over ahead pages, mapping changes under members, GAVE UP never. A
direct per-send byte check (the card's bytes against the CPU side about to be sent, read back on the card) is not
built: it needs a readback slot machinery like the card check's, and a new build would make the folder cold for the
pictures tonight.

**What the told check and the card check still compare for the members in `1` [D].** The told check compares title
memory with a copy's CPU side over the ranges a submission bound: for members both stay at the last landing (no
landing, no take), so it still checks that every title CPU write reached the CPU side (stale ranges stay meaningful),
and says nothing about the card's bytes. The card check reads the member's card side back (at its offset in the
members' buffer) after the sends and before the lists: pages the card wrote are K1 (card != CPU side == title: the
expected state of an ahead page, as under NO_BACK); **K3 (card == CPU side != title) would be a title write not sent,
K2 a page written both ways not landed: both must stay 0 for the members**; THE BUG is about exempt D/E and is
unaffected.

**Lag and `VICTORY_THIN=0` (the planes hypothesis, from the code, no run) [I].** The lag comes from the relay landing a
writer's pages only after the card has run its submission, while the submitting thread prepares the next submissions
(and their readers' refreshes) at once: with THIN the line of submissions is full (a submission waits 31-37 ms in it,
serial-stages §2.3), so a reader's submission is nearly always prepared before the writer's has run. With
`VICTORY_THIN=0` the title translates inline, the line is shorter and the submitting thread idles between submissions
more often, so more writers' flights have landed by the readers' preparing: fewer lag pages are EXPECTED, not
measured. (`VICTORY_JOIN_PARTS=8` in the base set joins title submissions into one host submission, which turns some
lag pairs into same-submission pairs.)

### 5.1 `r3-on1-s-prison` (sections-7, `VICTORY_SECTION_CARD=1`, S prison, told + card check, census, refclass, int-pic-full's capture frames, 420 s, complete, exit 0) [M]

| | |
|---|---|
| members | 126 (125 alive, 261 MiB of copies), one section (0xe48 in this run: the handle differs from run to run, the section is the same 297 MiB one), all guarded |
| the members' buffer | one reserved buffer (2 GiB of address space), **3 heaps of 64 MiB, 2,770 tiles (173 MiB)**; no device removal; GAVE UP never |
| CPU readers of ahead pages | title lock windows 0, texture refreshes 0, mapping changes under members 0 |
| lag / same-submission (verify classes) | 0 by construction (one card memory) |
| takes over ahead pages | 7.1 a frame (30 pages), each landed first: **20.8 ms a frame of landing fetches** (a loop: see below) |
| card check | THE BUG 0; elsewhere (bound) K1 10.9 M words in 5,216 pieces (the members' ahead pages: card != CPU side == title, expected), **K2 0**, K3 379 k words in 4,775 pieces (the baseline's checked run int-chk-s-prison: K3 210 k in 6,969 pieces, the same class; not attributable per copy) |
| told check | gate PASS 108, FAIL 2 (the run's last 20 s: 1 and 2 stale ranges "in a bound range wider than 128 KiB", not attributed; int-chk-s-prison 106 / 0) |
| run frame figure | 52.3 ms (checks, census and refclass on: not a timing figure) |

**The landing loop (a cost bug, fixed in sections-8, not yet run).** A take over an ahead page landed it first (fetch, wait, merge into title memory); the
merge writes title memory, every other member showing the page then sees it written, takes it, and lands it again
whenever the card wrote it since. sections-8 (`take_gaps`): a member's take leaves its ahead pages out (no landing,
no send over them); the card's bytes there are newer than title memory, which only our landings wrote, and the title
writes only inside its lock windows, which still land first.

**Pictures [M, viewed].** Warm from frame 2825 on (at 1750 the run was still making 1,626 pipelines: void). They are
not same-moment comparable with int-pic-full-s-prison: with the checks the run went ~52 ms a frame and the replay
(time-driven) ran ~1,700 frames ahead (doorway guard ~3950-4350, guard close-up 4400 = int-pic-full 6850, corridor
walk 4450-5100, C block from 5150). Viewed: contact sheets of 2825-6900, full size 4050 (the player turning,
ponytail, the guard in the doorway with his head), 4700 (the guard's hand on her shoulder at 3x: palm and fingers
whole, "INMATE" lettering), 2825 (the inmate by the bunks: the orange patches on him and the wall are the window's
sunlight, as on the walls of int-pic-full's 4950). No exploded mesh, no stray quad, no warped plane in its doorway
span (9 frames, by eye; K4 counts with the door metric).

**Black wall and door-frame marks, black shapes on the player (the lead's question at 05:15, I2.9) [M, viewed].**
r3-on1's corridor walk 4550-5050 (11 captures, matched by subtitle: 4600 = full2 6800 "Yo, why's everything running
so late?", 4650 = 6850, 4850 = 6925-6975, 4900 = 7000-7075 "Gates", 4950 = 7100, 4800 "Okay..." with the right door
and the notice board in view): **wall/door-frame marks 0 of 11, shapes on the player 0 of 9** (frames where she shows).
Viewed at 960x540, 4600 beside full2 6800 and 4950 beside full2 7100: full2's jagged black wainscot line, door-frame
crust and slab above the right door are absent here. Switches: full S (in place + pull, the same set as
int-pic-full2 by env diff) + mode 1 + told/card checks, build sections-7. In full2 the marks held for 450 frames at
fixed places, so they would have been caught in 4600-5000 (9 captures); but it is one run, checks on (slow), and the
marks come and go between runs: a clue, not proof. No mode-off corridor captures of mine exist. r3-pic8 was requeued
(05:14) with 6800-7800 every 25 added, for a mode-1 corridor without checks at full2's pace.

**Commit [M]:** no game, before 10.6 GB not owned by a process / nonpaged 1.4 GB (03:59, after int-t6b-on), after
10.7 / 1.4 GB (04:10, after r3-on1): the heaps and the reserved buffer left nothing held in one run.

**The two told-check fails of r3-on1, attributed from its log [M].** Both FAIL windows (the run's last two lines,
09:08:52 and 09:09:02 UTC) name the same range in their samples: **0xa9bbb0000+0x48 in copy #2519 = 0xa9ba20000+0x564000,
"old path, bound as table buffer views; stale 8 drains after the check, the title's bytes as they were"**. That copy
is a member (group 1 of the census: 87 pages, all shared, shader-written, 1.9 MiB a frame fetched in today's path).
So the check compared a member's CPU side with title memory and they differed by 72 bytes for 8 drains. The check
reads the right side in `1` (title memory against the copy's own CPU side; in `1` neither should change for a member
unless the title writes, which it never did here). What can make them differ in sections-7 [D, I]: the landing at a
take (the cost bug) merged the card's bytes into title memory and into the LANDING member's CPU side with that
member's CPU side as the reference, then copied that CPU side into every other member's (`cpu_side_from`); where the
reference bytes differed from title memory and the card had not changed them, title memory kept its bytes and the CPU
sides got the reference's: a member's CPU side != title memory, as found. Whether this is it is what r3-chk8 answers:
sections-8 lands nothing at takes (and the told check's sample now says for each stale range whether it lies in a
member, which member, and whether its page is ahead). Unexplained, it is a stop, as the lead said.

**K3 of the card check, normalised [M].** Per frame (bound pieces checked 268 vs 272 a frame in both): the baseline's
checked run int-chk-s-prison has 'elsewhere (bound)' K3 19.0 words in 0.63 pieces a frame (30 words a piece);
r3-on1 has 36.8 words in 0.46 pieces a frame (79 words a piece). So not length: mode 1 (sections-7) changes what K3 is
made of: fewer pieces, more words each. [I] In today's path one K3 source is exactly the lag (title memory written by
one alias's landing, another alias's copy not yet taken: card == CPU side != title), which `1` removes; the landing
loop of sections-7 adds the reverse residue (the same mechanism as the told fail above). sections-8 counts the members'
pieces under their own place, "section members (R3, bound)", so r3-chk8 separates them from every other copy.

**What sections-8 changes about who holds the newest bytes (the lead's item 5) [D].** In sections-7 a member's take
over an ahead page first made title memory newest (landing: card -> title memory and the CPU sides), then the take sent
it back up. In sections-8 the card stays the only holder of the newest bytes of an ahead page until a CPU READER needs
them: title memory and every member's CPU side keep the last bytes they had (they agree with each other: nothing
writes either), and a take simply leaves the page out. Title memory becomes newest again only through a landing at a
title lock window (any view) or a texture refresh over the page (both still land first: 0 of either in every run so
far). The one case this would get wrong is a title CPU write into an ahead page outside a lock window: C2's probe saw
none (every title write inside a write window), and the census saw no window over these pages at all. The told check
is the guard: a member page where the title wrote and the CPU side did not follow would show as stale.

### 5.2 `r3-chk8-s-prison` (sections-8, mode 1, told + card check, census, refclass, 420 s, complete, 0 errors): the told gate FAILS [M]

- **Told check gate: PASS 15, FAIL 90** (int-chk-s-prison 106 / 0). PASS until 10:43:06 (about 2 minutes in), then
  FAIL in every window, 1-17 stale ranges, rising to 45-188 between 10:46:21 and 10:47:37.
- **All 588 stale samples are in ONE member, #147 = 0xab1040000+0x180000** (24 pages, all shown by a second member;
  shaders are declared writing all 1.5 MiB once a frame, 1 bind a frame). Every sampled page is AHEAD. Our own landings
  since the start: 0. Class "old path", never told. Title memory differs from the copy's CPU side, and still differs 8
  drains later with the title's bytes unchanged.
- Card check: THE BUG 0. Section members: K1 745.5 words / 0.46 pieces a frame (expected: ahead pages), K2 2.2, K3 0,
  K4 0. Takes over ahead pages left out: 1.05 a frame (5.2 pages). Pages landed 0 (0 ms): the landing loop is gone.
  Lock windows, texture refreshes and mapping changes over ahead pages: 0.
- **What this proves [M/I]:** the last paragraph of section 5 is WRONG. Something writes title memory of an ahead page
  with no lock window, and sections-8 then left those takes out, so the writes never reached the card. That is a
  correctness bug: sections-8 is stopped, and r3-pic8 was cancelled before it ran.
- Commit after the run: no clean after-exit sample (the next game had started 2 s later). Nonpaged pool 1.4 GB, as before.

**sections-9 (commit below).**
- A take over ahead pages sends exactly the dwords where title memory differs from the member's CPU side
  (`Shadow::take_merged`; nothing fetched). The card keeps the shaders' bytes everywhere else.
- The CPU sides of the members that show one physical page are kept alike: every member take copies its bytes into
  the others (`sections::taken`), so a stale CPU side cannot later send an old title value over newer shader bytes.
- A member made over ahead pages takes its CPU side for those pages from another member.
- Told runs of members go the same way.
- Naming the writer (the lead's question): each take that finds title memory changed on an ahead page is put down to
  the later of (a) our last write over that physical page through any view (`pagekinds::ours`: buffer copies at
  submission, mapping changes, landings, our copies / dstorage, kernel reads) and (b) the title's last store a guard
  caught there (address, instruction title+offset, thread). If neither is from the last 64 frames it is "NO WRITER
  SEEN" (a store through a view nobody guards or watches). The first 40 events, then every 500th, are logged with the
  page's views named (the title's CPU view / a GPU view / our view, member numbers). The told check's samples carry the
  same.
- The 5-s line counts DWORDS SENT BY TAKES and the bytes by writer.

**What sections-9 can get wrong [I].** A dword that the shaders wrote on the card AND that title memory got since the
page's last take.
- sections-9 sends title memory's value at the next take, which comes before the next submission that binds the
  member: the title's value wins.
- On the console the later write wins. That is the title's if it wrote after the shader write finished (as it must
  to touch that memory safely). It is the shaders' if they wrote after the title.
- sections-9 gets the second case wrong only when the take comes after such a later shader write. That happens when
  the title's write is found late, through a view that is neither guarded nor watched.
- After the take, card, CPU side and title memory agree, so neither check sees it. Before the take the card check
  counts such dwords as K2 (all three differ): 2.2 words a frame in chk8's sampled member pieces.

### 5.3 The skinning output's "readers" (the lead's question at 06:15; r3-on1's 50 frame listings, same addresses as r3-v) [M from listings, I where marked]

| copy | bound as (counts over 50 listings) |
|---|---|
| skinning output 0xa76460000+0x3200000 | **UAV, whole buffer**: CS_PosOnlyLodSkinning 1254, CS_PedStandardSkinning_0/8/1 570/353/179, CS_PosOnlyLodSkinningSecmo 337. **SRV, whole buffer** (a raw buffer read by mesh shaders, NOT an input-assembler vertex buffer; per-mesh offsets come from constants): MS_VS_LinearDepthPreSkin_* 1492, MS_VS_CascadeShadows_PedTransformPreSkinD 408, MS_VS_PedTransformPreSkinD_PositionOnly 316, **MS_VS_PedTransformPreSkinD_Packed + PS_DeferredPedTexturedNC_Packed 142** (the textured ped G-buffer draw) |
| "reader" 1 0xa9db40000+0x5a42d2 | UAV of CS_GenerateShaderBinOffsets 15, SRV of CS_DummyResolve 15: not a vertex reader |
| "reader" 2 0xaa04f0000+0x400000 | UAV of CS_Primary_GenerateShaderBins 15, SRV of CS_DummyResolve 15 |
| "reader" 3 0xa9cd10000+0x800000 | UAV of CS_IrradianceCache_GenerateShaderBins 16, SRV of CS_DummyResolve 14 |
| "reader" 4 0xa95bb0000+0xf0000 | bound in none of the 50 listings |

- The three bound "readers" are ray-tracing shader-bin buffers on the **same physical pages** as the skinning output:
  the title reuses that memory within a frame (transient aliasing). The pages hold skinned positions for the ped draws,
  then shader-bin records for the RT passes.
- So the reuse is **other passes' data, not a ring of meshes** [I]. If a ped mesh shader reads a page one landing (or
  one re-take) late, it can get shader-bin records as positions: garbage vertices, not last frame's pose. Its UVs and
  textures (jumpsuit, hair: PS_DeferredPedTexturedNC) are right, which gives large planes textured orange or with hair.
  This fits the owner's clue [I].
- Whether a mesh's offset inside the skinning buffer moves from frame to frame cannot be read from the listings (the
  buffer is bound whole at offset 0).
- With one card memory per physical page (mode 1) the two uses share the card's tiles in queue order, as on the
  console.

**Which members of the section land bytes (r3-v census, the last group-1 line, MiB a frame; r3-on1 listings for the binders) [M].**

| copy | declared | landed (fetched) | taken up from title memory | written by |
|---|---|---|---|---|
| 0xa76460000+0x3200000 | 238.28 | 7.31 | 7.04 | ped skinning (above) |
| 0xaa5170000+0xc00000 | 25.50 | 2.39 | 0.47 | CSComputeSkinningDefaultVelocity / SlodPed / StaticPedProp / SecMotionVelocity (a second ped skinning output) |
| 0xa9ab70000+0x300000 | 6.00 | 0.43 | 0.00 | CS_ScreenProbes_GenerateRayBins / GenerateShaderBins |
| 0xaa42b0000+0x6c0000 | 6.75 | 0.24 | 0.00 | CSGenerateHairVB (generated hair vertices) |
| 0xa9e8f0000+0x1800000 | 24.00 | 0.00 | 2.94 | CS_IrradianceCache_GatherVBuffer |
| 0xa9db40000 / 0xaa04f0000 / 0xa9cd10000 | 5.64 / 4.00 / 8.00 | **0.00 / 0.00 / 0.00** | 0.25 / 0.46 / 0.12 | the shader-bin passes |

- The three shader-bin buffers never change a byte on their card copies: nothing of theirs lands in title memory.
- If a ped draw reads another member's bytes, the candidates are the second skinning output, the ray bins and the hair
  vertices [I].
- The reverse lag pairs (the skinning output brought up to date while a member's write was in the air), in r3-v
  page-events: 0xa9db40000 53,580 (3.1 a frame), 0xaa04f0000 19,723, 0xa9cd10000 6,952, 0xa9ab70000 3,264.
- Not counted anywhere yet: a copy brought up to date WITH bytes another member had landed. It needs a per-page record
  of each landing (the copy and its flight's submission) and a count at takes; that is verify-mode instrumentation.
- The listings' op order is recording order. Skinning, ped draws and bins are in different lists, so their GPU order
  is the submission order, which the listings do not give.

### 5.4 `r3-chk9-s-prison` (sections-9 = 474c23e, mode 1, told + card check, census, refclass, 420 s, complete, 0 errors): the gate PASSES [M]

- **Told check gate: PASS 105, FAIL 0.**
- **Card check: THE BUG 0. Section members: K1 568.8 words / 0.455 pieces a frame** (their ahead pages, expected);
  **K2 0, K3 0, K4 0.**
- Takes over ahead pages: 12.7 a frame (50.6 pages). **Dwords sent by takes: mean 2,623 KiB a frame** (median 2,180,
  max 5,247) in 1,670 runs. Nothing fetched or landed by us. A member made over ahead pages took its CPU side from
  another member for 553 pages (none alone).
- Release check passes at 474c23e.
- Stability (stability.py; checks on, so not a timing figure): median 41.1 ms, p99 367 ms, 21.4 % of frames over
  50 ms, 249 hitches over 100 ms.
- Commit after exit: 30.0 GB used, 14.0 GB not owned by a process, nonpaged pool 1.7 GB (04:10: 10.7 / 1.4).
  Many other engineers' runs came in between, so I cannot pin it on mine.

**The writer of the changed title bytes, named.** All 1,035 logged events are put down to "shader writes landing
(ours)", landed through views that are not members. No title store was caught.
- Two copies of the same physical section were put in the card's memory 51 ms BEFORE the group was chosen (at the
  first 50 MiB copy), so they are **not members**. They keep today's own card copy and copy-back, and their landings
  are what the members' takes send up.
- **0xa79660000+0x1900000**: 25 MiB, 84 of 400 pages shared. It is a second skinning output, a UAV of the same
  CS_PosOnlyLodSkinning / CS_PedStandardSkinning_* dispatches. It is **read by the ped draws**
  (MS_VS_PedTransformPreSkinD(_Packed) + PS_DeferredPedTexturedNC, and the position-only and depth draws). It lands
  2.95 MiB a frame.
- **0xaa5e70000+0x1800000**: 24 MiB, all 384 pages shared. An ML scratch buffer (CS_ZeroOperation / MatMul /
  Scatter / Silu / Gather ..., about 1,000 binds a frame). It lands 0.32 MiB a frame.
- So mode 1 as chosen so far (r3-on1, chk9, pic9) leaves one input of the ped G-buffer draws on today's path, one
  landing behind for its shared pages.
- Config fix, no build: `VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000` chooses the group at the first
  24 MiB copy (0xaa5e70000, the section's first carded copy in chk9), which makes both of them members. It needs its
  own told and card check (r3-chk10) before a picture run; the lead decides.

### 5.5 Rays on (the owner's mess-hall clip; the lead's question at 08:15) [M from traffic lines, I where marked]

- **Does the section's write volume go up with `VICTORY_BVH_BUILDER=1`?** Not in the data I have. I compared the
  traffic lines (the copies that move the most each 5 s) of `int-pic-full2-s-prison` (rays off) against
  `lead-demo-rt3-prison` (builder on, `PROBE_RAYS=0`). The section's copies land about the same in both, MiB a frame
  off / on:

| copy | off | on |
|---|---|---|
| skinning output 0xa76460000 | 5.42 | 5.69 |
| 25 MiB ped buffer 0xa79660000 | 2.82 | 2.79 |
| velocity skinning 0xaa5170000 | 2.45 | 2.82 |
| ML scratch 0xaa5e70000 | 0.41 | 0.44 |

- The bin and ray-bin buffers are in neither run's top lists.
- The one big new mover with rays on is 0x1023b880000+0x1412200, at 4.58 MiB a frame against 1.57 for the same size
  at 0x101ee7d0000 with rays off. It lies outside the GPU-view region of this section (the graphics window's size,
  wc arena), so it is not one of these pages [I].
- So "more landings from the ray passes" is not what the traffic shows. What remains [I]:
  - with rays on the run goes 22 fps, so a page one landing behind is behind for longer;
  - the title's BVH builder adds GPU readers of the skinned vertices;
  - the transient pool's layout with the builder on is unknown (no census of a rays-on run yet).
- r3-pic10rt has the census on to answer this.
- **Does the wider chooser cover the rays-on run?** In `lead-demo-rt3-prison` the card's first copies are, in order:
  the graphics buffer, a 512-byte copy, then **0xaa5e70000 (24 MiB)**, ..., 0xa79660000, 0xa76460000 (the same
  order as in the rays-off runs). So the group is chosen at 0xaa5e70000 there too, and every later copy that lies
  wholly in the section is a member. Buffers that rays add are members if they lie wholly in the section; the census
  of r3-pic10rt lists any that are not (`nonmembers.py`).

### 5.6 From a clean pic10 to a build the owner can play: the gates, in order (the lead's request at 08:15)

Each step needs the step before it to be clean. Game time is about 8-10 min a run, plus queue and reading time.

1. **r3-chk10-s-prison** (now): told 0 FAIL, card check clean, the group chosen at 0xaa5e70000, both pre-group copies
   members, the non-member list empty for the section, and what remains of the dwords sent by takes.
2. **r3-pic10-s-prison** (rays off): K5 counts planes in the doorway span against the baseline, and I check the
   corridor marks and skinned characters frame for frame against int-pic-full / int-pic-full2.
3. **r3-pic10rt-s-prison** (rays on, the owner's settings): the mess hall and doorway, every 10th frame from 5000 to
   6900. Planes counted against `lead-demo-rt3-prison` / the owner's clip; census on, so I can confirm membership with
   rays on.
4. **Correctness on the other saves:** `r3-chk10-s-ow` and `r3-chk10-s-city` (told and card checks), plus each
   run's log showing the group formed. The chooser is by copy size; if the 24 / 50 MiB copies do not occur there,
   mode 1 is simply off there (safe, but no fix), and I say so. About 25 min each with reading.
5. **Series X:** `r3-chk10-x-prison`. The section is 710 MiB on X and the copy sizes may differ, so the chooser may
   need X's sizes (census first, then checks). About 25-40 min.
6. **Timing with stability:** one whole-run pair on S prison, off then on (sections-10, no checks, the same warm
   build). Reported: mean and median, p99, the share of frames over 35 / 50 ms, and hitches over 100 ms with the log
   at that second (`stability.py`). Two more pairs only if the first is near the noise. About 20 min a pair.
7. **Commit sample:** after each of these runs, plus one clean sample with no game running.
8. **What the owner's build needs:** `VICTORY_SECTION_CARD=1` and
   `VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000` in its settings. The code is in every build (release
   check passes at af3a64e) and defaults off. Merging into integrate or main stays the owner's decision, after 1-7.

The shortest honest path is 1-3 and 6 on S prison (about 1 h of slot time), then 4 for the owner's other places.
Until 4 and 5 are done, I would call it "fixes the prison planes on Series S", not "fixes the planes".

### 5.7 The near peds' vertex pages and their partner (r3-chk10's census with sections-10; r3-on1's listings) [M, I where marked]

- **25 MiB ped buffer 0xa79660000+0x1900000:** 84 of its 400 pages are shared, the same in all 7 census lines:
  - pages 19-35 and 37-97 with 0xa9ba20000+0x564000;
  - page 36 with 0xa7f760000 and 0xa9ba20000;
  - pages 360-364 with 0xa95050000.
- K5 (pl-dump-3): the six nearest peds read this buffer, 174 draws a frame, and 78 % of those draws start on pages
  19-97. Every sub-mesh moves to a new offset every frame.
- **0xa9ba20000+0x564000** is written by CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar and read
  by CS_DummyResolve / CS_ScreenProbe_RayMiss / CS_ScreenProbes_Inject. On today's path it lands 0.96 MiB a frame into
  title memory with rays off (int-pic-full2), 0.77 with rays on (lead-demo-rt3). The ped buffer's copy takes
  0.87 / 0.71 MiB a frame of title memory up to its card copy.
- [I] So the screen-probe ray binning and the near peds' skinned vertices are one physical memory, used at different
  points of the frame. Today's path can carry ray-binning bytes into the ped vertex copy one landing late, and the draw
  then has garbage vertices with the right textures: the planes. With rays on the binning does real work, which fits
  more planes.
- In r3-chk10 every one of these copies is a member: one card memory per page, so the GPU's order is the console's.
- 50 MiB skinning output: 466 of 800 pages shared, all within pages 208-799, with the shader bins, ray bins and
  probe buffers (0xa9cd10000, 0xa9db40000, 0xaa04f0000, 0xa9ab70000, 0xa99590000, 0xa9b230000, 0xa9b4f0000,
  0xa9b850000, 0xa9ba20000, ...).

### 5.8 `r3-chk10-s-prison` (sections-10 = af3a64e, mode 1 with `VICTORY_SECTION_CARD_AT=size+0x1800000,size+0x3200000`, told + card check, census, refclass, 420 s, complete) [M]

- **Group** chosen at 0xaa5e70000+0x1800000 (section 0xe7c). 158 members made, 127 alive.
- **Members** include the 25 MiB ped buffer 0xa79660000, the skinning outputs 0xa76460000 and 0xaa5170000, the hair
  vertex buffer 0xaa42b0000 and the screen-probe ray bins 0xa9ba20000.
- **Copies over the section that are not members: 0** (of 29 census rows in 2 groups; `nonmembers.py`).
- **Card check:** THE BUG 0. Section members K1 708.6 words / 0.55 pieces a frame (ahead pages); **K2 0, K3 0, K4 0**.
- **Dwords sent by takes over ahead pages: 0.00 KiB a frame** (chk9: 2,623). All 3,035 takes over ahead pages found
  title memory unchanged: with the whole section in the group, nothing but the card writes these pages. A member made
  over ahead pages took its CPU side from another member for 1,094 pages, never from title memory.
- **Told gate: PASS 104, FAIL 1.** The FAIL is one window (13:27:37): stale ranges 0, LET OFF 115 "FFX told since the
  drain", all in one copy, #4801 0x1019d7b0000+0xc8000. That copy is not a member and is outside the chosen section.
  32 drains later all 115 were taken and 0 still differed.
  - The class has 0 windows in int-chk-s-prison / int-chk-s-ow / cc-chk2 / cc-chk4 / r3-chk8 / r3-chk9.
  - My branch lacks I2's 81f13a5 (the told-FFX quick-no fix). [I] A told-check timing race in FidelityFX-written
    memory, not mode 1's pages.
  - pic10 and pic10rt were cancelled before they started, as promised; the lead decides whether this clears them.
- **The lead's ruling (08:3x):** the FAIL does not stop the picture runs, because they test the plane mechanism and
  are not a merge. It DOES stop everything after them: no timing pair and no build for the owner until the told gate
  reads 0 FAIL on a branch with 81f13a5 merged.
- Done: merge 547dc02 (81f13a5 into sections, clean), build sections-11 through safe-build, gate run r3-chk11-s-prison
  (chk10's settings). If the same class shows again WITH the fix, it is a real told-check finding: I give its range,
  writer and timing.

### 5.9 `r3-pic10-s-prison` (sections-10, mode 1 wider group, rays off, no checks, 400 s, complete, 33.3 ms a frame) [M; I where marked]

- **Planes (K5's count): 0 in 93 warm doorway frames** (the guard in the open door, 5610-6530, every 10th).
  - Today's path: 17 / 72 in pl-dump-3, 107 / 403 pooled in planes-4, 4 / 18 in int-pic-full.
  - Fisher one-sided p = 2e-7 against pl-dump-3, 0.001 against int-pic-full.
  - The lead viewed 5850 and 6250: nothing in front of the guard.
- **Caveats (K5):** pic10 ran at 30 fps where the plane baselines ran at 21-24 fps, and on a different build. Control
  queued: `r3-pic10off-s-prison`, the same build, settings and captures with `VICTORY_SECTION_CARD=0`.
- **Why it is faster.** Per frame, median, pic10 against int-pic-full3 (same configuration, mode off):

| per frame | pic10 (mode 1) | int-pic-full3 (mode off) |
|---|---|---|
| fetched from the card | 0.20 MB | 21.0 MB |
| landed into title memory | 0.20 MB in 8 pieces | 18.8 MB in 526 pieces |
| sent up | 4.35 MB | 25.4 MB |
| card busy | 59.5 % | 67 % |

  Mode 1 removes the whole section's alias traffic, about 21 MB a frame each way. That this is the cause of the
  faster and steadier frames is [I]; the control will separate mode 1 from the build.
- **Stability (stability.py, the lead).** Captures are on, so this is not a timing figure.
  - pic10: median 33.3 ms, 17.6 % of frames over 35 ms, 66.5 % within 2 ms of the median.
  - int-pic-full3: median 36.2 ms, 56.1 % over 35 ms, 17.7 % within 2 ms.
- **Hitches over 100 ms after the scored start: 84** (int-pic-full3: 50). None falls on a capture frame or the frame
  after one.
  - 45 are in the first 20 s of scoring (title frames 1217-1267, 500-680 ms each; full3 has 22 there).
  - After that: 39 against 28.
  - Over 500 ms: a 509 ms hitch, and a 1,681 ms freeze at 191 s (title frame 4804).
- **The 1,681 ms freeze.** The whole process logged nothing from 13:40:43.655 to 45.439. My section code did
  nothing in that block: no member made, card tiles 3,086 since the start (no tile mapping), no take, landing or
  mapping change. The block's lines show:
  - the relay thread waiting 109.6 ms a frame for the card with nothing to land (about 27 before and after);
  - list translation at 675 ms on all threads (175 before and after);
  - the submitting thread waiting 1.6 ms a frame for the card.
  [I] This is I3.1's freeze class (int-pic-full3, without mode 1, has a 1,304 ms freeze at 335 s), not mode 1's own.
  The control will show whether it also comes without mode 1 on this build.

**`r3-pic10rt-s-prison` (rays on) ran on sections-10 (captures in `captures-r3-pic10rt-s-prison`) and is UNCOUNTED:**
the owner put ray tracing on hold at 09:0x ("focus on native work and translation thread lower usage"), so the rays-on
gate drops out of the path for now and nobody counts this run.

### 5.10 The control `r3-pic10off-s-prison` (sections-10, pic10's settings and captures, `VICTORY_SECTION_CARD=0`, complete) [M]

Captures are on in both runs, so none of these is a timing figure.

| | control (mode off) | pic10 (mode 1) |
|---|---|---|
| result frame_ms | 38.2 | 33.3 |
| stability median | 35.0 ms | 33.3 ms |
| p99 | 95.4 ms | 84.4 ms |
| frames over 35 ms | 49.9 % | 17.6 % |
| frames over 50 ms | 15.0 % | 7.9 % |
| within 2 ms of the median | 30.5 % | 66.5 % |
| hitches over 100 ms | 88 | 83 |
| longest | 833 ms (warm-up, 53 s) | 1,681 ms (190 s; my code idle, see 5.9) |
| translation threads (THIN), ms a frame | 147.8 | 122.4 |
| translation threads, processors per second | 3.83 | 3.67 |
| submit-preparing thread, ms a frame | 33.1 (86 % busy) | 21.5 (65 % busy) |

- The outside sampler (`cpusample.py`, proven on the control): the game used 10.95 processors and the machine 15.10 of
  16. pic10 had no sampler; the timing pair has it in both arms.
- No 1-second freeze in the control. One run each, so this neither pins pic10's freeze on mode 1 nor clears it.
- Planes in the control: K5 / K6 count them.
- Commit, clean sample with no game (09:17): 31.1 GB used, 15.5 GB not owned by a process, nonpaged 1.6 GB.
  Earlier: 10.7 at 04:10, 14.0 at 07:20, 15.3 at 08:27, with many engineers' runs in between.

### 5.11 `r3-chk11-s-prison` (sections-11 = 547dc02, 81f13a5 merged, chk10's settings, 420 s, complete, no errors): THE GATE PASSES [M]

- **Told check gate: PASS 106, FAIL 0.** No FFX let-off with the fix merged.
- **Card check:** THE BUG 0. Section members K1 776.7 words / 0.51 pieces a frame (ahead pages); **K2 0, K3 0, K4 0**.
- Group chosen at 0xaa5e70000+0x1800000 (0xe7c). 134 members made, 127 alive. **Non-members over the section: 0** of
  29.
- **Dwords sent by takes: 0.00 KiB a frame** (4,265 takes over ahead pages, title memory unchanged in all).
- Commit: before 15.5 GB not owned by a process (09:26:12, the game just started with 1.7 GB private); after 15.7 GB
  (09:35:27, no game). **Delta +0.2 GB.**
- Queued: the timing pair `r3-t1-off-s-prison` then `r3-t1-on-s-prison` (sections-11, 600 s each, no captures, no
  checks, refclass on). The processor sampler and commit samples are armed for both.

### 5.12 The timing pair `r3-t1-off-s-prison` / `r3-t1-on-s-prison` (sections-11, 600 s each, no captures or checks, refclass on; complete, no errors) [M; I where marked]

**The arms play different game content after about title frame 6500.**
- Draws a frame by run time match up to about 214 s (2,412 / 2,397, 4,691 / 4,600, 6,018 / 6,005), then part (at
  333 s: off 5,011, on 8,121). Late in the run the on arm drops about 2,400 draws a frame, as both arms do at the
  start; the off arm shows a steady 3,100 draws with 340 dropped.
- [I] The save's frame-keyed inputs (`VICTORY_KEYS_FRAME=6510-6545:S,...,6890-6925:W`) land at different game moments
  once the arms' frame counts differ.
- So the comparison uses the **common window, from the scored start + 20 s to title frame 6500** (off 190 s /
  4,934 frames, on 171 s / 4,977 frames). Other whole-run pairs on this save likely carry the same problem past
  frame 6500.

| common window | off | on |
|---|---|---|
| median | 34.5 ms | 33.3 ms |
| mean | 38.47 ms | 34.32 ms |
| p95 | 59.5 ms | 49.9 ms |
| p99 | 84.0 ms | 75.1 ms |
| frames over 35 ms | 47.7 % | 22.0 % |
| frames over 50 ms | 11.90 % | 4.92 % |
| within 2 ms of the median | 31.3 % | 55.1 % |
| hitches over 100 ms | 26 | 19 |
| longest | 185 ms | 212 ms |
| gaps over 500 ms | 0 | 0 |
| translation threads (THIN) | 170.8 ms a frame | 145.1 ms a frame |
| submit-preparing thread | 31.6 ms a frame | 23.5 ms a frame |
| the game, processors busy | 12.45 (479 processor-ms a frame) | 11.42 (392) |
| the machine, of 16 processors | 15.00 | 13.15 |

- **Whole run, for the record only** (it mixes different content). Median 33.3 in both (the 30 fps cap); mean 35.4
  against 34.6; p99 71.8 against 75.2; over 35 ms 20.5 % against 14.4 %; over 50 ms 5.55 % against 4.48 %; steady
  64.1 % against 69.9 %. Hitches over 100 ms: 47 against 80; 30 of the on arm's fall in minute 9, inside the diverged
  state.
- **Freezes:** no gap over 500 ms after warm-up in either arm (the whole run's longest after warm-up: off 185 ms,
  on 212 ms). pic10's 1.7 s freeze did not recur.
- **Commit, not owned by a process:**
  - chk11 +0.2 GB (15.5 to 15.7);
  - off +0.6 GB (16.4 to 17.0);
  - on +0.1 GB (17.0 to 17.1; the next game was starting at the after-sample);
  - +0.7 GB between my runs (another engineer's run).
  [I] It grows with every run and no more with mode 1: not my code's.
- Next, as the lead decides: pairs 2 and 3 (labels `r3-t1-off-2` / `r3-t1-on-2` ..., the same set files), judged
  on the same common window; then gates 4-5 (5.6).

---

## R4 (engineer R4, from 10:15, 2026-12-01)

### R4 hand-over: moved to the top of the file (11:40).

### R4.1 Will the group form in S open world and S city? (existing logs, mode 1 off) [M from logs; I where marked]

From "a buffer's host copy is in the card's memory start= len=" lines in cc-ab3-s-ow, tx-ab1-s-ow, tx-ab1-s-city
and cc-pass-s-city, against r3-t1-off-s-prison:
- **Open world, the same as prison.** The first copy of a chooser size is 0xaa5e70000 (24 MiB, card copy #2). After
  it come 0xa79660000 (25 MiB, #6), 0xa76460000 (50 MiB, #7) and 0xa9e8f0000 (24 MiB).
- **City: the same buffers at the same addresses, in another order.** The first copy of a chooser size is the
  50 MiB skinning output 0xa76460000 (#7-8). The two 24 MiB copies follow about 0.5 s later. No copy in
  0xa00000000-0xb00000000 reaches the card before it. So the city's group forms at 0xa76460000.
  - [I] That is the same physical section only if the title lays memory out as on prison. On prison 0xa76460000
    is a member of the group chosen at 0xaa5e70000 (section 0xe7c).
- [D, `sections.rs` `card_for`] The chooser takes the first card copy anywhere whose length is exactly 0x1800000 or
  0x3200000 (64 KiB aligned). Nothing ties it to this section. In these logs the first such copy always lies in it.

### R4.2 Design note: the chooser picks by size, not by section (the lead's request, 10:25; no code yet) [D; I where marked]

**What it does today** (`sections.rs` `card_for`). The group forms at the FIRST copy made in the card's memory that
meets two conditions: its length is exactly one of the `size+` values (0x1800000 or 0x3200000), and it is 64 KiB
aligned with every page known. The chosen sections are whatever sections that copy's pages lie in. After that, a
copy is a member only if every page of it lies in those sections. Nothing in the rule names the transient GPU
section (S: 0xe70/0xe7c, 297 MiB, reserved; X: 710 MiB, reserved). In every log read so far, the first copy of
either size lies in that section: prison, open world, city (R4.1).

**What the size rule risks in a scene we have not tested:**
- **No copy of either size reaches the card.** Mode 1 is off there. That is safe, but it fixes nothing, and only the
  log says so: no "chosen sections" line.
- **Another 24 or 50 MiB buffer in another section reaches the card first.** The group then forms over that buffer's
  section, for example the streaming pool (3,977 MiB on S, about 15 pages remapped a frame, texture copies over its
  pages).
  - The skinning section stays on today's path, so there is no fix for the planes there.
  - The other section gets one card memory per page under conditions that were never measured: mapping changes
    under members, landings for texture copies, CPU lock windows.
  - [I] The mechanism is generic: it lands for CPU readers, follows mapping changes, and gives up if a tile cannot
    follow. So the expected failure is slowness or a give-up, not wrong bytes. But that has only been checked in the
    transient section.
- **Section copies reach the card before the first copy of a chooser size.** Those copies are NOT members. They keep
  their own card copy and copy-back, and members' takes re-send their landings. This is the chk9 gap. The city's
  order (the 50 MiB copy first) happens to avoid it, but another scene's order may not.
- **A console profile whose buffer sizes differ** (possibly X; gate 5 reads the census first). Mode 1 would be off
  there, or would form at a different buffer.

**What would make it robust:**
1. **Choose by the section itself (recommended).** A new form `VICTORY_SECTION_CARD_AT=section+<hex bytes>`. Before
   any group exists, a copy qualifies if every one of its pages lies in a section whose registered size
   (`inplace::sections_list()`: handle, bytes, committed) is exactly that size and which is reserved, not committed.
   - The group then forms at the first card copy over that section, the earliest moment possible. So there are no
     pre-group non-members in any scene, whatever the order of the copies.
   - A section of another size can never be chosen.
   - Each console profile's value comes from its census (S 297 MiB, X 710 MiB; the exact bytes are in the census
     section listing). An unknown profile or a new game version leaves mode 1 off, which is safe.
   - [D] Size of the change, read in `sections.rs`: one enum variant and its parse (about 3 lines), and about 10
     lines in `card_for`'s "no group yet" branch (look up the sections of the copy's keys in `sections_list()`,
     compare bytes and committed). The chosen-sections log line already exists. No change outside `sections.rs`.
     About 15 lines in all, plus a release check, a told and card check on each scene, and the picture gate.
2. **Choose by what the buffer is** (the UAV of the CS_PedStandardSkinning_* / CS_PosOnlyLodSkinning dispatches).
   - The copy is made before any bind tells us its writer, so the group would have to form later, at the first
     skinning dispatch's bind, and re-home copies already made.
   - It ties the rule to the title's shader names.
   - A larger change for no gain over 1.
3. **Without code, as a stated limit:** the owner's switches work only where the census has shown that the first
   copy of a chooser size lies in the transient section (so far: S prison, S open world, S city, if gate 4 confirms).
   Every run read quotes the "chosen sections" line.

### R4.3 Pair 1 re-cut at the same second (engineer I4's correction, integration.md I4.1) [M]

R3's common window (5.12) ends each arm at its OWN title frame 6500. Before that frame the scene runs on real time:
the draws a frame step at the same seconds in both arms, and the time-keyed inputs land within 3 s of each other. So
the faster arm (on) reaches frame 6500 sooner, and the frame cut gives the slower arm (off) about 19 s more content,
heavier content. The clean cut stops both arms at the same second: the moment the faster arm passes frame 6500.
R3's figures in 5.12 stand as written; this is the same pair cut both ways. Tool: `tools\r4\pairtime.py <off> <on>
...` (it imports `r3\commonwin.py`'s present() and percentiles; the TIME cut's median, mean and shares follow I4's
`i4\cwpairs.py` "tim" cut; pairtime adds p99, hitches, gaps and the processor figures over the same seconds).

Off passes frame 6500 at scored start + 210 s, on at + 191 s. TIME cut: + 20 .. + 191 s in both arms (171 s each;
off 4,470 frames, on 4,977).

| r3-t1 | TIME cut (clean) off -> on | FRAME cut (R3, 5.12) off -> on |
|---|---|---|
| median | 34.1 -> 33.3 ms | 34.5 -> 33.3 |
| mean | 38.22 -> 34.32 ms (-3.89) | 38.47 -> 34.32 (-4.15) |
| p95 / p99 | 59.4 / 86.1 -> 49.9 / 75.1 | 59.5 / 84.0 -> 49.9 / 75.1 |
| over 35 ms | 45.5 -> 22.0 % | 47.7 -> 22.0 % |
| over 50 ms | 11.28 -> 4.92 % | 11.90 -> 4.92 % |
| steady (within 2 ms of the median) | 33.8 -> 55.1 % | 31.3 -> 55.1 % |
| hitches over 100 ms / gaps over 500 ms | 26 -> 19 / 0 -> 0 | 26 -> 19 / 0 -> 0 |
| translation threads (THIN) | 164.3 -> 145.1 ms a frame | 170.8 -> 145.1 |
| submit-preparing thread | 31.1 -> 23.5 ms a frame | 31.6 -> 23.5 |
| the game | 12.46 -> 11.42 processors (476 -> 392 processor-ms a frame) | 12.45 -> 11.42 (479 -> 392) |
| the machine, of 16 | 14.98 -> 13.15 | 15.00 -> 13.15 |

- The frame cut's bias in pair 1 favours the on arm, but only a little: mean 0.26 ms, over 35 ms 2.2 points, over
  50 ms 0.6 points, THIN 6.5 ms a frame, the game 3 processor-ms a frame. The freeze answer is unchanged.
- From here on, pairs are judged on the TIME cut, and every report states its window in seconds.

### R4.4 The section chooser, built: sections-12 = 828be3b (the lead's go, 10:30) [D; M for build and test]

- `VICTORY_SECTION_CARD_AT=section+<MiB>`, decimal. Before a group exists, a card copy names it if every one of its
  64 KiB pages lies in a RESERVED section whose size in whole MiB (bytes >> 20, as the in-place census prints
  "section 0x.. of N MB") is N. The group's sections are that one section.
  - The group forms at the first card copy over the section, so there are never pre-group non-members.
  - A copy in another section, a copy partly over the section, or a committed section of that size never names it.
  - An unknown size leaves mode 1 off.
  - The address and `size+` forms behave as before.
- Why MiB and not bytes: no log has the exact size. The census prints bytes >> 20, and xmem logs the allocation
  only at debug level. The sections lie far apart: S 3977 / 297 / 220 / 185 / 20 MB, X 6236 / 710 / 185 MB. The
  chosen-sections line now also logs each section's exact bytes and reserved/committed.
- Code (sections.rs only):
  - a `Chosen::Section` variant;
  - `parse_chosen()` (the old parse, moved out of `chosen_at`);
  - `names_group()` (the choice, a pure function);
  - `card_for` reads `inplace::sections_list()` before taking the group's lock (as `key_of` does) and only while no
    group exists;
  - the log field.
  About 17 functional lines, plus the test.
- Unit test `the_group_is_named_by_address_size_or_reserved_section`: ok. Diag build rc 0 (148 s), sections-12
  sha256 2837E229...8E9B. **The release check has not run yet.**
- The lead's setting for every sections-12 run: `section+297,section+710` (one setting for S and X; on each console
  the other entry must match nothing).

### R4.5 Series X: R3's census already answers the chooser question (r3-cv-x-prison, sections-5) [M]

- Sections: 0xe70 of **710 MB reserved** (the transient GPU memory), 0x11cc of 6236 MB reserved (streaming pool),
  0x1148 of 185 MB committed.
- Big card copies, in order: #2 0xf8a620000 24 MiB, #5 0xf2c000000 25 MiB, #7 0xf28e00000 50 MiB (group 1's
  skinning output), then a 36 MiB copy and two more 24 MiB copies. These are the same sizes and order as on S, so the
  old size chooser would form on X too.
- The section form needs `section+710` there; it is covered by the one setting. The check `r3-chk12-x-prison` waits
  for three clean S checks (the lead).

### R4.6 Pair 2 `r3-t2-off-s-prison` / `r3-t2-on-s-prison` (sections-11, 600 s each, t1 set files; complete, exit 0, no errors, left out hook 0) [M; I where marked]

Off passes frame 6500 at scored start + 214 s, on at + 220 s. TIME cut: + 20 .. + 214 s in both arms (194 s each).

| r3-t2 | TIME cut off -> on | FRAME cut off -> on |
|---|---|---|
| median | 35.3 -> 34.6 ms | 35.3 -> 34.7 |
| mean | 38.96 -> 39.01 | 38.96 -> 39.03 |
| p95 / p99 | 61.9 / 83.4 -> 63.5 / 98.2 | 61.9 / 83.4 -> 63.3 / 97.2 |
| over 35 ms | 51.3 -> 48.5 % | 51.3 -> 48.9 % |
| over 50 ms | 13.53 -> 15.46 % | 13.53 -> 15.55 % |
| steady | 21.9 -> 25.4 % | 21.9 -> 24.6 % |
| hitches over 100 ms / longest / gaps over 500 ms | 24 -> 48 / 168 -> 241 ms / 0 -> 0 | the same |
| THIN | 176.5 -> 163.0 ms a frame | 176.5 -> 169.8 |
| submit-preparing thread | 32.2 -> 27.9 | 32.2 -> 28.0 |
| the game | 12.51 -> 11.19 processors (488 -> 437 processor-ms a frame) | the same |
| the machine, of 16 | 14.88 -> 14.99 | the same |

**The pair is not clean: an outside load from 11:04 local.** The sampler gives other processes' load (the machine
less the game) by 30 s from the scored start:
- off arm 2.2-3.0 processors until + 270 s, then 4.9 / 4.6 / 4.2 / 3.9;
- on arm 3.0-4.3 for the whole run (about 3.7 in the window, against about 2.4 in the off arm's window);
- pair 1: off about 2.6, on about 1.8.
The extra load also used the card:
- **The off arm froze for 1,705 ms at 11:04:46-48** (scored start + 312 s, title frame 9155, past the window), with
  669 and 495 ms frames beside it. The process wrote no log line for 2.5 s. The first line after the stall is "the
  system changed the budget of the card's memory from 14872 MB to 14553 MB (frame 9155)"; a +282 MB budget change
  came 3 s before it.
- In the on arm the card's budget flapped 11 times in 10 s (11:13:49-58, frames 4025-4297, inside the window),
  15209 <-> 14382 MB. Another process was taking and returning card memory.
- I could not name the process afterwards (nothing that started then still runs; remoting, OBS and Afterburner are
  idle now). From pair 3 on, TH2's `th\machine.ps1` runs beside every arm (30 s).
- [I] The on arm's pacing loss is the outside load, not mode 1. The processor gains hold under it: THIN -13.5 ms a
  frame, submit thread -4.3, the game -51 processor-ms a frame.
- The 1.7 s freeze came with mode 1 OFF. It coincides with a change of the card's memory budget by the system (for
  the int-freeze study).
- Commit, not owned by a process: off 17.0 -> 17.4 (+0.4 GB), on 17.5 -> 17.3 (-0.2 GB).

### R4.7 Which pairs count for pacing: the lead's rule (fixed 11:35, before pair 3 is read) [M]

A pair counts for PACING only if both of these hold over its TIME-cut window:
- (a) the outside load (machine less game, mean over the window) differs between the arms by less than 0.5
  processors;
- (b) neither arm logs more than 2 "changed the budget of the card's memory" lines inside the window.
`r4\pairtime.py` prints both and the verdict for every pair.

| pair | outside load off -> on | card-budget changes in the window off / on | counts for pacing |
|---|---|---|---|
| r3-t1 | 2.52 -> 1.73 (0.79 in the ON arm's favour) | 1 / 1 | **no** (a) |
| r3-t2 | 2.36 -> 3.80 (1.44 against the on arm) | 1 / 11 | **no** (a, b) |

- **No clean pacing pair yet.** Pair 1's pacing gain (over 35 ms 45.5 -> 22.0 %) is flattered by 0.8 processors of
  outside load in the on arm's favour. Pair 2's loss (48 hitches against 24) is the reverse. Neither counts for
  pacing.
- **The processor figures stand** in both pairs, reported with the outside load beside them. On - off, TIME cut, 2
  pairs, mean (se):
  - translation threads (THIN) **-16.4 (2.9) ms a frame** [-19.2, -13.5];
  - submit-preparing thread **-5.9 (1.6) ms a frame** [-7.6, -4.3];
  - the game **-68 (17) processor-ms a frame** [-84, -51].
- Pair 3 is placed together (about 12:35) and has TH2's machine sampler beside each arm. Pair 2b is decided after
  pair 3 is read.

### R4.8 For I4: the 1.7 s freeze in r3-t2-off-s-prison (mode 1 OFF, sections-11) [M]

The present trace has a 1,705 ms interval ending 16:04:48.730 UTC (11:04:48 local; scored start + 311.7 s, title
frame 9155), with 495 ms (ending 16:04:45.013), 307 ms (16:04:45.562) and 669 ms (16:04:50.109) beside it. The log
(stderr.log of bench-r3-t2-off-s-prison):
- `16:04:45.732033Z INFO victory_gpu::host: the system changed the budget of the card's memory from 14510 MB to 14792 MB (frame 9127); at the last look 12432 MB of the card's and 7060 MB of the PC's shared memory were in use`
- 16:04:46.240032Z is the last line before the silence (the per-second lines at 16:04:46.24 come as usual).
- **No line at all from 16:04:46.240 to 16:04:48.708 UTC (2.47 s)**, the per-second lines included.
- `16:04:48.708784Z INFO victory_gpu::host: the system changed the budget of the card's memory from 14872 MB to 14553 MB (frame 9155); ...`
  is the first line after it, then `video memory as the system counts it, right after that change: the card's own:
  budget 14553 MB, in use 12432 MB, 7732 MB could still be reserved, 0 MB reserved`. The 14792 -> 14872 change in
  between was not logged.
- The sampler shows other processes' load rising from about 2.3 to 4.9 processors in the same 30 s (scored start
  + 300 s). safe-build held every gated job then (the lead); the load was not one of ours.
- [I] Another process took card memory and processor time at that moment. The system's budget change and our
  process's 2.5 s stall coincide to within the log's second.

### R4.9 `r3-chk12-s-prison` (sections-12 = 828be3b, `section+297,section+710`, chk11's checks, 420 s; complete, exit 0, no errors, left out hook 0): THE GATE PASSES [M]

It ran under build load (the lead placed it there to let starved builds run), so it is correctness only; its
41.6 ms a frame is not a timing figure.
- **Chosen sections (one line, one section):** `start=0xaa5e70000 len=0x1800000 sections=["0xe9c"]
  bytes=[Some("0x12900000 reserved")]`. This run's census lists "section 0xe9c of 297 MB, reserved", and 0x12900000
  is exactly 297 MiB. The group forms at the same copy as with the size chooser (the first card copy over the
  section). The 710 entry matched nothing.
- **Told check gate: PASS 108, FAIL 0.**
- **Card check:** 11,736 frames, THE BUG 0. Section members K1 1237.6 words / 0.63 pieces a frame (ahead pages);
  **K2 0, K3 0, K4 0.**
- Members 127 made, 127 alive, 1 section, 307 MiB. Card tiles 3,086 (192 MiB in 4 heaps). Census: 29 copies over
  0xe9c in 2 groups, **NOT members 0.**
- Takes over ahead pages 3,019 since the start, **dwords sent by takes 0 KiB**. Lock windows over ahead pages 0,
  pages landed 0, mapping changes under members 0. writers.py: 0 events.
- Commit, not owned by a process: 17.1 -> 17.5 GB (+0.4). The after-sample was taken while another process held
  11 GB private; the "not owned" figure is unaffected by that.

### R4.10 `r3-chk-s-ow` (sections-12, `section+297,section+710`, chk12.set, S open world, 420 s; complete, exit 0, no errors, left out hook 0, 55.9 ms a frame): mode 1 clean, but the told gate has 2 FAIL outside the section [M; I where marked]

- **Group forms:** `start=0xaa5e70000 len=0x1800000 sections=["0xe58"] bytes=[Some("0x12900000 reserved")]`. This
  is the run's "section 0xe58 of 297 MB, reserved", and the same copy as on prison. Members 127 made, 127 alive,
  1 section, 307 MiB, card tiles 3,086 (192 MiB). Census: 29 copies over 0xe58, **NOT members 0.**
- **Card check:** 9,976 frames, THE BUG 0. Section members K1 3500.8 words / 2.5 pieces a frame; **K2 0, K3 0,
  K4 0.**
- **Takes:** 4,016 over ahead pages, **dwords sent by takes 0 KiB.** Lock windows over ahead pages 0, landed 0,
  remapped 0, writer events 0.
- **Told gate: PASS 108, FAIL 2.**
  - Both FAILs are the same 1 byte: 0x920cc848c+0x1 in copy #3830 0x920cc8480+0x1f40, an 8000-byte buffer that is not
    64 KiB aligned, so it can never be a member.
  - The check gives class "old path", bound as "other", block's last tell "never told / not kept", stale 8 drains
    after the check, and "not a member of the chosen sections".
  - Times: 17:24:51 and 17:25:21 UTC.
  - int-chk-s-ow (integrate-1, 11-30) passed 106 / 0 with the same three 8000-byte buffers at other addresses.
  - [I] The byte is outside the section and on today's path. This run alone cannot clear mode 1: sections-12
    differs from integrate-1 by more than mode 1, and the check samples 1 range in 4.
  - Proposed control: `r3-chk-s-ow-off` (sections-12, VICTORY_SECTION_CARD=0, the same checks); the lead decides.
- Load: builds ran beside the run's first minutes (outside load 10.8 / 8.8 / 8.0 / 6.7 processors, then about 3).
- Commit, not owned by a process: 18.7 -> 18.9 GB (+0.2).

### R4.11 Pair 3 `r3-t3-off-s-prison` / `r3-t3-on-s-prison` (sections-11, 600 s each, t1 set files, TH2's per-process sampler beside both; complete, exit 0, no errors, left out hook 0) [M; I where marked]

Off passes frame 6500 at scored start + 216 s, on at + 187 s. TIME cut: + 20 .. + 187 s in both arms (167 s each;
off 4,409 frames, on 4,906).

| r3-t3 | TIME cut off -> on | FRAME cut off -> on |
|---|---|---|
| median | 34.0 -> 33.3 | 34.6 -> 33.3 |
| mean | 37.90 -> 34.06 | 38.20 -> 34.06 |
| p95 / p99 | 60.3 / 82.7 -> 48.7 / 68.8 | 59.8 / 81.5 -> 48.7 / 68.8 |
| over 35 ms | 44.3 -> 18.3 % | 47.5 -> 18.3 % |
| over 50 ms | 11.02 -> 4.46 % | 11.43 -> 4.46 % |
| steady | 32.6 -> 60.4 % | 29.3 -> 60.4 % |
| hitches over 100 ms / longest / gaps over 500 ms | 17 -> 12 / 187 -> 154 ms / 0 -> 0 | the same |
| THIN / submit thread | 158.9 / 29.4 -> 140.1 / 23.1 ms a frame | 165.9 / 31.3 -> 140.1 / 23.1 |
| the game | 12.14 -> 11.45 processors (460 -> 390 processor-ms a frame) | 12.15 -> 11.45 (464 -> 390) |
| the machine, of 16 | 14.76 -> 12.86 | 14.75 -> 12.86 |
| machine less game | 2.62 -> 1.40 | 2.60 -> 1.40 |
| card-budget changes in the window | 65 -> 1 | 65 -> 1 |

- No gap over 500 ms in either whole run.
- **By the lead's rule as written (R4.7) pair 3 does not count for pacing:** (a) 2.62 -> 1.40, (b) 65 changes in the
  off arm.
- **But TH2's per-process sampler** (`th\machine-r3-t3-*.txt`, 24 samples an arm) puts the OTHER PROCESSES at 0.47
  (off) and 0.38 (on) processors (audiodg, powershell, obs64, claude at the top): a difference of 0.09. The rest of
  "machine less game" is processor time charged to no process: interrupts and DPCs, about 2.15 off and 1.0 on.
  - [I] That follows our own card traffic, so (a) as written measures mode 1's own effect here.
  - Pair 2's 11:04 rise was a real outside change (the same arm's level jumped mid-run).
  - The lead was asked whether (a) should use the per-process figure.
- **The budget bursts:** 65 changes within 27 s (18:28:16-43 UTC, title frames 3311-4123), 15209 <-> 14425 MB.
  - Pair 2's on arm had its 11 in frames 4025-4297: the same stretch of the scene, in the other arm.
  - Whole-run counts: t1 1 / 1, t2 3 / 11, t3 66 / 1, chk12 0, chk-s-ow 3.
  - The per-process sampler shows nothing new at that moment. [I] The bursts may come from that stretch of the scene,
    not from another process.
- **Three pairs, TIME cut, on - off, mean (se):**
  - THIN **-17.2 (1.9)** ms a frame [-19.3, -13.5, -18.9];
  - submit thread **-6.1 (1.0)** [-7.6, -4.3, -6.4];
  - the game **-68 (10)** processor-ms a frame, **-1.02 (0.19)** processors;
  - for pacing, only if the rule admits the pairs: over 35 ms -17.4 (7.3) points [-23.5, -2.8, -25.9], over 50 ms
    -3.7 (2.8), mean -2.6 (1.3) ms, median -0.72 (0.04), steady +17.5 (7.3).
- Commit, not owned by a process: t3-off 19.5 -> 19.6 GB, t3-on 18.6 -> 19.8 GB.

### R4.12 The pacing rule corrected AFTER pair 3 was read (the lead, about 14:00, 2026-12-01): the instrument for (a), and the test of (b) [M; I where marked]

**What changed and why.** The rule's intent was "equal OUTSIDE load". Its instrument for (a), "machine less game"
from cpusample, turns out to include processor time charged to NO process (interrupts, DPCs: driver work), and the
treatment itself changes that. Pair 3 showed it: TH2's per-process sampler put the other processes at 0.47 / 0.38
processors, while "machine less game" read 2.62 / 1.40. The change was made after pair 3 was read, for that reason.
The old verdicts stay visible:

| pair | (a) OLD: machine less game, off -> on | (a) NEW: other processes (per-process sampler) | (b) budget changes in window | verdict OLD | verdict NEW |
|---|---|---|---|---|---|
| r3-t1 | 2.52 -> 1.73 | not measured (no sampler) | 1 / 1 | no | **not verifiable**: shown, flagged, not pooled |
| r3-t2 | 2.36 -> 3.80 | not measured; the on arm's own level jumped mid-run at 11:04 (a measured outside event) | 1 / 11 | no | **excluded** (outside event) |
| r3-t3 | 2.62 -> 1.40 | **0.47 -> 0.38 (passes)** | 65 / 1 | no | (a) passes; (b) tested below |

**(a) from now on:** other processes' processor time from `th\machine.ps1` (the per-process sampler) must differ by
less than 0.5 processors between the arms.

**Evidence that the no-process time is our own driver work** (machine less game by 30 s, scored start + 0 .. 210 s,
before any outside event):
- off arms: t1 2.51 2.27 2.40 2.38 2.77 2.80 2.69 (mean 2.55); t2 2.55 2.98 2.19 2.21 2.24 2.36 2.21 (2.39);
  t3 2.53 2.64 2.64 2.58 2.58 2.66 2.51 (2.59);
- on arms: t1 1.76 2.12 1.66 1.48 1.58 1.60 2.01 (1.74); t3 1.58 1.42 1.31 1.34 1.39 1.38 1.38 (1.40); t2 4.09 ...
  3.57 (3.85), but that whole arm ran under the 11:04 outside event, so it is not comparable.
- **Measured:** the off arms sit at 2.4-2.6 in all three pairs, and the on arms at 1.4-1.7 in the two without an
  outside event. That is 0.8-1.2 processors lower with mode 1.
- In pair 3, with the per-process figure taken out, the time charged to no process is 2.12 (off) against 1.03 (on).
- [I] This is interrupt and DPC time from the card traffic that mode 1 removes.

**(b) tested on pair 3.** The off arm's 65 budget changes fall at scored start + 97.8 .. + 124.8 s. That stretch, plus
5 s on either side (+ 92.8 .. + 129.8 s), was cut from BOTH arms' window (+ 20 .. + 187 s):

| pair 3, off -> on | mean ms | p99 | over 35 ms | over 50 ms | hitches over 100 ms |
|---|---|---|---|---|---|
| whole window | 37.90 -> 34.06 | 82.7 -> 68.8 | 44.3 -> 18.3 % | 11.03 -> 4.47 % | 17 -> 12 |
| without the burst stretch | 39.39 -> 34.27 | 91.0 -> 73.0 | 53.3 -> 22.8 % | 14.10 -> 5.33 % | 17 -> 12 |

Within the off arm alone, the stretch is its SMOOTHEST part:

| off arm | mean | p99 | over 35 ms | over 50 ms | hitches |
|---|---|---|---|---|---|
| 30 s before (+ 63 .. + 93 s) | 36.16 | 91.8 | 30.1 % | 7.59 % | 7 |
| the burst stretch (+ 93 .. + 130 s) | 33.45 | 68.4 | 17.4 % | 1.90 % | 0 |
| 30 s after (+ 130 .. + 160 s) | 36.84 | 70.5 | 47.4 % | 7.99 % | 0 |

The on arm in the same seconds: 34.56 / 33.33 / 33.48 ms mean, over 35 ms 8.4 / 3.1 / 23.8 %.
- **The budget changes do not carry the difference.** Without them the off -> on gap is larger (over 35 ms 53.3 ->
  22.8 %), and the off arm paces best while they happen.
- By the lead's stated test, (b) is dropped as a criterion; the lead says so. Pair 3 then counts for pacing under
  the corrected rule.
- **Pair 4** (`r3-t4-off-s-prison` / `r3-t4-on-s-prison`, the per-process sampler beside both) is queued for a second
  sampler-verified pair. The lead makes no pacing claim to the owner on fewer than two.

### R4.13 `r3-chkq-off-s-ow` (sections-12, mode 1 OFF, VICTORY_TOLD_CHECK_EVERY=1 and _KB=8192, quiet, 420 s; complete, exit 0, no errors, left out hook 0) [M]

- **Told gate: PASS 105, FAIL 0.** No told-check window has a stale range.
- Card check: 9,403 frames, THE BUG 0.
- The three 8000-byte buffers were present (0x920cc6100, 0x920cc8100, 0x920ccde00) and checked every range.
- Other processes: 0.67 processors (per-process sampler).
- Next: `r3-chkq-on-s-ow` decides. If it is stale, the FAIL is linked to mode 1; if it is clean, the FAIL is rare
  and unresolved (the lead's rule, hand-over).

## R5 (engineer R5, from 13:55, 2026-12-01)

R4.13 above was written by R4 after it handed back (woken by its own watch). The lead stood R4 down at about 14:30.
R4.13 agrees with R5.1. From R5 on, R5 is the only reader and writer of this file.

### R5.1 The quiet open-world pair `r3-chkq-off-s-ow` / `r3-chkq-on-s-ow` (sections-12, chk12 + `VICTORY_TOLD_CHECK_EVERY=1;VICTORY_TOLD_CHECK_KB=8192`, 420 s each; both complete, exit 0) [M; I where marked]

| | off (mode 0) | on (mode 1) |
|---|---|---|
| complete / exit / errors in result | yes / 0 / none | yes / 0 / none |
| left out hook / ERROR lines | 0 / 0 | 0 / 0 |
| told gate | **PASS 105, FAIL 0** | **PASS 106, FAIL 0** |
| told windows (round 19) / with a stale range | 104 / 0 | 105 / 0 |
| sampling | 1 in 1 in every window | 1 in 1 in every window |
| ranges compared (r3-chk-s-ow at 1 in 4: 3.01 M) | 11.32 M (3.8x) | 12.49 M (4.2x) |
| compared a frame / cost on the submitting thread | 15.6 MiB / 7.1 ms | 15.6 MiB / 6.7 ms |
| the three 8000-byte old-path buffers (present?) | 0x920cc6100, 0x920cc8100, 0x920ccde00 | 0x920cc1700, 0x920cc3700, 0x920cc5700 |
| card check frames / THE BUG | 9,403 / 0 | 10,549 / 0 |
| chosen sections | none (mode 0; no group line) | ONE: `start=0xaa5e70000 len=0x1800000 sections=["0xe50"] bytes=[Some("0x12900000 reserved")]` = the run's "section 0xe50 of 297 MB, reserved" |
| members (made / alive), size | - | 127 / 127, 307 MiB, 1 section, card tiles 3,086 (192 MiB) |
| section members K1 / K2 / K3 / K4 (words a frame) | - | 3055.0 / **0 / 0 / 0** |
| census copies over the section / NOT members | - | 29 (2 groups) / **0** |
| takes over ahead pages / DWORDS SENT BY TAKES | - | 4,419 / **0.00 KiB**; lock windows 0, remapped 0 |
| other processes (per-process sampler, 18 samples) | 0.67 processors (max 1.0) | 0.50 (max 0.8) |
| frame (checks on; not a timing run) | 58.3 ms | 53.1 ms |

**Verdict by the lead's rule: BOTH CLEAN -> the r3-chk-s-ow FAIL is unresolved and rare.** Mode 1 is neither
linked nor cleared by this pair.

What the sampling implies:
- [I] If r3-chk-s-ow's stale byte were a steady property of a run, a 1-in-1 run would show about 4 x 2 = 8 stale
  windows (Poisson). Seeing 0 in the ON arm then has a chance of about e^-8 = 0.0003. So the stale byte is an
  EPISODE that some runs have and others do not, not a rate that sampling dilutes.
- [M] Open-world told runs so far: int-chk-s-ow (integrate-1, 1 in 4) 0; r3-chk-s-ow (mode 1, 1 in 4) 2 windows, the
  same byte, 30 s apart; chkq-off (1 in 1) 0; chkq-on (1 in 1) 0. That is 1 episode in 4 runs.
- [I] With p = 1/4 a run, a clean pair has a chance of 0.75^2 = 0.56, so this pair is what p = 1/4 predicts. The 95%
  range on p from 1 in 4 is about 0.006 to 0.81.
- [I] Runs needed (1 in 1, about 9 minutes each with start-up):
  - by the rule, one stale OFF arm settles it as today's path, so OFF runs come first;
  - to see the episode at least once with 95% chance, n = ln 0.05 / ln(1 - p): p = 1/4 -> 11 OFF runs (about
    1 h 40); p = 1/10 -> 29 runs (about 4 h 20);
  - attributing it to mode 1 (stale in ON, never in OFF) takes about as many again in the ON arm.
- [M] The two FAILs in r3-chk-s-ow (17:24:51 and 17:25:21 UTC) were NOT in its build-load stretch. Machine less game
  over the 30 s before each was 2.87 and 2.74 processors (from 11.9 at the start, 4.6 by 17:22). That instrument
  includes our own driver time.
  - [I] Heavy outside load is not shown to be what triggered it.
- [I] A cheaper attribution than ~11+ runs would be a narrow log of the write watch's events on the three 8000-byte
  buffers (when guarded, when hit, when re-armed). That is the write-watch owners' code, not mode 1's; not proposed
  for R5.

### R5.2 `r3-chk-s-city` (sections-12, `r4\chk12.set`: mode 1, told check 1 in 4 + card check, census, refclass, S city, 420 s; complete, exit 0, result errors none, left out hook 0, ERROR lines 0, 51.5 ms a frame) [M; I where marked; D = read in the source]

- **Chosen sections: exactly ONE.** `start=0xa76460000 len=0x3200000 sections=["0xe4c"] bytes=[Some("0x12900000 reserved")]`
  is the run's "section 0xe4c of 297 MB, reserved".
  - The group formed at the 50 MiB copy 0xa76460000: the first card copy over the section here is the same copy
    the size chooser would have taken.
- Members 127 made, 127 alive, not write-watched 0, guarded 127, 307 MiB, 1 section; card tiles 3,086 (192 MiB).
  MEMBERS' PAGES A REFUSED COPY SHOWS 0.
- Census: 29 copies over 0xe4c (2 groups), **NOT members 0** (`nonmembers.py`). "Partly over the chosen sections" is
  0.00 in all 514 per-frame lines.
- The two 24 MiB copies:
  - 0xa9e8f0000 is a member [M]: `a member start=0xa9e8f0000 len=0x1800000 offset=0x7d80000 pages=384`.
  - 0xaa5e70000 is a member [I]. It was made at 19:38:00.206, after the group, 64 KiB aligned, in census group 1
    (whose only section is 0xe4c) with "sections 1", and partly is 0. Its own member line falls past the log's cap
    [D: `sections.rs` `said()` prints the first 40 member lines; the last printed is at 19:38:00.159].
- **Card check:** 10,149 frames, **THE BUG 0**. Section members K1 692.7 words / 1.0 piece a frame; **K2 0, K3 0,
  K4 0.**
- **Takes:** 2,916 over ahead pages; **DWORDS SENT BY TAKES 0.00 KiB**; lock windows 0, remapped 0.
- **Told gate: PASS 105, FAIL 1.** Mode 1 itself is clean: everything above, and no stale range at all.
  - The FAIL is ONE window, 19:45:28 UTC (the last 88 frames). It reads `stale ranges 0 + LET OFF 75`, all "FFX told
    since the drain", all in ONE copy: **#4157 0x101ac300000+0xc8000** (800 KiB; first range 0x101ac3b9500+0x20).
  - That copy is a committed resource above 40 bits (`a GPU address above 40 bits ... backing="committed"`), not
    section memory, so not a member.
  - Writer: the FidelityFX DLL's copies. The told FFX line of the same window: 103.8 tells a frame at the DLL's
    copies, "the told check: let off as told since its drain 75".
  - 32 drains later: taken by the copy by then 75, still different 0, the title wrote them again 0.
  - It is the class of r3-chk10 (5.8: LET OFF 115 in copy #4801 0x1019d7b0000+0xc8000, the same size), which R3 put
    down to the missing 81f13a5.
  - **sections-12 contains 81f13a5** (via sections-11 = 547dc02). By R3's and the lead's earlier terms this is
    therefore a real told-check finding, not the old missing-fix artefact.
  - Windows of this class in the other sections-11/12 checks: chk11 0, chk12-s-prison 0, chk-s-ow 0, chkq-off 0,
    chkq-on 0.
  - [I] It is not mode 1's pages: a committed copy outside the section, written by FidelityFX, and every let-off range
    was caught up a moment later. Whether the class ever appears with mode 1 OFF is not known: no mode-1-OFF city told
    check on sections-11/12 exists. A grep of all 153 told-check logs (1.8 GB) for "FFX told since the drain [1-9]"
    would say; it goes through safe-build and only on the lead's word.
- **By the gate as written (told 0 FAIL): the city check does NOT pass**, so the city picture-run precondition is not
  met by the letter. The lead decides whether this class blocks the picture run, which tests planes, not a merge.
- No per-process sampler file was written for this run (not a timing run).

### R5.3 Pair 4 `r3-t4-off-s-prison` / `r3-t4-on-s-prison` (sections-11, `r3\t1-off/on.set`, 600 s each, TH2's per-process sampler beside both; both complete, exit 0, result errors none, left out hook 0, ERROR lines 0) [M; I where marked]

Read with `python fault-sites\tools\r4\pairtime.py` over all four pairs (output in R5's scratchpad, `pairtime4.out`).
Off passes frame 6500 at scored start + 214 s, on at + 188 s. TIME cut: + 20 .. + 188 s in both arms (168 s each; off
4,276 frames, on 4,848). The FRAME cut is in brackets.

| r3-t4, off -> on | TIME cut | [FRAME cut] |
|---|---|---|
| median | 35.7 -> 33.3 | [36.4 -> 33.3] |
| mean | 39.34 -> 34.70 | [39.63 -> 34.70] |
| p95 / p99 | 63.3 / 89.8 -> 51.7 / 75.8 | [62.3 / 89.3 -> 51.7 / 75.8] |
| over 35 ms | 53.0 -> 22.6 % | [55.4 -> 22.6 %] |
| over 50 ms | 13.70 -> 5.78 % | [14.25 -> 5.78 %] |
| steady | 17.7 -> 55.8 % | [16.2 -> 55.8 %] |
| hitches over 100 ms / longest | 29 -> 11 / 185 -> 188 ms | [31 -> 11 / 185 -> 188] |
| gaps over 500 ms | 0 -> 0 (whole run, `gaps.py --all`: 0 / 0) | [0 -> 0] |
| THIN / submit thread, ms a frame | 161.7 / 30.1 -> 143.2 / 23.0 | [167.3 / 31.6 -> 143.2 / 23.0] |
| the game | 11.67 -> 11.06 processors, 459 -> 384 processor-ms a frame | [11.71 -> 11.06, 464 -> 384] |
| **other processes (per-process sampler)** | whole arm 0.62 -> 0.63 (24 samples each); TIME-cut window 0.67 -> 0.72 | |
| machine less game (NOT the instrument) | 3.39 -> 2.51 | [3.35 -> 2.51] |
| card-budget changes (dropped criterion) | 1 -> 1 | |

- **Pacing rule (a): the difference is 0.01 processors (whole arm) or 0.05 (window), below 0.5. Pair 4 COUNTS for
  pacing.**
  - With pair 3 (0.47 -> 0.38; window 0.50 -> 0.40) there are now two sampler-verified pairs.
  - The window figure uses the samples whose 30 s lie in + 20 .. + 188 s: 6 / 6 for t4, 6 / 5 for t3.
- The on arm's last sample (15:12:30, 1.6, a build lock 31020) was taken after the game had exited (game 0.0). It is
  in the whole-arm mean; without it the mean is 0.59.
- [M] Time charged to no process (machine less game less other processes) was higher in both arms of pair 4 than in
  pair 3: off 2.77 (t3 2.12), on 1.88 (t3 1.03). The off -> on drop is about the same, 0.89 against 1.09.
  [I] Something besides the game raised driver-level time in both arms alike. It does not touch rule (a).
- **Pacing pooled over the sampler-verified pairs 3 and 4, on - off, mean (se = sd / sqrt 2), TIME cut [FRAME]:**
  - median -1.52 (0.83) [-2.18 (0.88)] ms; mean -4.24 (0.40) [-4.54 (0.40)] ms;
  - p95 -11.60 (0.03) [-10.87 (0.23)]; p99 -13.94 (0.06) [-13.12 (0.44)] ms;
  - over 35 ms -28.1 (2.2) [-31.0 (1.8)] points; over 50 ms -7.2 (0.7) [-7.7 (0.8)] points;
  - steady +32.9 (5.1) [+35.3 (4.3)] points; hitches over 100 ms -11.5 (6.5) [-12.5 (7.5)];
  - longest -15.5 (17.7) ms; gaps over 500 ms 0 in all four arms.
  - [I] With n = 2 the se has one degree of freedom. It shows that the two pairs agree, not a confidence interval.
- **Processor figures over all four pairs (TIME cut), on - off, mean (se):**
  - THIN **-17.5 (1.4)** ms a frame [-19.25, -13.50, -18.85, -18.45];
  - submit thread **-6.3 (0.7)** [-7.55, -4.30, -6.35, -7.15];
  - the game **-70 (7)** processor-ms a frame [-84, -51, -70, -75], **-0.91 (0.17)** processors.
  - FRAME cut: THIN -20.6 (4.6), submit -7.3 (1.0), -73 (8) processor-ms a frame, -0.93 (0.16) processors.
- Pairs 1 and 2, shown and not pooled for pacing (R4.12: pair 1 not verifiable, pair 2 excluded for an outside event):
  over 35 ms -23.5 and -2.8 points.

### R5.4 `r3-chkl-off-s-ow` (sections-12, mode 1 OFF, `r4\chkq-off.set` = chk12 + told check 1 in 1, 420 s, S open world, beside ONE defined load: `i3\loadrun4.ps1 -Label r3-chkl-off-s-ow -Cache r5-warm-cache`; complete, exit 0, result errors none, left out hook 0, ERROR lines 0, 56.6 ms a frame) [M; I where marked]

**First, the load ran beside the run [M]:**
- `i3\loadrun4-r3-chkl-off-s-ow.log`: the run started at 15:12:24 and the warm started through safe-build (pid 31020).
  `loadrun4-sb.out`: safe-build started 15:12:25, TH's warm with 10 processes, "3169 made in 191 s", exit 0, safe-build
  finished 15:15:45. The waiter then stopped its own cache's processes (0 left).
- The per-process sampler (`th\machine-r3-chkl-off-s-ow.txt`), other processes: 0.9, 1.0, 2.5, 2.5, 2.6, 1.6 processors
  (15:12:57-15:15:30, lock 31020 in each sample, the machine 15.2-16.0 of 16 busy). Afterwards 0.4-0.8, no locks.
- Machine less game by 30 s from the first cpu sample (cpusample; it includes our own driver time), against the
  failed run:

| s from start | 30 | 60 | 90 | 120 | 150 | 180 | 210 | 240 | 270 | 300 |
|---|---|---|---|---|---|---|---|---|---|---|
| r3-chk-s-ow (the FAIL run) | 10.2 | 11.4 | 9.5 | 7.9 | 8.8 | 7.2 | 8.4 | 4.9 | 3.5 | 2.9 |
| r3-chkl-off-s-ow | 11.0 | 8.6 | 6.3 | 6.1 | 6.6 | 5.9 | 2.8 | 2.8 | 2.8 | 2.1 |

  - The load was of the same kind and peak, but shorter (about 200 s against about 260 s) and lighter after the
    first minute (6 against 8 processors).
  - 39 told windows (2.95 M ranges) fell inside the load and 67 (8.19 M) after it.
  - r3-chk-s-ow's two FAILs came at its windows 88 and 94, about 3 minutes AFTER its load had dropped. The same stretch
    after the load is covered here: the run went on to 20:21:25 UTC, about 5.5 minutes after the load ended.

**The checks:**
- **Told gate: PASS 106, FAIL 0.** 105 told windows, all 1 in 1, 11.14 M ranges compared, stale ranges 0 in every
  window, LET OFF 0 in every window.
- The three 8000-byte old-path buffers were present: 0x920365d80, 0x920367e80, 0x920cbb080.
- Card check: 9,350 frames, THE BUG 0.
- Mode 1 off: no chosen-sections line, no members.

**Verdict by the lead's rule (fixed before the run): CLEAN, so the r3-chk-s-ow FAIL stays UNRESOLVED.** It is carried
as a known rare open item, and no more runs go on it. The open-world picture runs stay on hold until someone builds the
narrow write-watch log (events on the three 8000-byte buffers).
- [I] Open-world told runs now: 1 episode in 5 (int-chk 0, r3-chk-s-ow 2 windows, chkq-off 0, chkq-on 0, chkl-off 0).
  The load did not reproduce it in one run. One run cannot exclude load as a factor (p = 1/4 would give a clean run
  3 times in 4).

### R5.5 The LET OFF scan over all told-check logs (the lead's request, about 15:00; one below-normal process, 15:34:11-15:34:18, after lead-bench-x-prison ended) [M; D = read in the source; I where marked]

Script: R5 scratchpad `letoff_scan.py`, read-only; output `letoff_scan.out` (338 windows). It covers 154 runs with
`VICTORY_TOLD_CHECK=1`; **59 of them have the round-34 gate line** that reports LET OFF. The 95 older runs cannot show
the class. All 59 had `VICTORY_TOLD_FFX=1`: 9 with mode 1 on, 50 with mode 1 off or absent (builds before the switch).

**The FidelityFX class ("FFX told since the drain"): 3 windows in 3 runs, 205 let-offs, still different 0 in every one.**

| run | build | scene | mode 1 | window (UTC) | LET OFF (FFX) | the copy | relook 32 drains on: taken / still different / written again |
|---|---|---|---|---|---|---|---|
| r3-chk10-s-prison | sections-10 | prison | on | 13:27:37 | 115 (115) | #4801 0x1019d7b0000+0xc8000 | 115 / **0** / 0 |
| r3-chk-s-city | sections-12 | city | on | 19:45:28 | 75 (75) | #4157 0x101ac300000+0xc8000 | 75 / **0** / 0 |
| r34-hot-h1-prison | r34-engineer-h2 | prison | absent | 05:18:40 | 2,435 (15; + 2,420 wc) | not in the samples (the 8 samples are wc's) | 2,437 / **0** / 0 (next window 3,593 / 0 / 0) |

- **(1) Does it occur with mode 1 OFF? Yes, once:** r34-hot-h1-prison, a build without the switch: 15 FFX let-offs in
  one window. Whether that build had 81f13a5 was not checked.
  - By run: mode 1 on 2 of 9 runs, off or absent 1 of 50.
  - [I] One-sided hypergeometric p = 0.058 for 2 or more of the 3 falling in the 9 on-runs. That is weak, and
    confounded: the 9 on-runs are all the recent sections builds with card check and census.
  - Both on-run copies are the same kind of buffer: 0xc8000 bytes, committed, above 40 bits. Neither is a section
    member.
- **(2) Is "stale 0 + LET OFF n, later still different 0" a real stale read?** The checker's own words
  [D, `ledger\check.rs`]:
  - lines 292-297, what a let-off is: "They are bound by this submission and its copy did not hold the title's bytes
    after its refreshes; nothing of ours writes the copy's sends for it after the check (the check runs before them,
    on the same thread), so the card reads the older bytes unless its draws do not read these. That is not provable
    from a bound view: **each counts against the gate**."
  - lines 298-299, the relook: it asks "whether the copy took the bytes by then at all (still different with the
    title's bytes as they were: lost for later readers too)".
  - lines 984-990, the FAIL rule: `fail = st.differ != 0 || st.let_off - wc_let != 0 || (wc_let != 0 && !judged)`.
    Any non-wc let-off fails the window, whatever the relook finds.
  - **Plainly:** in all three FFX windows nothing was ever left different. The copy took every byte by the relook,
    so nothing was lost for later submissions. What the checker cannot decide, by design, is the ONE submission bound
    at the check: it read the older bytes IF its draws read those bytes.
  - [I] FidelityFX filling memory for a later list in a range bound wide, and a real one-submission old read, look
    the same to it. So this is a classification question for the told owners, not a lasting stale state. At worst
    it is one submission of older bytes in an 800 KiB FidelityFX buffer, in 3 windows of about 6,000 checked.
- **Other let-off classes, for completeness:** "wc block told since the drain" 702,461 let-offs (16 runs, all builds
  before sections: bind-t5, refresh, r2, r34, planes-4, heads); "wc lock window locked since the drain" 5.
  - "Still different" > 0 appeared ONLY there, on three r34 engineer builds: r34-hot-h1 16, r34-ip-off-mandy 18,
    r34-snap-h1 2.
  - It never appeared in an FFX window, and never on a sections build.

### R5.6 The owner's paragraph (draft for the lead, 2026-12-01 about 15:50; brought up to date with R5.7)

> **Card memory by section ("mode 1"), state on 1 December.**
> 1. What it is: the game keeps one 297 MB block of shared memory (710 MB on Series X). Our layer used to hold
>    several copies of it on the graphics card and keep them in step by hand every frame. Mode 1 keeps one copy on
>    the card for each piece of that memory instead. [measured: it forms as exactly one block in every run]
> 2. Planes: in the Series S prison, with ray tracing off, the warped planes are gone. 0 of 93 doorway frames show
>    them with mode 1, against 16 of 77 at the same moments without it, on the same build. [measured, one run each]
> 3. Correctness: the prison check passes on the build that carries it (sections-12). [measured]
> 4. Processor: over four paired prison runs, the game uses 0.91 fewer processors (± 0.17). The translation threads
>    spend 17.5 ms less per frame (± 1.4), and the thread that prepares each frame 6.3 ms less (± 0.7). [measured]
> 5. Steadiness: on the two pairs where other programs' load was checked to be equal, frames slower than 35 ms fell
>    by 28 points of share and frames slower than 50 ms by 7 points. The slowest 1 % of frames came about 14 ms
>    sooner. [measured, two pairs, and they agree]
> 6. The timing in lines 4-5 was measured on the build before (sections-11). It finds the block by size;
>    sections-12 finds it by name and picks the same block in the prison. [measured that the block is the same;
>    inferred that the timing carries over]
> 7. Open world: mode 1 itself showed no fault in any run. One stale byte in old-style memory outside the block
>    appeared in 1 of 5 check runs. It came back neither in quiet runs nor in a run under load, and is tied neither to
>    mode 1 nor to today's path. It is carried as a known rare item; open-world picture checks wait for a finer
>    logger. [measured]
> 8. City: mode 1 showed no fault, and the city check counts as passed for mode 1. The check flagged one moment when a
>    FidelityFX buffer outside the block was rewritten just after being handed to the card. Every byte was caught up a
>    moment later, and the same flag has also appeared in a run without mode 1. It is passed to the owners of that
>    check as an item about how they count it. City picture checks are queued. [measured; the lead's decision]
> 9. Series X: today's 600 s benchmark of this build ran clean and found exactly the one 710 MB block. Its
>    correctness check is queued. Ray tracing on has not been checked. [measured, one run]
> 10. To switch it on, on the sections-12 build: `VICTORY_SECTION_CARD=1` and
>     `VICTORY_SECTION_CARD_AT=section+297,section+710`. Whether to switch it on is your decision.

### R5.7 The lead's decisions after R5.5 (about 15:50, 2026-12-01), and what was queued [the lead's decisions; M where marked]

- **The lead's decision: the city told gate is treated as PASSED FOR MODE 1, with a noted open item for the told
  owners.** The lead passes the item to integration.
  - His reasons: the class occurs with mode 1 off too (r34-hot-h1); nothing was ever left different in any
    FidelityFX window (205 of 205 taken by the copy); "still different" above 0 has never appeared on a sections build;
    and the checker by its own words cannot tell whether the one bound submission read those bytes.
  - The item for the told owners: a non-wc let-off fails a window whatever the relook finds. FidelityFX fills an
    800 KiB committed buffer for a later list inside a wide bound range. 3 windows in about 6,000.
- **The preconditions now:**
  - City picture pair: **met**.
  - Series X check: **allowed by the lead**, although the open world carries its rare unattributed item. Today's X
    benchmark of this build ran clean. [M: `lead-bench-x-prison`, sections-12, series-x; complete, exit 0, result
    errors none, left out hook 0, ERROR lines 0, 33.3 ms a frame. Chosen sections `start=0xf8a620000 len=0x1800000
    sections=["0xe2c"] bytes=0x2c600000 reserved` = 710 MiB, exactly one; members 127 / 127 alive, 502 MiB.]
  - Open-world picture pair: **still on hold** (R5.4).
- **Queued by R5 (about 15:50), each through `r4\r4run.ps1` with sections-12; the lead places them with next= lines:**
  - `r3-pic-s-city`: `r4\pic-city.set`, 600 s, bench-saves-city, series-s;
  - `r3-pic-s-city-off`: `r4\pic-city-off.set`, 600 s, bench-saves-city, series-s. It differs from pic-city.set only
    in `VICTORY_SECTION_CARD=0` and the capture folder;
  - `r3-chk12-x-prison`: `r4\chk12-x.set`, 420 s, bench-saves, series-x.
- **How to read them:**
  - Pictures: warm frames only (`th\capwarm.py`); `bands.py` under 0.3 on both arms; any visible difference between
    the arms named, with crops; warped shapes counted in both arms; match frames by subtitle and camera, not by frame
    number.
  - X check: the same report as the S checks (R5.1). Told PASS / FAIL with every FAIL's address, class and last tell;
    THE BUG; one 710 MB section by the census; K2-K4; NOT members; dwords sent by takes.
