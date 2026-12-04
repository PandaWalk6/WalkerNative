# BCPack decoder: the two bugs VIcious/CheeseMeese report (engineer K3, 2026-11-30)

**State:** 23:08 reboot: analysis only. 23:20-23:50: the both-ways check written (`VICTORY_BCPACK_CHECK`, both
readings side by side in `bcpack.rs`, default decode unchanged), waiting for a compile slot; then build `planes-8` and
the runs that carry the check (open world on Series X with the water runs, prison on Series S with the paced run).

## Sources
- Ours: `candidate-5080-planes\crates\victory-formats\src\bcpack.rs` (1719 lines; same file as main).
- Theirs (untrusted data, read with git only): `vicious-study\repo` = github.com/BvtterFvcker/VIcious-Scarlett.
  The fixes arrive squashed in **9ab241d** ("11-28: faster, cleaner picture, fewer start-up drops"; behind a
  `fixes()` switch there) and are unconditional in **9b48222** (v1.0). No separate CheeseMeese commit exists in
  that history; "cheese-6" is only named in comments.
  - Bug 1 site: theirs 9b48222 `bcpack.rs:221-232`, ours `:225-230`.
  - Bug 2 site: theirs 9b48222 `bcpack.rs:600-606` (and the fast loop), ours `:436-437`.
  - Their test `bc7_dictionary_indices_line_up_cheese6` (9b48222 `:1648-1661`).

## Bug 1, "the dictionary anchor index": REAL. The title's streams say the other fork is right; my table argument (below) was wrong

**Result on the title's data (measured, `pl-wat-base-1`, Series X open world, every BCPack request up to frame 1950):**
5,242 requests (4,782 BC1, 337 BC7, 119 BC5, 2 BC3, 2 BC6H), 37.6 M blocks, 2.62 M of them BC7.

| reading | requests differing from the old decode | blocks differing | BC7 dictionary-referenced blocks with an invalid anchor | other BC7 blocks with an invalid anchor | input taken to the last byte |
|---|---|---|---|---|---|
| old (dictionary from the 2nd u16) | - | - | **2,578 of 11,393** | **382,201 of 2,610,815** | 5,242 of 5,242 |
| old + finished lanes stop | 0 | 0 | 2,578 | 382,201 | 5,242 |
| dictionary from the 1st u16 (VIcious) | **337 (every BC7 request)** | **1,907,131 (73 % of the BC7 blocks)** | **0** | **0** | 5,242 |
| both (VIcious v1.0) | 337 | 1,907,131 | 0 | 0 | 5,242 |

- Why the anchor test decides it: BCPack is lossless, so a right decode gives back the valid BC7 blocks the title
  packed, and no valid BC7 block has an anchor index with its top bit set (the anchor is stored one bit short; our
  packer drops that bit). Read from the first u16, none of 2.62 M blocks has one; read the old way 22.6 % of the
  dictionary-referenced blocks do, and the error spreads through the history references to 14.6 % of all others.
- So the old decoder put 73 % of the BC7 blocks of this load together with wrong index fields (right endpoint colours,
  texels in the wrong places, anchors truncated): every BC7 texture the title streams was damaged (inferred:
  visibility depends on the texture; BC7 holds the high-quality colour and mask textures).
- **What was wrong in my table argument:** the first u16 equals the index width (4) in 254 of 255 entries; that is a
  coincidence of the dictionary (its anchor index is 4 in 253 entries), not a repeated width field. The "row
  breaks" statistic was not evidence of pixel order. The other fork's claim stands; their evidence (a match against
  the SDK codec, not shown) is now backed by ours.

### The table argument as first written (superseded)
The BC7 dictionary's index part is 66 bytes per entry: 2 width bytes, then 32 x i16. Ours: the first i16 is
"unused, the widths again", then 16 indices of set 0 and 15 of set 1. Theirs: 16 + 16 indices, the first i16 being
pixel 0 (the anchor).

What the 255 entries hold (`fault-sites\tools\k3\bc7dict.py`, `bc7lag.py` on `bcpack-tables.bin`):
- widths: (4, 0) in 254 entries, (3, 0) in one. Indices are signed 4-bit (-8..7), as `add_index` expects.
- i16 #0 equals the widths (4, or 3 for the (3,0) entry) in **254 of 255** entries (2 in entry 0).
- i16 #1..#16 vary (-6..6); i16 #17..#31 are **zero in every entry**; i16 #16 is non-zero in 233.
- **Spatial test (decisive on the table itself):** in a 4x4 block in raster order, pixels 3|4, 7|8, 11|12 are
  not neighbours, so their index differences are larger than those of horizontal neighbours. Mean |difference| of
  consecutive i16s over the 254 entries: the peaks are at **#4|#5 3.39, #8|#9 3.43, #12|#13 3.23** (other
  in-row pairs 2.5-2.9). Those are the row breaks if pixel p = i16 #(p+1) (ours). Under their reading the row
  breaks would be #3|#4, #7|#8, #11|#12, which are the **lowest** values (2.51, 2.54, 2.54).
  Example, entry 86 read our way: column 0 = 4,4,4,3 and every other pixel -3..-6 (a clean vertical edge).
- Under their reading: pixel 0 (the anchor) would be exactly 4 in 253 of 255 entries while the other 15 pixels
  vary, set 1 (0 bits) would hold one non-zero value in 233 entries and zeros after it. Under ours: the 16
  pixels of set 0 are one coherent 4x4 image, set 1 is all zero (as 0 bits says), and the leading u16 is a
  repeated width field.
- Their test does not discriminate: our `bc7_dictionary_indices_line_up` (same check) passes on our reading too
  (pixel 0 = i16 #1, values 1..6, all valid anchors).
- **Inferred verdict so far: bug 1 is not a bug in our tree; their change would shift every dictionary-referenced
  BC7 block by one pixel.** Their only evidence is a claim ("checked against the console SDK's codec", "matches his
  decoder on 24,000 streams": the latter compares two copies of the same reading).
- **Not yet done (needs real streams, i.e. a run):** the anchor test on the title's data: for BC7 blocks whose
  index reference is a dictionary entry, the decoded anchor indices (pixel 0, and the partition anchors) must have
  the top bit clear under the right reading (the packed original was valid BC7) and break about half the time
  under the wrong one. Planned as a diagnostics counter in `dstorage.rs` (decode each BCPack request both ways,
  count differing blocks and invalid anchors per reading), on one prison and one open-world run.

## Bug 2, "finished lanes steal input": makes no difference on the title's streams (measured); not ported
On all 5,242 requests the two lane rules decode the same blocks and every rule takes the input to its last byte: a
finished lane that asks past the end gets nothing, and in these streams no lane finishes while another still needs a
byte. Synthetic streams written for the stopping rule can come out wrong under ours (test
`finished_lanes_rules_differ_on_a_stream_without_filler`), but the title's do not. Kept selectable
(`VICTORY_BCPACK_READING=lanes-stop`), not the default: nothing in the data asks for it.

### Format reasoning as first written
- Ours (`lanes`, `:436-443`): on the last symbol position, a lane that has delivered its last symbol and whose
  fragment ended asks for the next header byte and gets the next stream byte. Bytes are dealt by a fixed
  schedule, so a byte taken by a finished lane is a byte another lane still decoding the last block needed.
- Our own test helper (`stream`, `:1244-1272`) has to append a 4-byte filler fragment `[0,1,0,0]` to every lane
  so that finished lanes park; an encoder of real streams has no reason to emit such fillers. If real streams have
  none, ours deals the tail bytes to the wrong lanes: the last block(s) come out wrong, or the stream runs out
  ("ends early") unless the source has padding to steal from.
- No `BCPack` / `request failed` lines in recent bench logs (`bench-pl-cb-off-2` and 60 others), so ours does not
  fail on the title's data at `info`; a silently wrong last block is not excluded. The same diagnostics counter
  (decode both ways, count differing blocks) answers it on real data.

## Code (branch `planes`, local)
- **d90afc4** "BCPack (K3): both readings ... side by side, and a check of them on the title's streams":
  - `bcpack::Reading { dictionary_from_first, finished_lanes_stop }`, `Reading::ALL`, `decode_reading`, `Seen`
    (input bytes taken; BC7 blocks with a dictionary index reference and those of them with an anchor index whose top
    bit is set, and the same for the other blocks as the control), `try_readings` (every reading against the output
    the title got). `Tables::bc7_first` is the other fork's dictionary reading. `decode` = ours unless
    `VICTORY_BCPACK_READING=dict-first,lanes-stop` asks otherwise. Default decode unchanged.
  - `victory-hle` `dstorage.rs`: `VICTORY_BCPACK_CHECK=<requests>[@<frame>]`: each BCPack request decoded again in all
    four readings and compared; totals per reading every 200 requests or 5 s (`BCPack check (VICTORY_BCPACK_CHECK)`),
    the first 12 disagreeing requests one by one (`the readings disagree on a request`). Reader:
    `fault-sites\tools\k3\bcread.py <label>`.
  - Tests (all pass; `cargo test -p victory-formats bcpack`: 15 passed, 2 ignored):
    `bc7_dictionary_readings_are_one_slot_apart`; **`bc7_dictionary_is_a_width_field_then_a_raster_block`** (the table
    argument above as a test: 254 width fields, set 1 all zero our way and non-zero in >200 entries their way; mean
    |difference| across row breaks > 1.15 x within rows our way, < within rows their way);
    `finished_lanes_rules_differ_on_a_stream_without_filler` (streams written for stopping lanes, 3 layouts x 1-60
    blocks: the stop rule decodes all; ours decodes most of them right too, since a finished lane that asks past the
    end gets nothing, but not all); `try_readings_tells_the_rules_apart`.
- **ecd9aa0** "BCPack (K3): the BC7 dictionary's indices read from the first u16 after the widths (port of
  VIcious-Scarlett 9ab241d / 9b48222, after CheeseMeese's cheese-6)": `Reading::process` defaults to the dictionary from
  the first u16 (`VICTORY_BCPACK_READING=dict-second`: the old decode; `lanes-stop`: the other lane rule, not default).
  Test `a_bc7_block_packed_against_the_dictionary_decodes_to_itself` (a valid mode-6 block packed against dictionary
  entries 5, 86, 120: decodes to itself with the new reading, to another block with the old one: fails before, passes
  after); `bc7_dictionary_indices_line_up` on the new reading (as VIcious's `_cheese6` test); the table-structure test
  that argued for the old reading removed. `cargo test -p victory-formats bcpack`: 15 passed, 2 ignored.
  Built as `planes-10`. (First committed as 9036544 with CRLF line endings by mistake; amended to LF.)
- **For main:** d90afc4 + ecd9aa0, in that order. They touch only `crates/victory-formats/src/bcpack.rs` and
  `crates/victory-hle/src/modules/dstorage.rs`, both identical on main d80c261 and on planes' base, so they apply as
  they are.
- d90afc4 built into `planes-8` (with 3a0d2e9 and 133c838, the water changes, both off by default).

## Runs carrying the check
`VICTORY_BCPACK_CHECK=1000000@1950` in the four water runs (Series X, open world, `pl-wat-base-1`, `-un-1`, `-aw-1`,
`-both-1`; queued 23:52-23:58, moved up by the lead). Prison (Series S) planned with the paced plane run.

## Pictures (queued, not yet read at hand-back)
`pl-bcx-old-1` (`VICTORY_BCPACK_READING=dict-second`) and `pl-bcx-new-1` (fixed reading), planes-10, Series X prison,
1920x1080, identical otherwise; captures 1650-1850 every 10th (the woman's face at 1750), 2250, 2825, 3450, 3950, 4250,
5450-6450. Read: `python fault-sites\tools\k3\sidebyside.py <out> 600,150,1300,700 1700-1800/10 pl-bcx-old-1 pl-bcx-new-1`
(the face), and the same with a full-frame box `0,0,1920,1080` over 2250,2825,3450,3950,4250 for textures in general
(save crops under `fault-sites\user-reports\bcpack\`). Expected (inferred): BC7 textures sharper/cleaner in new. The
face speckle is multicoloured per pixel, which shuffled BC7 indices alone would not make (they keep each block's
endpoint colours), so it may well survive the fix: then it is the bake/upload class (K's `VICTORY_UPLOAD_AFTER_COPY`,
on by default in planes-10).

## Next (after the reboot)
1. Diagnostics counter (`VICTORY_BCPACK_CHECK=1`, diagnostics builds): per request decode both readings x both
   lane rules; count requests/blocks that differ and BC7 dictionary-referenced blocks with invalid anchors per
   reading. One picture run each on prison and open world (queue `pl-bcchk-*`).
2. Port only what the counter shows to be right; unit tests that fail before and pass after (bug 2: a stream
   without filler fragments; bug 1: only if the anchor counter overturns the table analysis).
3. Series X prison frame 1750 (face speckle) before/after, if anything changes.

## K4 (2026-12-01)
- Not read yet: `pl-bcx-old-1` and `pl-bcx-new-1` (planes-10, Series X prison, 1920x1080) are still waiting; the
  lead moved them for the merge verdict. Reading as K3 planned it: the face with `python
  fault-sites\tools\k3\sidebyside.py fault-sites\user-reports\bcpack\face 600,150,1300,700 1700-1800/10 pl-bcx-old-1
  pl-bcx-new-1`, full frames over 2250,2825,3450,3950,4250 with box `0,0,1920,1080`. To find where the two differ
  most: `python fault-sites\tools\k4\framediff.py pl-bcx-old-1 pl-bcx-new-1 0,0,1920,1080` (mean |difference| per
  frame and the share of pixels differing by more than 40). The merge verdict needs: which textures change, whether
  anything is worse anywhere, warm frames only.
- Related: `pl-wat-dec-1` (open world, planes-10, fixed decoder, no water switch) tests whether the old BC7 reading
  was behind the water's dark tiles too (`water-shoreline.md`, K4).

## K5 (2026-12-01)
- `pl-bcx-old-1` ran 08:28-08:37: complete, exit 0, 17.85 fps, Series X 1920x1080, planes-10,
  `VICTORY_BCPACK_READING=dict-second`, "left out hook" 0, every capture from 4000 warm. **Its captures are 4000-6900
  every 10th** (k3run's default; K3's `-Frames` list did not reach the run), so the face at 1650-1850 is not in it.
  `pl-bcx-new-1` (waiting) has the same 291 frames, so the pair is comparable. The lead: verdict on 4000-6900 (framediff
  + crops); if clear, merge d90afc4 + ecd9aa0 and look at the face in any later prison run on a fixed build; if
  ambiguous, a short 1650-1850 pair. Not read yet at K5's hand-back (new-1 had not run).

## K6 (2026-12-01): `pl-bcx-old-1` against `pl-bcx-new-1` read (10:40): no texture changes; nothing worse
- **Runs (measured):** both complete, 17.9 fps each, Series X 1920x1080, 305 captures each, "left out hook" 0, no
  panic, every capture from 4000 warm (`th\capwarm.py`: 293 of 293 each). env.txt differs in one line:
  `VICTORY_BCPACK_READING=dict-second` (old) against empty (new = the fixed reading). No decoded-texture cache in
  `cache-async-study` (images, pipelines, shaders only), so each run decoded textures.rpf itself.
- **The frames do not line up by number:** the replay drifts between runs (old 5000 is the corridor walk, new 5000 the
  guard close-up; by picture old 4910-5010 = new 5070-5160, offset +160; in the mess hall 5800-6400 the player stops at
  a different spot in each run). So `k4\framediff.py` (same frame numbers) measures drift, not textures. Instead, compared
  by picture (`tools\k6\`): `pairdiff.py` (match by thumbnail), `medmap.py` (per-pixel median over a still shot, moving
  people removed), `regmap.py` (each 128 px tile re-aimed before differencing).
- **Dormitory doorway shot 4000-4800 (82 captures each, still camera):** medians differ by 10.7 % of pixels > 40 before
  re-aiming (the camera sits about 23 px apart); **after re-aiming 1.55 % > 40 against 0.42 % between the old run's own
  even and odd captures**, and the excess is all on the player's hair and jumpsuit and the guard (people who moved). Walls,
  floor, beds, door, ceiling: no difference (`user-reports\bcpack\k6-dorm-median-diff-reaimed.png`, crops
  `k6-dorm-median-crops.png`).
- **Corridor walk, the six closest pairs (old 4910-5010 against new 5070-5160):** after re-aiming 0.43-1.71 % > 40
  (adjacent captures within one run differ by 8.4 %), on the characters' edges and pose; wall, floor, door and jumpsuit
  textures the same at full size (`k6-corridor-old5000-new5160.png`, `k6-corridor-old4920-new5080-reaimed.png`).
- **Mess hall 5800-6400:** not comparable (camera in different places, `k6-messhall-medians-not-comparable.png`).
- **Verdict (measured on these frames):** the fixed reading changes no texture that can be seen in the prison frames
  4000-6900 that match between runs, and makes nothing worse (no block garbage, no colour change, no missing texture in
  either run). Not known: whether these prison textures carry dictionary-referenced BC7 blocks at all (no
  `VICTORY_BCPACK_CHECK` in this pair); the face at 1750 (K3's speckle) is not in these captures. The picture side
  neither blocks nor proves the merge; the case for d90afc4 + ecd9aa0 rests on K3's unit tests and the stream check.
- **Also measured (10:50):** fine detail (Laplacian energy per 128 px tile) is the same in both runs: old/new 0.99 on
  the dormitory medians, 0.98-1.00 on corridor pairs, no tile beyond 0.8-1.25 except 5 of 70 in the dormitory (people).
  So the old reading's damage is not visible in these frames either: this pair shows the fix breaks nothing, not that
  it repairs something visible. Both runs used planes-10 (`k3-queued-runs.txt` lines 6-7), whose victory.exe carries
  the `VICTORY_BCPACK_READING` / `dict-second` switch. (inferred: the textures on screen here are mostly not BC7 from
  BCPack; the open-world load was 4,782 BC1 requests against 337 BC7.)
- **Lead (10:45): d90afc4 + ecd9aa0 merged to main as 7fe2bfc + 4b02ce6** on K3's anchor count and the round-trip test.
  No 1650-1850 face pair: if the face speckle shows in a later prison run on a fixed build, look then.
  `pl-wat-dec-1` doubles as the open-world picture check of the decoder (BC7 textures against `pl-wat-base-1`).
- **pl-wat-dec-1 (16:45, K6):** fixed reading confirmed in its log (0 blocks differ from the VIcious reading; base
  1,907,131); no warm view pair with pl-wat-base-1, so no picture evidence of texture changes either way; the water's
  dark tiles remain (`water-shoreline.md`, K6).
