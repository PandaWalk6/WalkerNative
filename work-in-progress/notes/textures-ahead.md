# LEAD'S NOTE FOR D2's SUCCESSOR (2026-12-02 22:45; D2 was lost with the session before writing a hand-over)

- Branch `tex-par` 658966a, worktree `candidate-5080-texpar`, build `texpar-1`. Switch `VICTORY_TEX_PASS_PAR` (verify | 1), code in
  `crates/victory-gpu/src/tex_par.rs` (helpers make host textures and same-bytes reads for the walk; `Window::run`, `before_host`, `same`).
- Verify run `td-tp1v-s-city` [M]: 1406 passes widened; compared 42105 plans, 24205 looks, 21239 prints; **DIFFERENT 25, all plans**
  ("host texture plan, first level": helper's (false,0) vs walk's (false,3); (false,3) vs (false,1); ... 0.1-3.7 ms apart). Looks and
  prints 0. [I, lead] the title moved the texture's resident level between the helper's read and the walk: a stale plan.
- OPEN QUESTION to settle from code before any `=1` run: with `=1` the helper really makes the copy (`host_resource`) from its plan.
  Is a copy made with the earlier first level handled by the normal path afterwards (as a copy made one frame earlier would be), or
  does the walk assume the base it computes itself? If not provably handled: in `before_host`, when `today != ahead` and `out.made`,
  withdraw the helper's copy under the `hosted` lock so the walk makes its own (count it), and make verify show 0.
- Not done: the `=1` run, the A/B, the split2 on/off figures, pictures.
# Texture passes off the list that needs them first (engineer D1, 2026-12-02)

Tags: [M] measured (run named), [D] read from code (branch `line` e54ce81), [I] inferred.

## Hand-over (kept current; read this first)

- **Stage 1 done (code read + plan, no run):** section 1 (what runs where), 2 (S1's design corrected), 3 (first cut).
- **First cut = the recheck prints ahead** (`VICTORY_TEX_AHEAD`, default off): the 48 KiB look that every slot
  uploaded or found same gets 5 more times (`RECHECK_FRAMES` 4, 12, 40, 120, 400) is computed by helper threads (and
  the list's own thread) for a chunk of 64 due slots just before the pass walks that chunk; the walk itself is today's,
  in today's order, with today's decisions. Heap pass and early pass only; bakes untouched.
- Branch `tex-ahead` (worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-texahead`): see section 4.
- **2026-12-02 evening, D1 STOPPED after the verify run; waiting for the lead (section 5).** `td-ta1v-s-city`
  (texahead-1, verify + split): gates clean, **0 of 578,792 prints differ**. But its split **[M] shows the first cut
  is the wrong target:** recheck prints cost 3.5 us each and are 2-3 % of the long passes; the long heap passes are
  upload BURSTS (passes over 50 ms: 450 uploads recorded a pass at 61 us = 39 %, "other" 22 %, views and host
  copies 20 %, same-bytes looks 9 %, new prints 4 %, recheck prints 2 %). My count-based choice in section 3 was
  wrong. The on-run `td-ta1on-s-city` was NOT run (expected gain ~0: the pass's own thread made 62 % of the prints in
  its prep); its settings file is ready. Next cut proposed in 5.3; nothing queued, nothing running.

## 1. What runs on the translating thread in the three passes [D]

`draw.rs` `heap_textures` is the same loop for the heap pass (`heap_buffers`, once a frame, in the first list that
binds a view heap for a shader picking by index: in the city the ped skinning list), the early pass
(`early_textures`, the frame's first draw with a view heap, 40 ms / 64 MB) and a bake's pass (with `sync`).

Once a pass: room (and `let_go_idle` x2 only when the card has no room), the queue's upkeep
(`texture_slots_room/remapped/short/views_remade/flip/waiting`), `texture_slots_due` (at most 4,096; bake 65,536).

Per due slot, in order (draw.rs 4279-4672):

| step | what | shared state | where it must be |
|---|---|---|---|
| a. recheck look | `texture_slot_checked` -> `texture::fingerprint(at, len)`: a kernel copy (`copy_mapped`) of the whole span up to 48 KiB, else 3 x 16 KiB, into a thread-local buffer, + digest | none (reads title memory; the slot's (at, len, print) is read under the queue lock) | anywhere, any thread: only its value is used |
| b. mapped look | `mapped_bytes` (by the runtime's views, a table lookup by default; `committed` only when partly mapped) | the views table | cheap; leave |
| c. decisions | object view? room / refused / `admit_texture_pass`; `shows_other` / `late` | slot state, residency | list's thread, in order |
| d. view and host copy | `host.mirror` (the slot's view; a host texture in a block when new) / `prepare_bake_slot`, `host_resource`, `title_written` | descriptor heap, resource table, pool | list's thread, in order (it decides what the list's heap shows) |
| e. same-bytes look | `texture::unchanged`: `made_copy`, `copy.holds` (lock), `read_there` of the WHOLE held span + digest; writes `pagekinds::held` | resource table, the copy's lock, pagekinds | could be ahead, but needs d's resource |
| f. after "same" | show decisions; a NEW print `fingerprint(title_span)` for the recheck chain | slot state | print: anywhere (its value is stored only) |
| g. the upload | `readable` -> `upload_from`: `staging()` (table, or a staging piece / upload buffer made; `GetCopyableFootprints`), `record_upload` (aliasing barrier, state, predication, `CopyTextureRegion` per subresource), `defer_texture` / `defer_host` | staging table, pool, the list | list's thread, in order |
| h. after the upload | `staged`, `unstage`, SPENT (the budget), a NEW print `fingerprint(staged_memory)`, `texture_slot_recheck/done` | slot state, SPENT | slot state + SPENT: list's thread; the print: anywhere |

**No detiling and no staging fill in the heap or early pass:** the staging buffer is filled (detiled) by the list's
`Step::Texture` when the list is SUBMITTED, on the submitting thread ("the lists' steps"). **Bakes differ:** the bake
list is closed and run by `execute_sync_internal` on the translating thread, so its fills AND the wait for the card
run there (S1's 2.1 s "waited for"); that wait must stay before the bake draw is recorded.

**Must stay at that point in that list:** c, d, g, the slot-state writes of f/h, SPENT and the budget checks, and a
bake's synchronous run. **Can be computed ahead:** a (pure), the new prints of f/h (pure, but their (at, len) is known
only after d/g), e (not pure, see 2.3).

## 2. S1's design (the-line.md section 10) checked against the code [D]

1. **Missed look:** every whole upload and every "same" finding takes a NEW 48 KiB print at once (draw.rs 4524 and
   4667) to start its recheck chain: one more print per slot on the list's thread.
2. **Look 2 is not a kernel question any more** (`VICTORY_MAPPED_BY_VIEWS` default on: answered from the runtime's
   view records); not worth moving.
3. **Look 4 is not pure:** `unchanged` reads `copy.holds` under its lock and WRITES `pagekinds::held(serial, asked)`
   (coder K's record); its resource comes from step d (`mirror` / `placed_texture`), so a phase 1 cannot name it
   without repeating d's lookups. That is why it is not the first cut.
4. **"The submission's own check catches a change after the read" does not hold for these textures:** after its
   upload a slot picked by index is `unstage`d (draw.rs 4655): no staging buffer, so no check at submission. An
   untold change after the upload is found ONLY by the recheck chain. So a recheck read earlier than today can miss
   a write landing between the early read and today's read; that texture then waits for the next look (8-280 frames
   later) or, after the 5th look, for a write notice. Not neutral: the window must be short and measured. Here: a
   chunk of 64 slots (answers at most one chunk old) [I: 1-5 ms], against today's pass moment, which already moves
   by tens of ms from frame to frame (which list first needs the pass, LINE_FIRST, scheduling). The verify mode
   counts every such case (section 4).
5. With faster looks the early pass (40 ms budget, hit at 40.2-40.3 ms in `sl-first2-on-s-city` [M]) serves more
   slots and the heap pass fewer: textures land earlier, never later; the same slots, the same frame, one list
   earlier at most.

## 3. The first cut: the recheck prints ahead (a), heap and early passes

Why this one [I, from `bench-sl-first2-on-s-city\stderr.log`'s 5-s lines, ~27 fps]: ~480 uploads/s (~18 a frame)
and ~290 "same" findings/s (~11 a frame); each starts a chain of 5 re-looks, so up to ~140 recheck prints a frame
against ~11 same-bytes looks; uploads average 54 KB (15.8 GB / 304,480), so for most textures a print reads as much
as a same-bytes look. Spikes [I]: a burst of uploads at frame F comes back as 5 waves of re-looks at F+4, +16, +56,
+176, +576. Zero shared state: `fingerprint(at, len)` is a function of title memory only; the walk re-reads the
slot's (at, len) and takes the helper's value only if both match. NOT measured which step is the bulk: the build
carries `VICTORY_TEX_AHEAD_SPLIT=1` (time per step in every pass over 10 ms; S1's "stage 0") for the verify run.

Later cuts, on the lead's word: (2) the new prints of f/h, (3) the same-bytes look (needs d's resource and the
pagekinds record), (4) bakes (their fills and wait on the translating thread).

**What it needs from the other lanes (their code and documents not touched):**
- textures told (`tex-told`): nothing in code. Its tells answer same-bytes looks (e), not these re-looks. If its
  tells ever cover the memory of rechecked textures, the recheck chain could be dropped there: please say so. The
  helpers' reads are today's kernel reads on another thread (no fault, no guard), so its census is unchanged.
- upload hooks (`upload-hooks` / `hv1-free`): nothing in code. If the hooks tell writes into picked textures, the
  recheck chain becomes unneeded for that memory (the strongest fix of this class); please say when that holds.
  H-V1's classes and the slot-restricted look are look e, untouched.

## 4. Build (stage 2) [D]

- Branch `tex-ahead` from `line` e54ce81, worktree `candidate-5080-texahead`; commit **9fe90a6**. Build
  **texahead-1** (diag, `tools\ta\build.sh 1` through safe-build, target `target\texahead`): rc 0, 13 warnings (as
  bench-build), sha256 1f0e25b3...6c607604.
- Code: `crates\victory-gpu\src\tex_ahead.rs` (new) and `draw.rs` `heap_textures` (+46 lines). Off (unset/0): the
  loop is today's (the only change is iterating the due list by reference with its position).
- `VICTORY_TEX_AHEAD=verify|1`, `VICTORY_TEX_AHEAD_THREADS` (3), `VICTORY_TEX_AHEAD_SPLIT=1`. The 5-s line:
  "texture prints ahead (VICTORY_TEX_AHEAD=...), since the start: ..."; the split line: "texture pass split ...";
  the first 40 differing prints: "texture prints ahead (verify): the print made ahead differs from today's".
- Verify compares the print made ahead with the print the walk makes itself for the same slot, (at, len), in the
  same pass: value mismatches, verdict mismatches (helper "same" / today "changed" = a texture that would have been
  late; the other way = uploaded one look early), and a third read (equal to today's: the memory was written between
  the two reads). The staging buffer and the copy's parameters are not touched by this cut (recorded by today's
  code after today's decision), so they are not compared.
- Runs (settings `tools\ta\settings-<label>.txt`: the lead's full bench set + the switch + `VICTORY_TEX_AHEAD_SPLIT=1`
  + crit trace + `VICTORY_CRIT_PIECES=250` + captures 2000..14000 every 2000 + `VICTORY_AB=20,VICTORY_NOOP_PHASE` as
  S1's runs): `td-ta1v-s-city` (verify), then `td-ta1on-s-city` (on).

## 5. Stage 3: the verify run `td-ta1v-s-city` (texahead-1, city, series-s, 600 s) [M]

Settings `tools\ta\settings-td-ta1v-s-city.txt`; complete, exit 0; COLD START (first run of the build folder:
pipelines made in play to +192 s; scene at 20:37:14 UTC); "left out hook" 0, ERROR 0, device removed 0, THE BUG 0,
panics 0. Trace `serial-traces\td-ta1v-s-city.bin` and captures `captures-td-ta1v-s-city` (2000..14000) kept; NOT
analysed with lineattr (not needed for the finding below; heavy job).

### 5.1 Verify
Last counter line (20:48:16): 55,026 chunks (38,941 with fewer than 8 recheck slots, left to the walk), 587,157
prints made ahead (221,291 by the 3 helpers in 21,519 turns = 38 %, 365,866 by the pass's own thread = 62 %);
**578,792 compared, 0 values differ, 0 verdicts differ** (so 0 "helper same / today changed"). Not made yet when the
walk came: 964; slot had no recheck entry at prep but one at the walk: 27,952 (made by the walk, today's way); age of
a taken print 0.25 ms average, 28.3 ms at most.

### 5.2 Where a long pass spends its time (`tools\ta\split.py`, warm part from 20:40:30, passes over 10 ms)
| pass | passes | ms each | uploads recorded | other (decisions, slot state) | views + host copies | same-bytes looks | new prints | recheck prints | prep (verify only) |
|---|---|---|---|---|---|---|---|---|---|
| heap, > 10 ms | 492 | 27.1 | 37.3 % (129 a pass, 78 us each) | 22.0 % | 13.8 % (498, 7.5 us) | 15.2 % (216, 19 us) | 3.2 % (208, 4.2 us) | 2.5 % (190, 3.5 us) | 2.2 % |
| heap, > 50 ms | 67 | 70.6 (max 101.6) | **39.0 % (450 a pass, 61 us each)** | **21.6 %** | **19.7 % (1,446, 9.6 us)** | 9.4 % (628, 10.6 us) | 4.1 % | 2.0 % (426, 3.4 us) | 1.1 % |
| early, > 10 ms | 495 | 22.3 | 38.6 % (93, 93 us) | 21.3 % | 11.6 % | 16.1 % (157, 23 us) | 2.8 % | 2.7 % | 2.9 % |

So the long heap passes are BURSTS of uploads (450 in one pass), each costing ~60-90 us of recording-side work, plus
~1,400 slots' view/host-copy making; not waves of re-looks [M]. Section 3's inference (re-looks dominate by count)
was right about the count and wrong about the cost: a recheck print is 3.5 us (the rechecked textures are small).

### 5.3 What this means, and the proposed next step (lead's word needed)
- The first cut can save at most the recheck prints' 2-3 % of a long pass, minus its prep; in verify the pass's own
  thread made 62 % of the prints itself (helpers at normal priority came late). Expected on-mode gain ~0, so the
  on-run `td-ta1on-s-city` was not spent (settings ready). It is correct (0 mismatches) and harmless off.
- The time is in "uploads recorded" (`readable` -> `upload_from`: `host_copy` (may make the host texture),
  `staging()` (GetCopyableFootprints + a staging piece or an upload buffer made), `VICTORY_PARTIAL_DELTA`'s plan
  (on in the bench set: spans + plan per re-upload), `record_upload` (barriers, state, predication, copies),
  `texdetail::bound` / `LayerStep` (diagnostics), `twin_use`, `ensure_state`), in "views and host copies"
  (`host.mirror`, `host_resource`) and in "other" (the per-slot decisions and slot-state calls, each under the
  queue's lock). Not split further yet.
- Proposed: (a) one more diagnostic-only cut: split "uploads recorded" and "other" into those calls (same switch
  `VICTORY_TEX_AHEAD_SPLIT`, one verify-free run); then (b) the cut would be the part that is creation or reading
  (host texture and staging made ahead for slots that will upload, or the same-bytes looks) and not the recording,
  which must stay in the list in order.

### 5.4 Not verified
- On mode never ran: no pictures of it, no spans of it, no long-frame classes. The verify run's captures were not
  looked at (verify decides as today). No lineattr reading of this run (its spans and classes are not compared with
  S1's and S2's). The split's own cost (a clock read per step) is not measured. Cold-start run (pipelines to +192 s).
