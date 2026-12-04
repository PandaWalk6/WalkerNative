# Picture audit (piccheck), 2026-11-30 night

Tool: `fault-sites\tools\piccheck.py` (Python 3.13 + OpenCV 5.0 + numpy, single-threaded). Reference registry:
`fault-sites\tools\picrefs.json`; thresholds: `fault-sites\tools\piccalib.json`. One command for an engineer:

    python E:\crash\victory-scarlett-5080-runs\fault-sites\tools\piccheck.py --auto <label> --html

(`<label>` = the run label; it reads the save/profile from `bench-<label>`, compares with the registry's pool for
that save/profile, prints OK/LOOK/BAD/COLD per frame with the spots to look at, writes
`captures-<label>.piccheck.html` next to the folder; exit 0/1/2). `piccheck.py A B` compares two folders,
`--self C` runs the single-run checks, `--calibrate --dump F` re-learns thresholds, `--cv F` prints the spread.

## Captures
`captures-<label>\frame-<n>.png`, 8-bit RGB PNG, 960x540 for Series S, 1920x1080 for Series X (halved by the
tool); frames 1..128 are flat loading frames (~1.6 KB), then 256/512/1024 (loading art), 1250-1950 the diner
cutscene (prison) or the deck (open world), 2048-2825 the cell window / deck, 3450-4450 the cell with the
doorway guard, up to 6960 in long runs; `pf-*` runs capture every 10-25 frames in the diner. Save from the copied
save in `bench-<label>\data` (SARC0015 = bench-saves = prison, SARC0000 = bench-saves-mandy = open world),
profile from `result.json` "console" (fallback: label, capture size, date).

## How it scores
Per test frame: the 8 reference frames (any pool run, frame number +-1500) with the most similar 64x36
thumbnail are candidates (timing drift is large: the same frame number is often 200-500 frames apart in
content). Coarse: 16x9 tiles block-matched +-48 px both ways, 1-SSIM(contrast*structure), gradient-orientation
histograms, local brightness; per tile the best-explaining candidate counts. Local: 20x20 cells re-matched
+-6 px, RMS residual relative to the 5x5-cell neighbourhood, taken from candidates whose neighbourhood agrees
(same large-scale layout); this is the mode that sees a missing head. Single-frame: flat black/white/saturated/
magenta tiles, firefly pixels, new long straight lines, black screen edges, frozen duplicates, all counted beyond
what the candidates show. UI text (subtitles, hint boxes, HUD) and letterbox bars are set aside. Scores are
divided by per-frame, per-position thresholds = the largest value seen between good runs (leave-one-out,
+-2 capture slots, dilated) x 1.15. Frame: LOOK >= 1.0, BAD >= 1.6 or a hard defect, or a local blemish over
threshold at the same spot in two captures >= 300 frames apart (persistence). Frames captured while the log's
"(N being made)" was >= 10 are labelled COLD (pipelines compiling), and a run still compiling at a capture from
2048 on is a COLD run (rerun warm before judging).

## Calibration (leave-one-run-out over the pools in picrefs.json)
| pool | good runs / frames | frame score p50 / p90 / p99 / max | frames LOOK | frames BAD | runs with any LOOK |
|---|---|---|---|---|---|
| prison / Series S | 14 / 352 | 0.72 / 1.04 / 1.55 / 3.29 | 12.2 % | 2 (0.6 %) | 14 of 14 |
| open world / Series S | 12 / 252 | 0.68 / 0.99 / 1.78 / 2.16 | 9.9 % | 8 (3 %) | 11 of 12 |
| prison / Series X | 4 / 64 | 0.86 / 1.22 / 1.83 / 2.00 | 23 % | 2 | 4 of 4 |

Persistence (the BAD rule for local blemishes) fired in 1 of 14 prison and 1 of 12 open-world good runs.
Raw local anomaly (before normalising): good-vs-good at the doorway guard's head spot, frames 3450-4450, max 2.60
(91 frames; a guard whose head merely moved); whole-frame max among good frames p50 1.21, p90 2.42, max 7.57.
Headless guard (r33-h1 3450/3950, r33-m3probe1 3450, r34-hot-h1 3450/3950): 2.73-3.63 at the head spot, the
frame's TOP local anomaly in all 5 frames, i.e. 0.9-1.2 x the threshold there.

**Plainly: a single frame is not decisive.** Timing drift makes about 1 good frame in 8-10 exceed its threshold,
so practically every run has some LOOK frame; LOOK means "rank these for a human", not "broken". BAD is the
actionable verdict: it comes from persistence (same blemish in two captures far apart), coarse >= 1.6, or hard
single-frame defects.

## Validation on the known-bad runs (final thresholds)
| case | frames | result |
|---|---|---|
| headless doorway guard, r33-h1-prison | 3450, 3950 | BAD (persistent blemish at x=610 y=210, the head) |
| headless guard, r34-hot-h1-prison | 3450, 3950 | BAD (same spot, persistent) |
| headless guard, bind-t4-on4-prison (ahead in timing) | 2825, 3450 | BAD (same spot, persistent) |
| headless guard, r33-m3probe1-prison (one doorway frame) | 3450 | LOOK only (no second capture of the doorway) |
| skinned-mesh spikes, r15-bisect-a | 2250 / 2750 | missed / LOOK (coarse 1.04) |
| spikes, r15-bisect-b2 | 2250 / 2750 | LOOK (coarse 1.41, scene unlike every reference) / LOOK (1.12) |
| flying quads, mandy-r20-cardcheck | 1650 / 2250 | BAD (coarse 1.76) / LOOK (local 1.01) |
| flying quads, mandy-r18c-bisect-pool-wide | 1650 / 2250 | LOOK (1.56) / missed |
| flying quads, mandy-r18c-bisect-pool-only, mandy-r19-native-check | 1650 | LOOK (1.53, 1.06) |
| cold runs pf-off-1, pf-div-1, pf-lane-1, pf-base-1 | - | COLD (pf-base-1: frames labelled) |

**Can catch:** big structural breakage (spikes, quads, garbage, black/white/magenta blocks) at LOOK or BAD; a
missing head-sized object (~20x25 px at 960x540, high contrast against its background) when it shows in two
captures; COLD runs. **Cannot reliably catch:** a small defect seen in one capture only (it competes with drift:
LOOK at best); anything that also appears in the reference pool (e.g. a long-standing defect such as the diner
eyes: it is in every reference, so it is "normal"); defects smaller than ~10 px or low-contrast (eyes that look
clouded, hair strands); frames where no reference shows the same scene (counted as "scene unlike every
reference", LOOK); Series X open world (one run only; compared cross-profile, informational).

## Audit coverage (partial)

Audited **41 of 174** capture folders, newest first (2026-11-30 00:00 back to 2026-11-29 ~19:00); **133 remain** (all of 11-28 and most of 11-29, incl. the r15 spike runs and the r18c/r19/r20 quad runs, whose key frames were scored separately in the validation table). Resume: `python piccheck.py --audit --html --json E:\crash\victory-scarlett-5080-runs\fault-sites\tools\picaudit.json` (skips folders already in the file). Not reached: bind-s1-ab-mandy.piccheck.html, bind-t4-on7-mandy, bind-s1-off-prison.piccheck.html, r34-tx-off1-mandy, r33-m3probe1-prison.piccheck.html, r33-m3probe1-mandy.piccheck.html, r33-h1-prison.piccheck.html, r33-h1-mandy.piccheck.html, bind-s2c-pic-on-prison.piccheck.html, pool-m-b1.piccheck.html, pool-m-c0.piccheck.html, bind-s2c-pic-off-prison.piccheck.html, bind-t4-off3-prison.piccheck.html, bind-t4-on4-prison.piccheck.html, r33-ab-note-prison.piccheck.html, bind-t4-off3-mandy.piccheck.html, bind-t4-on4-mandy.piccheck.html, bind-t4-bis-scalar-prison.piccheck.html, r34-hot-h1-prison.piccheck.html, bind-t4-bis-compute-prison.piccheck.html, r34-ip-on-prison.piccheck.html, r34-hot-base-prison.piccheck.html, bind-t4-bis-main-prison.piccheck.html, r34-ip-on-mandy.piccheck.html, pf-base-1.piccheck.html, r34-snap-h1-prison.piccheck.html, bind-t4-on7-prison, pf-off-1.piccheck.html, r34-t-off1-prison.piccheck.html, bind-t4-bis-wide-prison.piccheck.html, r34-ip-off-mandy.piccheck.html, pf-base-2.piccheck.html, pf-div-1.piccheck.html, r34-t-on1-prison.piccheck.html, pf-base-3.piccheck.html, pf-lane-1.piccheck.html, r34-snap-base-prison.piccheck.html, bind-s1-pic-prison, r31-rebind-ab-prison, r31-pw1-mandy, r31-pw1-prison, r31-ffx-ab-prison, r31-ffx-ab-mandy, r31-ffx4-prison, r31-probe-prison, r30b-ab-prison, r30b-ab-mandy, r30b-prison-on, prison-r30-submit-tell-on, mandy-r30-submit-tell-on2, r30-verify2-mandy, r30-verify-mandy, mandy-r29-stage1-hold24, mandy-r29-stage1-picture, r28b-on3-mandy, r28b-off-mandy, r28a2-native2-mandy, r28b-on-prison, r28b-verify-mandy, r28b-on2-mandy, r28a-cached-on, mandy-lowdetail-settings, r28b-on1-mandy, r28a-cached-verify2, r28a-verify-mix, r28a-cached-bound, wcip-off-mandy, wcip-verify2-prison, wcip-verify2-mandy, wcip-verify-prison, wcip-verify-mandy, wcip-census-mandy, mandy-r26-wc3-verify, mandy-r25-seriesx-check, sx-strip-final, sx-strip-seriess-wide-on, sx-strip-wide-off, sx-strip-wide-on, prison-r24-seriesx-strip, mandy-r24-port-clean-tail, mandy-r24-clean-verify, mandy-r23-submit-all, prison-r22-candidate-check, mandy-r22-thin-verify, mandy-r21-all-ab, mandy-r20b-cardcheck, mandy-fox-shaderfixes, mandy-r20-send-whole, mandy-r20-cardcheck, mandy-r19-keyclean-on, mandy-thin-cache-ab, mandy-thin-cache-verify, mandy-r19-wide-slabs-hole, mandy-r19-native-check, mandy-r18c-bisect-pool-only, mandy-r18c-bisect-pool-wide, mandy-r18c-bisect-nowc, mandy-r18c-baseline-off, mandy-r18c-native-check, r18c-native-check, r18b-native-check, r18-native-check, r17b-native-check, r17-native-check, r16-native-check, r16-wc2-check, r15-nowc-views-ab, r15-bisect-c2, r15-bisect-b2, r15-bisect-a, r15-native-probe, r15-views-ab, r14-native-ab, r13-slots1-ab, r13-own-ab, r13-wc2-ab, r13-wide-ab, seriess-5080-gameplay-told-wc-ab2, seriess-5080-gameplay-told-wc-ab, seriess-5080-gameplay-told-desc-ab, seriess-5080-gameplay-wide-on-ab2, seriess-5080-gameplay-wide-on-ab, seriess-5080-gameplay-ledger-on-ab2, seriess-5080-gameplay-ledger-on-ab, seriess-5080-gameplay-pool-exact-ab, seriess-5080-gameplay-listbatch-ab, seriess-5080-gameplay-pool-cursor-ab, seriess-5080-gameplay-pool-table-ab, seriess-5080-gameplay-fault-sites, seriess-5080-gameplay-thin-threads-ab, seriess-5080-gameplay-beside-ab, seriess-5080-gameplay-noback-rest-ab, seriess-5080-gameplay-graphics-noback-ab2.

Verdict column: COLD = run still compiling pipelines at a capture from 2048 on (frames captured while >=10 were being made are not judged; later frames are); COLD+LOOK = such a run with judged LOOK/BAD frames too. The tag also caught r33-h1/r33-m3probe1/r34 runs whose compile tail reached 2048-2250: their doorway frames were still judged.

## Every run

Verdict = the worst frame's. "worst" = that frame number; "flagged" = LOOK/BAD frames of all compared; "seen" = my reading of the flagged frames (details in the next section). Sorted by date.

| run | date | save | profile | verdict | worst frame | flagged / frames | seen |
|---|---|---|---|---|---|---|---|
| bind-s1-ab-mandy | 11-29 18:08 | mandy | s | BAD | 6560 | 10 / 43 |  |
| bind-s1-off-prison | 11-29 18:23 | prison | s | COLD+LOOK | 4096 | 2 / 36 |  |
| r32-pic-mandy | 11-29 19:12 | mandy | s | OK | - | 0 / 28 |  |
| r32-pic-prison | 11-29 19:33 | prison | s | OK | - | 0 / 31 |  |
| r33-m3probe1-prison | 11-29 20:37 | prison | s | COLD+LOOK | 3950 | 5 / 31 | REAL: headless guard 3450 (ledger) |
| r33-m3probe1-mandy | 11-29 20:49 | mandy | s | LOOK | 4250 | 2 / 31 |  |
| r33-h1-prison | 11-29 21:13 | prison | s | BAD | 2700 | 6 / 33 | REAL: headless guard (ledger r33) |
| r33-h1-mandy | 11-29 21:19 | mandy | s | COLD+LOOK | 4950 | 3 / 34 |  |
| bind-s2c-pic-on-prison | 11-29 21:32 | prison | s | BAD | 6560 | 9 / 43 |  |
| pool-m-b1 | 11-29 22:38 | mandy | s | BAD | 5700 | 5 / 38 |  |
| pool-m-c0 | 11-29 22:43 | mandy | s | LOOK | 6500 | 8 / 41 |  |
| bind-t4-on3-mandy | 11-29 22:52 | mandy | s | OK | - | 0 / 11 |  |
| bind-t4-on3-prison | 11-29 22:53 | prison | s | OK | - | 0 / 11 |  |
| bind-s2c-pic-off-prison | 11-29 23:01 | prison | s | BAD | 6450 | 11 / 43 |  |
| r33-base1-prison | 11-29 23:08 | prison | s | OK | - | 0 / 35 |  |
| r33-note1-prison | 11-29 23:14 | prison | s | OK | - | 0 / 35 |  |
| bind-t4-off3-prison | 11-29 23:22 | prison | s | COLD+LOOK | 4200 | 13 / 41 |  |
| bind-t4-on4-prison | 11-29 23:30 | prison | s | BAD | 2825 | 5 / 36 | REAL: headless guard 2825/3450 |
| r33-ab-note-prison | 11-29 23:36 | prison | s | BAD | 1950 | 1 / 36 | LOOK: fully white frame 1950 |
| r33-ab-note-mandy | 11-29 23:42 | mandy | s | OK | - | 0 / 34 |  |
| bind-t4-off3-mandy | 11-29 23:50 | mandy | s | BAD | 5950 | 12 / 40 | REAL: same white quad at top edge; rest drift |
| bind-t4-on4-mandy | 11-29 23:58 | mandy | s | BAD | 6450 | 15 / 41 | REAL: stray white quad at top edge 1650/1950 |
| bind-t4-bis-scalar-prison | 11-30 00:10 | prison | s | COLD | 256 | 0 / 14 |  |
| r34-hot-h1-prison | 11-30 00:23 | prison | s | BAD | 2750 | 3 / 32 | REAL: headless guard 3450/3950 |
| bind-t4-bis-compute-prison | 11-30 00:27 | prison | s | COLD+LOOK | 4096 | 1 / 14 |  |
| r34-ip-on-prison | 11-30 00:36 | prison | s | COLD | 3450 | 0 / 29 |  |
| r34-hot-base-prison | 11-30 00:43 | prison | s | BAD | 3450 | 6 / 32 | REAL: headless guard 3450/3950 |
| bind-t4-bis-main-prison | 11-30 00:54 | prison | s | COLD | 512 | 0 / 14 |  |
| r34-ip-on-mandy | 11-30 01:03 | mandy | s | BAD | 4950 | 3 / 35 |  |
| pf-base-1 | 11-30 01:05 | prison | s | COLD | 1650 | 0 / 24 | COLD run |
| r34-snap-h1-prison | 11-30 01:12 | prison | s | BAD | 4200 | 10 / 33 | REAL: headless guard 3450/3950 |
| pf-off-1 | 11-30 01:15 | prison | s | COLD | 1550 | 0 / 24 | COLD run |
| r34-t-off1-prison | 11-30 01:22 | prison | s | BAD | 6960 | 5 / 43 |  |
| bind-t4-bis-wide-prison | 11-30 01:28 | prison | s | COLD+LOOK | 4096 | 1 / 14 |  |
| r34-ip-off-mandy | 11-30 01:49 | mandy | s | BAD | 3950 | 3 / 33 | FP: fireflies on sunlit railings |
| pf-base-2 | 11-30 01:51 | prison | s | LOOK | 2048 | 1 / 24 |  |
| pf-div-1 | 11-30 01:54 | prison | s | COLD | 1640 | 0 / 43 | COLD run |
| r34-t-on1-prison | 11-30 02:01 | prison | s | BAD | 6730 | 11 / 43 | timing: run stuck at the window |
| pf-base-3 | 11-30 02:11 | prison | s | OK | 1730 | 0 / 43 |  |
| pf-lane-1 | 11-30 02:15 | prison | s | COLD | 1720 | 0 / 43 | COLD run |
| r34-snap-base-prison | 11-30 02:22 | prison | s | COLD+LOOK | 4450 | 8 / 34 | REAL: headless guard 3950 |

## Every LOOK / BAD, looked at by eye

- **bind-s1-ab-mandy** (BAD, mandy/s; flagged: 1650 BAD, 1750 LOOK, 1850 LOOK, 1950 BAD, 3450 LOOK, 6450 LOOK, 6500 LOOK, 6560 BAD, 6730 BAD, 6960 BAD): (not yet looked at)
- **r33-h1-prison** (BAD, prison/s; flagged: 2700 BAD, 2825 LOOK, 3450 BAD, 3950 BAD, 4096 LOOK, 4200 LOOK): headless doorway guard at 3450/3950 (ledger section 33, confirmed by eye). Tool: BAD (persistent).
- **bind-s2c-pic-on-prison** (BAD, prison/s; flagged: 1750 LOOK, 5450 LOOK, 5700 LOOK, 5950 LOOK, 6450 BAD, 6500 BAD, 6560 BAD, 6730 LOOK, 6960 BAD): (not yet looked at)
- **pool-m-b1** (BAD, mandy/s; flagged: 4200 LOOK, 4250 LOOK, 4450 LOOK, 4750 LOOK, 5700 BAD): (not yet looked at)
- **bind-s2c-pic-off-prison** (BAD, prison/s; flagged: 2250 LOOK, 2750 LOOK, 5450 LOOK, 5700 LOOK, 5950 LOOK, 6200 LOOK, 6450 BAD, 6500 BAD, 6560 BAD, 6730 LOOK, 6960 BAD): (not yet looked at)
- **bind-t4-on4-prison** (BAD, prison/s; flagged: 2700 LOOK, 2825 BAD, 3450 BAD, 4096 LOOK, 4200 LOOK): seen: this run is ~600 frames ahead; at 2825 and 3450 the doorway guard has no head (bind-t4-bis-wide-prison, the corrected build, is fine at the same frames). Tool: BAD, persistent at x=610 y=210. 2048/2250 were captured while 150-260 pipelines were being made (labelled COLD).
- **r33-ab-note-prison** (BAD, prison/s; flagged: 1950 BAD): 1950 is a completely white frame where other runs show the PROLOGUE title card over the window; probably the title's fade captured at another moment, possibly a flash - worth one look by an engineer.
- **bind-t4-off3-mandy** (BAD, mandy/s; flagged: 1850 LOOK, 1950 BAD, 2750 LOOK, 2825 LOOK, 3450 LOOK, 4150 LOOK, 4950 BAD, 5200 BAD, 5450 BAD, 5950 BAD, 6450 BAD, 6500 BAD): the same persistent blemish at x=370 y=10 (1650/1950) as bind-t4-on4-mandy, so it belongs to the bind branch build, not to BIND_NATIVE=2. 5450 (coarse 1.84, '10 long straight lines'): seen, the character faces the house wall/glass door, a moment no reference run captured; the lines are planks and the door frame - drift, not a defect.
- **bind-t4-on4-mandy** (BAD, mandy/s; flagged: 1650 BAD, 1750 LOOK, 1850 LOOK, 1950 BAD, 3950 LOOK, 4250 LOOK, 4950 LOOK, 5200 LOOK, 5450 LOOK, 5700 LOOK, 5950 LOOK, 6200 LOOK, 6450 BAD, 6500 BAD, 6560 LOOK): seen: a small flat white rectangle (~20x15 px) on the house wall at the top screen edge (x~370, y 0-15) at 1650 and 1950, absent from r31-pw1-mandy; persistent -> BAD. 6450/6500 coarse 1.6: scenes no reference shows (drift), not looked at in detail.
- **r34-hot-h1-prison** (BAD, prison/s; flagged: 2750 BAD, 3450 BAD, 3950 BAD): seen: headless guard at 3450 and 3950 (VICTORY_TOLD_WC2_NOTE + LIVE_WINDOWS again). Tool: BAD (persistent, x=610 y=210); its early frames are labelled COLD (pipelines being made) and 2750 coarse 1.93 is the cell window at a different moment (drift).
- **r34-hot-base-prison** (BAD, prison/s; flagged: 2700 LOOK, 2825 LOOK, 3450 BAD, 3950 BAD, 4096 LOOK, 4200 LOOK): seen: the doorway guard has NO HEAD (collar, eye dots only) at 3450 and 3950, exactly round 33's defect, although this is a 'base' run of build r34-engineer-h2. Tool: BAD by persistence at x=610 y=210.
- **r34-ip-on-mandy** (BAD, mandy/s; flagged: 3450 LOOK, 4950 BAD, 5450 LOOK): (not yet looked at)
- **r34-snap-h1-prison** (BAD, prison/s; flagged: 2250 LOOK, 2700 LOOK, 2750 LOOK, 2825 LOOK, 3450 BAD, 3950 BAD, 4096 LOOK, 4150 LOOK, 4200 BAD, 4950 LOOK): seen: headless doorway guard at 3450 and 3950 (build r34-engineer-h4). Tool: BAD, persistent blemish at x=590 y=210.
- **r34-t-off1-prison** (BAD, prison/s; flagged: 6450 LOOK, 6500 LOOK, 6560 LOOK, 6730 LOOK, 6960 BAD): (not yet looked at)
- **r34-ip-off-mandy** (BAD, mandy/s; flagged: 3450 LOOK, 3950 BAD, 4096 LOOK): 3950 flagged for 771 firefly pixels: seen, an aerial view of the deck, sharp sunlit railings and foliage; nothing wrong (false positive of the firefly count in a sharper shot).
- **r34-t-on1-prison** (BAD, prison/s; flagged: 2048 LOOK, 2250 LOOK, 2700 LOOK, 2825 LOOK, 4750 LOOK, 5950 LOOK, 6450 LOOK, 6500 LOOK, 6560 LOOK, 6730 BAD, 6960 LOOK): seen (doorway crop): at 3450/3950 the run still shows the cell window (the scripted walk never happened at this speed); 6730 coarse 1.67 is a scene the references do not have. Timing, not a picture defect.
- **bind-s1-off-prison** (COLD+LOOK, prison/s; flagged: 4096 LOOK, 4750 LOOK): (not yet looked at)
- **r33-m3probe1-prison** (COLD+LOOK, prison/s; flagged: 2250 LOOK, 3450 LOOK, 3950 LOOK, 4096 LOOK, 4200 LOOK): headless guard at 3450 (seen); 3950 is already the guard's close-up, so only one doorway capture: LOOK level only.
- **r33-m3probe1-mandy** (LOOK, mandy/s; flagged: 4250 LOOK, 4450 LOOK): (not yet looked at)
- **r33-h1-mandy** (COLD+LOOK, mandy/s; flagged: 2700 LOOK, 4096 LOOK, 4950 LOOK): (not yet looked at)
- **pool-m-c0** (LOOK, mandy/s; flagged: 1550 LOOK, 1650 LOOK, 1750 LOOK, 1850 LOOK, 4950 LOOK, 6450 LOOK, 6500 LOOK, 6560 LOOK): (not yet looked at)
- **bind-t4-off3-prison** (COLD+LOOK, prison/s; flagged: 2700 LOOK, 2750 LOOK, 4150 LOOK, 4200 LOOK, 4950 LOOK, 5200 LOOK, 5450 LOOK, 5700 LOOK, 5950 LOOK, 6200 LOOK, 6450 LOOK, 6500 LOOK, 6560 LOOK): (not yet looked at)
- **bind-t4-bis-scalar-prison** (COLD, prison/s; flagged: ): (not yet looked at)
- **bind-t4-bis-compute-prison** (COLD+LOOK, prison/s; flagged: 4096 LOOK): (not yet looked at)
- **r34-ip-on-prison** (COLD, prison/s; flagged: ): (not yet looked at)
- **bind-t4-bis-main-prison** (COLD, prison/s; flagged: ): (not yet looked at)
- **pf-base-1** (COLD, prison/s; flagged: ): COLD.
- **pf-off-1** (COLD, prison/s; flagged: ): first run after a translator change: pipelines still being made at every diner capture and at 2048; labelled COLD, not judged.
- **bind-t4-bis-wide-prison** (COLD+LOOK, prison/s; flagged: 4096 LOOK): (not yet looked at)
- **pf-base-2** (LOOK, prison/s; flagged: 2048 LOOK): (not yet looked at)
- **pf-div-1** (COLD, prison/s; flagged: ): COLD (76 pipelines being made at 2048).
- **pf-lane-1** (COLD, prison/s; flagged: ): COLD (40 being made at 2048).
- **r34-snap-base-prison** (COLD+LOOK, prison/s; flagged: 2250 LOOK, 2700 LOOK, 2750 LOOK, 3950 LOOK, 4096 LOOK, 4150 LOOK, 4200 LOOK, 4450 LOOK): seen: 3450 has the door still closed (timing), 3950 shows the guard WITHOUT a head (build r34-engineer-h5 'base'). Tool: COLD run (pipelines still being made at 2048) with LOOK frames 3950-4450 (local 1.1-1.4 at the doorway); one doorway frame with the defect did not reach persistence.

