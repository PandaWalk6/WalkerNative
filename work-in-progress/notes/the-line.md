# The line: slow translations of single lists, and everything queuing behind the one submit thread (engineer S1)

Tags: [M] measured (run named), [D] read from code, [I] inferred.

## Hand-over S2 (kept current; read this first) - 2026-12-02 09:00

- **S2 ran A (2026-12-02, build line-2 = e54ce81, no new build):** `sl-first-on-s-city` (traced, checks, captures),
  pair 1 `sl-pair1-off/on-s-city`; then `sl-first2-on-s-city` (LINE_FIRST + METER_THREAD, trace + CRIT_PIECES +
  captures, NO told/card checks) queued 08:57. Results: section 12.
- **Pair 1 INVALID** for whole-run figures [M, `up\warmwin.py --to 700`]: off arm made pipelines in play to +68 s
  (sum 2,294), on arm 56 at +21 s. No whole-run figures taken from it (lead's rule).
- **The traced on-run is confounded [M]:** its told + card checks cost ~17 ms a frame on the submitting thread
  (card 14.7, told 2.6), so the line almost never waits (LINE_FIRST wants 0.11 a frame there against 15.4 a frame
  in the untraced `sl-pair1-on-s-city`). Its "queued 0.0/0.1/0.1 ms" does NOT show LINE_FIRST's effect. Lesson: never
  put the told/card checks in the run that measures the line's waits.
- **`sl-first2-on-s-city` read (section 12) [M]:** queued wait 4.1 / 4.8 / 8.5 -> 0.8 / 1.4 / 4.6 ms a frame (35-50 /
  50-100 / > 100): fell 65-80 %, under 1 ms only in 35-50. The wait moved to "translating, on a processor" (3.4 / 7.8
  / 23.1 -> 9.2 / 14.0 / 39.7): the big list on one thread is now the line's main wait. F: meter stage > 5 ms in 0 warm
  frames (was 68 at 37.5 ms). Captures: no new defect; the road's blocky dark patches are in the off reference too.
- **Not ready for integrate (S2's view):** no valid whole-run pair yet; > 100 class keeps 4.6 ms queued; the told/card
  checks never saw LINE_FIRST acting at its real rate; open world not run. Next (lead's call): re-run pair 1 until
  both arms are warm by +20 s (warmwin), then pairs 2-3; a correctness run needs a check that does not slow the line.

## Hand-over S1 - 2026-12-01 23:24, before the owner's PC restart (superseded by the above)

- **Lead's go-ahead (evening):** A = `VICTORY_LINE_FIRST` (build, then gates and pairs as below); F = the meter off the
  submitting thread; D = DESIGN ONLY (section 10, written, report it to the lead before building); B waits for native
  binding. Use `tools\sl\slqueue.ps1` for every build/analysis until the lead says safe-build is fixed.
- **Built and committed (branch `line`, worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-line`, clean):**
  ebc5fc9 diagnostic `VICTORY_CRIT_PIECES` (build `line-1`); **e54ce81 `VICTORY_LINE_FIRST` = build `line-2` FINISHED**
  (23:11, sha256 8e65b61d...e975e3, 13 warnings as bench-build) and its unit test PASSED
  (`list::thin::tests::wanted_recordings_go_to_the_front_in_order`, `tools\sl\test-2.log`). Design and code: sections 7, 11.
- **F needs no code:** `VICTORY_METER_THREAD=1` (existing, never run in a bench env) moves the 5-s meter lines = the
  37.5 ms stalls (68 frames a run; section 11). Measure it in the traced on-run (below).
- **Nothing is queued, nothing ran of A.** At 23:22 I withdrew (stopped my own waiting run.ps1 and samplers, none had
  started) `sl-first-on-s-city`, `sl-pair1-off-s-city`, `sl-pair1-on-s-city`; `sl-pieces-s-ow` was withdrawn at 23:05.
- **Next, in order (exact):**
  1. Queue all three A runs (traced on-run, then pair 1 off/on) with machine samplers:
     `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl\queue-first.ps1`
     (it checks that `tools\sl\safe-build-2.txt` says the line-2 job ended with exit code 0, then queues
     `run.ps1 <label> 600 "<settings>" -Build line-2 -Saves bench-saves-city -ConsoleProfile series-s` for
     `sl-first-on-s-city` (`tools\sl\settings-sl-first-on-s-city.txt`: full config + VICTORY_LINE_FIRST=1 +
     VICTORY_METER_THREAD=1 + crit trace + VICTORY_CRIT_PIECES=250 + told and card checks + captures 2000..14000 every
     2000 + VICTORY_AB=20,VICTORY_NOOP_PHASE), `sl-pair1-off-s-city` (`settings-sl-pair-off.txt`: full config +
     VICTORY_AB=20,VICTORY_NOOP_PHASE) and `sl-pair1-on-s-city` (`settings-sl-pair-on.txt`: + VICTORY_LINE_FIRST=1),
     each with `th\machine.ps1 -Label <label> -Every 60`).
  2. Read `sl-first-on-s-city`: stderr gates (left out hook 0, ERROR 0, THE BUG 0, told "stale ranges 0"); the
     "the line's lists first" counter line; then the analysis through slqueue:
     `powershell -File ...\tools\sl\slqueue.ps1 -Who "engineer S1" -Job "& 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl\attr.ps1' sl-first-on-s-city; exit `$LASTEXITCODE"`
     (output `tools\sl\attr-sl-first-on-s-city.txt`, UTF-16). PASS for A: "queued for a translating thread" under 1 ms a
     frame in the 50-100 and >100 classes (before: 4.8 / 8.5). F: "the frame meter" stage in the ~68 spike frames
     ~0.3 ms (before 37.5). Captures `captures-sl-first-on-s-city` vs `captures-up-census2-s-city` (same build family,
     A off) at full size, matched by what is on screen. If a gate fails: stop the two pair waiters before they start.
  3. Pair 1: `python -I tools\stability.py sl-pair1-off-s-city sl-pair1-on-s-city --skip <warm s>` on the warm stretch
     (warm = after the last frame line with more than 5 pipelines being made) and machine files equal within 0.3
     processor. Tell the lead pair 1's numbers; pairs 2-3 only if pair 1 is positive on p99 and the > 50 ms share.
  4. The open-world pair last. Requeue `sl-pieces-s-ow` (attribution) only if the lead wants it:
     `run.ps1 sl-pieces-s-ow 600 "<tools\sl\settings-sl-pieces-s-ow.txt>" -Build line-1 -Saves bench-saves-mandy -ConsoleProfile series-s`.
  5. D: report section 10 to the lead; its stage 0 is a diagnostic (spans per step in `heap_textures`).
- **Data to keep:** `serial-traces\sl-pieces-s-city.bin` (2.5 GB, A's "before"), its outputs
  `tools\sl\attr-sl-pieces-s-city.pass1.u8.txt/.json` and `attr-sl-pieces-s-city.u8.txt` (pass 2).
- **Tools (`fault-sites\tools\sl\`):** `lineattr.py`, `bounds.py`, `attr.ps1`, `slqueue.ps1`, `build.sh <N> [test]`,
  `queue-first.ps1`.
## 0. Answer (2026-12-01 22:40)

1. **Attribution (city, warm, bench-build + diagnostic, quiet: `sl-pieces-s-city`, 8,276 frames; > 50 ms 1,549,
   > 100 ms 64; only 5 of them near a pipeline made) [M].** Each idle stretch of the submitting thread given to what
   ended it. Frames over 50 ms / over 100 ms:
   - **waiting for translations: 751 of 1,480 (51 %) / 29 of 64 (45 %)**, in three kinds: (a) a **big Q0 list** (~5,000 calls) translated
     on ONE thread at ~4x the title's recording time, done ~20 ms after its close: 444 / 2 frames; (b) a tiny list
     **queued for a free translating thread** for 9-28 ms while the six threads work on lists not submitted yet or
     submitted later, in short pieces: 247 / 4; (c) **one piece of 20-125 ms: texture uploads on the translating
     thread** ("the heap pass: textures" in the ped skinning list, once a frame; the frame's early texture pass; bake
     uploads): 51 / 23 - the main class of the hitches over 100 ms.
   - **the title late** (the line empty or waiting for the next submission): 491 / 28. The title was then in none of
     its waits on us (token, present, room, drain, pacing ~0): its own work, or not run (not measured: no census).
   - **the submitting thread's own work**: 177 / 3 (refreshes ahead of writes 14 vs 6.7 usual) plus **the
     once-a-second meter lines** 61 / 4 (37-43 ms each, a diagnostics-build cost).
   - Not the card, not value waits (the walks' "card: value wait" is the writer's translation), not pipeline waits
     in warm frames, not buffer creation (< 0.1 s), not locks. Unexplained: ~0 frames by class; inside the slow
     pieces, 15 % of their time is outside any long span (plain work or short waits).
2. **Ranked options** (section 5): A. the needed list first (> 50 ms -33 %, > 100 ms -17 %, p99 -4.4 ms upper
   bound; no picture risk; small); D. texture passes off the list that needs them first (> 100 ms -39 %; medium
   risk; ~1 week); B. split a big list (> 50 ms -29 %; high risk; after TH's native binding); F. the meter off the
   submitting thread (small, no risk). C (translate before close) is already done; E (more batches) ~0.
3. **First change proposed: `VICTORY_LINE_FIRST`** (section 7). Nothing built yet.
4. **Disagreements with earlier notes:** serial-stages.md 4 ruled out work on translation from the MEAN path
   (0.2-1.5 %); for the long frames it is the largest cause. The brief's "CHAIN_PRIORITY=2 gives the needed list a
   free thread first" is not in the code (it is thread priority only). CC's hitch walk's "card: value wait" is the
   writer's translation (W's "behind" is the same thing seen from the wait).

## 1. How the line and the translating threads work today [D, bench-build b594187]

- **Translating threads (`list\thin.rs`).** The title's list calls are written into words; every 1024 words (`CHUNK`)
  a piece is handed over (`Front::hand_over`). So translation ALREADY starts before a recording closes: only the piece
  after the last hand-over (and any backlog) is left at the close. A recording goes into one global FIFO `READY` when
  its first piece is handed (or new pieces come after it ran dry); a thread takes a recording and translates ALL its
  pieces in order until none is left (`Recording::run`). So one list is always translated by one thread at a time, and
  a long list stays on one thread: pieces handed meanwhile queue behind it on that thread.
- **`VICTORY_CHAIN_PRIORITY=2` (`chainprio.rs`) is thread priority only**: our threads (the six `victory-list-*`, the
  submit thread, the helpers, relay, landing, ...) at TIME_CRITICAL, the title's threads above HIGHEST held at
  HIGHEST. It does NOT give the list the submit thread needs next a thread first: `READY` is first-handed,
  first-taken, whatever the line needs. **The brief's "what VICTORY_CHAIN_PRIORITY=2 already does" does not match the
  code.** Where it fails, as a priority for the needed list: it has none; all seven of the line's threads share one
  priority, so the submit thread and the six translating threads also compete with each other at equal rank.
- **The line (`queue\behind.rs`).** One thread (`victory-submit`) serves ONE line holding every queue's entries in the
  order of the title's calls. A submission enters as `Job::Lists` (folded), which is free only when ALL its
  recordings are translated (`Ask::Lists`: `all(done)`); then it unfolds into Runs (cut at value waits). Each step
  takes the OLDEST entry that is first of its queue and free; so a slow list holds its own queue (everything later on
  that queue), any queue that waits for a value its submission writes, and the present (which goes only when it is
  the oldest entry). Other queues' free heads do go past it. The title is at most one frame ahead: its present
  returns when the present before it was sent (`frames_most` 1).
- **The crit trace's idle reason is the line's FRONT entry, not what blocks.** `trace_head` reports the oldest
  entry; when that is a value wait on the compute queue whose writer is a graphics submission still being translated,
  `crittrace.py` books the time as "card: value wait". So the walks' large "card: value wait" in long city frames
  (CC's `cc-ab5-s-city.hitch.txt`: 41.5 ms of the 130 ms frames) is not the card: W found 99 % of those holds
  released by a flight of ours, i.e. by the line sending the writer, which it could not do sooner. My tool gives each
  idle stretch to what ENDED it instead (section 2).

## 2. Method (`tools\sl\lineattr.py`)

A frame = the submitting thread's present job to the next. That thread is the line's only server, so frame = its
busy time + its idle stretches. Idle stretches are joined across the fruitless 1-ms looks between them into one
wait, and each wait goes to what ended it: the first submission the line unfolded right after it; if its last list
was translated to its end inside the wait, the wait is "translate" and that list is the blocking list (split by
what the list was doing then: a piece queued for a free translating thread / being translated on a processor / off
a processor (from the thread's cycles) / nothing handed yet); if that submission was put in the line inside the wait,
"title"; an empty line, "title"; else "other". Busy time is split by the submitting thread's stage spans. Frames are
flagged by pipeline events (made, drops begun, first bind, library save) in the log in them or the frame before
(clock: the present trace's QPC -> UTC). Warm = after the last frame-rate line with more than 5 pipelines being made.

## 3. Attribution, city, from the existing trace `tx-ab2-s-city` [M]

Output: `tools\sl\attr-tx-ab2-s-city.u8.txt` (pass 1). Warm = from 00:31:31 UTC (W's rule) to the end: **11,485 frames,
median 37.3, mean 40.3, p99 81.8, longest 240 ms; > 35 ms 59.2 %, > 50 ms 16.3 % (1,871), > 100 ms 0.41 % (47)**. Only 5
of the 1,871 frames over 50 ms have a pipeline made or drops begun in them or the frame before (first binds: 66 more).
The clock check (A/B phase lines against the trace's bit changes) agrees within 28-53 ms. The run alternates
`VICTORY_TEX_TOLD` every 20 s; both arms are pooled here (the classes look alike in both, not tested).

**What the submitting thread did in a frame, by length (ms a frame, frames without a pipeline made):**

| frames | n | busy (its own work) | waits for a translation: queued for a thread / being translated on a processor / off one / other | waits for the title |
|---|---|---|---|---|
| <= 35 | 4,682 | 27.5 | 1.3: 0.7 / 0.5 / 0.0 / 0.1 | 2.0 |
| 35-50 | 4,927 | 32.8 | 7.4: 4.0 / 2.9 / 0.2 / 0.3 | 1.1 |
| 50-100 | 1,820 | 38.0 | 15.3: 6.3 / 7.4 / 0.7 / 0.9 | 6.5 |
| > 100 | 46 | 46.8 | 51.5: 12.9 / 26.3 / 8.5 / 3.8 | 17.8 |

So the long frames are long on BOTH counts: the submitting thread works 10-19 ms more (refreshes ahead of writes
6.4 -> 10-16.5 ms, and the once-a-second meter lines, below) and waits 14-50 ms for translations. Nothing is the card
or a value wait: once each idle stretch is given to what ended it, "card: value wait" disappears (49 ms in the whole
run); the walks' "value wait" was the writer's translation.

**Classes** (each frame to the largest of: busy past the usual 27.5 ms, translation waits, title waits):

| class | 50-100 ms | > 100 ms | what is slow |
|---|---|---|---|
| translate: a small list **queued for a free translating thread** | 493 | 9 | the list is tiny (median 86 calls, 1 piece, 0.7 ms of translation), mostly compute queues' one-list submissions; its piece waits 10-30 ms for a thread because all six are busy |
| translate: **one long list, on a processor** | 324 | 16 | 50-100: a big Q0 list (median 6,036 calls, 23 pieces, 27.8 ms of translation on ONE thread, 26.7 on a processor, longest piece 2.5 ms): done 29 ms after its close, because one thread translates it ~4x slower than the title recorded it. > 100: a list with ONE piece of 40-128 ms (median 66.6 ms), 60-80 % on a processor |
| translate: several lists, on a processor | 236 | 10 | as above, the wait spread over 2-3 lists |
| translate: not yet written / off a processor | 34 | 0 | small |
| **busy**: the submitting thread's own work | 485 | 3 | refreshes ahead of writes 12.9 (usual 6.4), the frame meter 4.4 (see below), steps, copies |
| **title**: the submission was not in the line yet | 248 | 8 | the title itself was late (its recording or its submit) |
| pipeline frames | 4 | 1 | (another engineer's) |

So of the 1,866 warm frames over 50 ms without a pipeline made: **~1,100 (60 %) wait mostly for translations** (queued
~500, one or a few long lists ~590), ~490 (26 %) are the submitting thread's own extra work, ~255 (14 %) the title.
Of the 46 over 100 ms: 35 translation (26 of them one or a few lists ON A PROCESSOR, 9 queued), 8 title, 3 busy.

**The single expensive piece (the > 100 ms class).** In 26 of the 30 longest frames the blocking list has one piece
(1,024 words, ~200-290 calls) that took 40-128 ms, mostly on a processor (list 1200681: 192 calls, 127.9 ms, 97.2 on
a processor; 1717890: 289 calls, 82 ms, 63.5; 2911270: 280 calls, 81 ms, 71.6), usually the FIRST piece of a Q0 list in a
7-8-list submission, recorded on title threads T1-T5. A normal piece of that size takes ~1 ms. What runs inside it is
NOT in the trace (no spans on the translating threads) - hence the diagnostic of section 4. [D] Candidates on that
path: the frame's early texture pass (`draw.rs` `early_textures`, budget `VICTORY_EARLY_TEXTURES_MS=40` in the base
environment, at the frame's first draw with a view heap set), a bake draw's synchronous texture uploads (budget
`VICTORY_BAKE_TEXTURES_MS=10000`, then `execute_sync_internal` waits for the card), the per-draw heap pass
(`heap_textures`: "textures picked by index", 15.3 GB uploaded in this run), buffer creation (`HostList::upload`'s
committed buffer per title texture copy; the list buffer pool of `freeze-sites` 3c408b8 is not in bench-build).

**The once-a-second meter lines.** "the frame meter" (`host.rs` present: `p.meter.frame`, every build) is a stage of
the submitting thread; in diagnostics builds it prints ~60 meter lines a second and takes 20-28 ms in those frames
(frames 15475, 15730, 16422 above). It is part of the "busy" class; pass 2 counts it.

## 4. The diagnostic `VICTORY_CRIT_PIECES` (commit ebc5fc9 on `line`, build `line-1`) [D]

Off unless `VICTORY_CRIT_TRACE` and `VICTORY_CRIT_PIECES=<us>` (1: 250) are both set; changes nothing the card sees.
- After each piece a translating thread translates: a `PIECE` event (kind 24, two per piece) with its calls by kind
  (draws, dispatches, indirect executions, pipelines set, tables and root arguments, copies, barriers, other), read
  again from the piece's words.
- A piece of at least `VICTORY_CRIT_PIECES_LOG_MS` (4) ms: a log line "slow piece (VICTORY_CRIT_PIECES)" with its
  calls by kind and the programs (`group:CS_Name_hash`) of the pipelines it set and the one set before it.
- The translating threads' spans of ours that last at least <us> go into the trace (`crittrace::record_long_spans_here`;
  the submit/relay threads' spans as before). New spans on the translation path: the wait for a pipeline being made,
  resources made (read-back, upload, shared, card buffers; texture blocks, placed textures, page heaps, reserved
  textures), a bake draw's synchronous texture uploads and their wait for the card, the frame's early texture pass,
  the title's texture copies; existing ones now seen there: "the heap pass: begun, or done here" / "the heap pass:
  textures" (`draw.rs` `heap_buffers`: once a frame, on whichever list first runs a shader that picks by index; its
  texture uploads have a time budget of `VICTORY_TEXTURE_STAGE_MS` = 250 ms a pass, x3 while 1,024+ slots are due),
  "closing a host list", "a list's close waits for the heap's views", "settling flights", "a texture's refresh".
- `tools\sl\lineattr.py` reads them: the blocking list's calls by kind and the long spans inside its pieces.

## 5. Design options, ranked (bounds from section 6's table: city `sl-pieces-s-city`, warm, no pipeline made)

Correctness frame for all of them [D]: what reaches the card, and in what order, is decided by the line (title's
order per queue, oldest free head across queues). The ORDER IN WHICH DIFFERENT LISTS ARE TRANSLATED is already
arbitrary today: six threads take recordings first-handed first-taken, and a recording's pieces move to another
thread when it runs dry and new pieces come. A change that only changes which recording a translating thread takes
next produces an interleaving that can already happen; it changes no list's contents and nothing about the line.

| rank | option | upper bound (> 50 ms frames / > 100 ms / p99) | risk to the picture | size |
|---|---|---|---|---|
| 1 | **A. The needed list first** (`VICTORY_LINE_FIRST`, section 7) | 1,544 -> 1,039 (-33 %) / 64 -> 53 / -4.4 ms; > 35 ms 67.9 -> 51.4 % | none beyond today's (interleavings already possible) | ~100 lines, 2 files |
| 2 | **D. The texture passes off the list that needs them first** | 1,544 -> 1,501 / **64 -> 39 (-39 %)** / -5.8 ms | medium: shared slot state of the texture pass; same textures, same list, same frame | ~1 week |
| 3 | B. A big list's translation split across threads at safe points | 1,544 -> 1,092 (-29 %) / 64 -> 58 / -2.6 ms (bound for 2x) | medium-high | weeks |
| 4 | F. The once-a-second meter off the submitting thread | 1,544 -> 1,488 / 64 -> 59 / -3.6 ms | none | small |
| - | A + D together | 1,544 -> 985 / 64 -> 32 / -9.2 ms | | |
| - | C. Start translation before the recording closes | **already done** (0) | | |
| - | E. More than one batch per frame | ~0 (already one send per submission) | | |

- **A. The needed list first.** The queued class: 247 + 4 frames, and ~5 ms a frame of the 50-100 ms frames' waits.
  At the middle of each such wait the six threads were on lists NOT SUBMITTED YET (60-69 %) or submitted after the
  needed one (23-33 %), in pieces under 5 ms (99 %): a hand-over at the next piece boundary reaches the needed list
  within ~0.3-1 ms. (A2, the idle submitting thread translating the needed list itself, is not needed for that and
  would put D3D12 recording on the line's thread: kept in reserve.) Details and "done": section 7.
- **D. Texture passes.** "The heap pass: textures" (once a frame, in the first list that runs a shader picking by
  index: the ped skinning list) 60-125 ms, "the frame's early texture pass" (budget 40 ms), a bake draw's synchronous
  uploads and card wait: 75 % of the time in pieces over 10 ms. Their CPU work per texture (fingerprints of title
  memory, host textures made, texels staged) does not depend on the line's order; only recording the copies into the
  list and publishing the slots does. D1: the pass splits its due slots over helper threads for the staging and records
  the copies itself when they are back (same textures, same list, same frame). D2: the once-a-frame pass starts as the
  frame begins, on a thread of its own, and the list that needs it waits only for what is left. Both need care with
  the slot state (due / done / recheck / held) and the per-frame byte budget, which are shared; the picture gate is
  the textures themselves (pop-in, stale texels). This is the class of the hitches over 100 ms, i.e. the owner's
  stutter when turning: new textures in view.
- **B. Split a big list.** Q0 lists of ~5,000 calls (indirect ~970, pipeline binds ~290, table/root calls ~4,300) take
  19-25 ms on one thread, ~4x slower than the title recorded them; done ~17-21 ms after the close. A second thread
  would translate later pieces into a second host list after replaying only the state-setting calls (a split behaves
  as if the title had submitted two lists: preludes, steps and cuts are per host list). Hazards: per-list first-use
  work (the texture passes, a bake's flush), resource states, indirect scratch, twins; `thin.rs` `in_order` documents
  one. TH's native binding (-23 % per call measured) takes part of B's gain without any of its risk: B after it.
- **F. The meter.** `host.rs` `Meter::frame` runs ~60 `*_line` functions on the submitting thread once a second (37-43
  ms in those frames; 68 warm frames have it over 5 ms, all 68 among the 1,549 frames over 50 ms, 7 of the 64 over 100). Order-free and picture-free; mostly a
  diagnostics-build cost, so it also inflates every diagnostics run's hitch count by ~10 a minute. Small.
- **C** is already in the code: pieces of 1,024 words are handed while the title records (`thin.rs` `hand_over`).
  What is left after the close is translation running ~4x slower per call than recording, not a late start.
- **E**: the line already sends each submission as it goes (~29 a frame, ~14 joined); no long frame waits for the
  card (the walks' "value wait" was the writer's translation).
- **The title class** (491 of the 1,480 frames of 50-100 ms, 28 of the 64 over 100 ms: the line waits for a
  submission the title has not put in yet) is not translation and not the line; what the title waited for then is in
  pass 2: none of its waits on us; it was working or not run. Next diagnostic for it: the scheduler census
  (`tools\schedstate.py`) beside a city run, to tell "the title's work" from "the title's threads ready, not run".
  **The busy class** (177 + 3) is the submitting thread's refreshes ahead of writes (others' stage).

## 6. The city with the diagnostic: `sl-pieces-s-city` (build line-1 = bench-build + 4, full configuration) [M]

Run 22:19-22:32, quiet (`th\machine-sl-pieces-s-city.txt`: outside the game ~1.0 processor, no build lock all run);
complete, exit 0; "left out hook" 0, ERROR 0, THE BUG 0, panics 0; trace 51.3 M events, 5 lost. Whole scored part
(`stability.py`): median 40.8, p99 109.4, > 50 ms 22.8 %, 188 hitches (its first minutes made pipelines: a new
exe folder). Warm part (from 03:26:08 UTC, 5.8 min, 8,276 frames): **median 39.3, p99 94.8, > 35 ms 67.9 %, > 50 ms
18.7 % (1,549), > 100 ms 0.77 % (64), longest 183 ms**; 5 frames over 50 ms have a pipeline made near them, none of
the 64 over 100 ms. Output `tools\sl\attr-sl-pieces-s-city.pass1.u8.txt` (+ `.json`); bounds `tools\sl\bounds.py`.

**What the slow pieces are.** Pieces over 10 ms in the warm part: 1,738 (300 a minute, 35.5 s in all), 81 % of them
the FIRST piece of their list; 85 % of their time is inside long spans of ours: **the heap pass's texture uploads
12.2 s, the frame's early texture pass 9.7 s, a bake draw's synchronous texture uploads 4.8 s (+ its wait for the
card 2.1 s, its flush 0.9 s)**, the list's close waiting for the aside thread's heap views 3.1 s. Pipeline waits,
buffer creation (< 0.1 s), locks: negligible there. So **the slow single lists of the city are texture uploads done
on the translating thread, inside the list that happens to need them first**:
- **"the heap pass: textures"** (`draw.rs` `heap_buffers` -> `heap_textures`): once a frame, in the first list that
  runs a shader picking textures by index - in the city the ped skinning compute list
  (`CS_InitTotalCulledMeshlets` + `CS_PedStandardSkinning_0/3/5`, Q0, recorded on T1-T5, ~280-calls first piece of a
  ~2,000-3,600-call list): 60-125 ms, 60-85 % on a processor, in 20 of the 64 frames over 100 ms (each holding the
  line 56-117 ms with 24-80 entries behind it). Its budget is 250 ms a pass (x3 while 1,024+ slots are due).
- **"the frame's early texture pass"** (`early_textures`: at the frame's first draw with a view heap, budget 40 ms):
  in the cull lists (`CS_ClearCulledMeshletOffsets`, `CS_InitBatchCullDispatchArgs`): 5-25 ms pieces.
- **bakes** (`MSNC_VS_BakeDecorations` + `PS_BakeDecorations`): synchronous uploads + `execute_sync_internal`.

**Classes of the warm frames over 50 / 100 ms (pass 1; frames without a pipeline made):**

| class | 50-100 ms (1,480) | > 100 ms (64) | the list, and what inside it took the time |
|---|---|---|---|
| translate: **a piece over 20 ms** (one or several lists) | 51 | 23 | the texture passes above: heap pass 75 ms a frame in the > 100 class; the line waits 33-79 ms |
| translate: **a big list, no long piece** (one/several, on a processor) | 444 | 2 | Q0 lists of ~5,000 calls (per list: ~970 indirect executions, ~290 pipeline binds, ~4,300 table/root-argument calls, ~80 dispatches), ~20 pieces, 19-25 ms of plain bind/table work on ONE thread, done 17-21 ms after the close; the line waits 21-24 ms |
| translate: **queued for a free translating thread** | 247 | 4 | tiny lists (median 86 calls, 1 piece, 0.4 ms; ~half on the four compute queues) waiting 9-28 ms for a thread; at the middle of that wait the six threads were translating **lists not submitted yet (60-69 %) or submitted after the needed one (23-33 %)**, lists submitted before it 5-18 %, idle 1-4 %, and almost never inside a piece over 5 ms (0-10 %): they were busy with LESS urgent lists in short pieces |
| translate: off a processor, no long piece (the close waiting for the aside thread's heap views) | 9 | 0 | |
| **title**: the submission was not in the line (incl. "not yet written by the title") | 491 | 28 | the title late, and NOT waiting on us: while the line waited for it, the title's threads were in none of their waits (GPU token N-1, its present, room, drain, pacing: 0.0-0.3 ms a frame; pass 2): it was working, or ready and not run (our seven-plus threads at TIME_CRITICAL outrank it; no scheduler census in this run) |
| **busy**: the submitting thread's own work | 177 | 3 | refreshes ahead of writes 14 (usual 6.7), steps, the submission lock |
| busy: **the once-a-second meter lines** | 61 | 4 | "the frame meter" 37-43 ms in that frame (68 warm frames have it over 5 ms) |
| pipeline frames | 5 | 0 | |

**Upper bounds** (`bounds.py`: each option removes only its own part of each frame, nothing else grows; warm
frames without a pipeline made; city `sl-pieces-s-city` / `tx-ab2-s-city`):

| option | p99 | > 35 % | > 50 % (n) | > 100 % (n) | longest |
|---|---|---|---|---|---|
| today | 94.8 / 81.6 | 67.9 / 59.2 | 18.7 (1,544) / 16.3 (1,866) | 0.77 (64) / 0.40 (46) | 183 / 178 |
| A: no wait queued for a thread | 90.4 / 77.5 | 51.4 / 46.0 | 12.6 (1,039) / 9.1 (1,048) | 0.64 (53) / 0.24 (27) | 172 / 166 |
| B: big lists translated twice as fast | 92.2 / 79.0 | 62.3 / 55.0 | 13.2 (1,092) / 11.7 (1,347) | 0.70 (58) / 0.35 (40) | 183 / 178 |
| D: the time in pieces over 20 ms gone | 89.0 / 76.7 | 67.5 / 59.0 | 18.2 (1,501) / 15.8 (1,811) | 0.47 (39) / 0.17 (20) | 165 / 137 |
| F: the meter off the submitting thread | 91.2 / 79.2 | 67.6 / 58.9 | 18.0 (1,488) / 15.6 (1,795) | 0.71 (59) / 0.38 (43) | 183 / 178 |
| A + D | 85.6 / 73.8 | 50.9 / 45.7 | 11.9 (985) / 8.6 (983) | 0.39 (32) / 0.08 (9) | 158 / 113 |
| all translation waits gone | 81.7 / 69.6 | 29.3 / 29.3 | 4.9 (403) / 4.0 (457) | 0.24 (20) / 0.07 (8) | 146 / 113 |

## 7. Proposed first change: `VICTORY_LINE_FIRST` - the list the line waits for gets the next free translating thread

**Why this one first.** Largest bound on the 35-50-100 ms band (> 50 ms 18.7 -> 12.6 %, > 35 ms 67.9 -> 51.4 %, p99
-4.4 ms in the city bound; -44 % of > 50 ms frames in tx-ab2), the cleanest correctness argument of all options (it
produces only interleavings that already happen), small (~100 lines in two files), and the data says the simple
form works: while the needed list waits, the six threads are on lists not submitted yet or submitted after it, in
pieces of < 5 ms, so they can hand over at their next piece boundary (~0.3-1 ms).

**Design [D, not built].**
- `list\thin.rs`: a recording gets `wanted` (atomic). `thin::want(&recordings)`: each recording not done and not
  wanted is marked, and if it waits in `READY` it moves to the front (wanted ones in line order); a count of wanted
  recordings waiting in `READY`; `WORK.notify_one()`. `Recording::run`: after each piece, when that count is not 0
  and this recording is not wanted, it is put back at the end of `READY` (still `scheduled`, so no other thread can
  have it twice) and the thread returns to take the front one. Taking a wanted recording lowers the count.
- `queue\behind.rs` `step`: when no head is free (where it now returns `false` or forces), it calls `thin::want` for
  the unmet `Job::Lists` heads, oldest first. Costs nothing while the line has work.
- `VICTORY_LINE_FIRST=1`, default off; one counter line (wants, moves to the front, hand-overs) per second.
**Why the picture cannot change [D].** No list's commands change (each recording still runs its pieces in order, on
one thread at a time: the `scheduled` flag is untouched); the line's order and what reaches the card are untouched
(`behind.rs` only gains a call that reorders `READY`); the order in which DIFFERENT lists are translated is already
any order the six threads happen to take, and a recording already moves between threads when it runs dry and new
pieces come. The one documented hazard of translation order across lists (`thin.rs` `in_order`, a later list taking
a bake's texture slot first) is made less likely, not more: the line wants the EARLIER lists. To be checked when
built: thread-local state on the translation path (`draw.rs` thread-locals seen: counters and caches only).
**What "done" means.**
1. Its own effect, traced (one on-run with `VICTORY_CRIT_TRACE`): the "queued for a free translating thread" part of
   the line's waits falls from 4.1 / 4.8 / 8.5 ms a frame (35-50 / 50-100 / > 100 ms frames) to under 1 ms.
2. Frame time: 3 whole-run pairs off / on (on = switch set from the start), city, 600 s, quiet (`machine.ps1`: the
   outside load equal within 0.3 processor), warm stretch, read with `stability.py --skip` / `lineattr.py`: on better
   in all 3 pairs on p99 and on the share over 50 ms; expected from the bound: > 50 ms 18.7 -> 13-15 %, > 35 ms
   68 -> 55-60 %, p99 -2 to -4 ms; over 100 ms and the longest frame not worse (summed over the pairs). Under 10 %
   relative on > 50 ms = not done.
3. Picture and checks: one on-run with the told and card checks and the usual city captures: stale ranges 0, THE BUG
   0, "left out hook" 0, ERROR 0; captures viewed at full size against an off run's same frames.
4. Open world: one pair, not worse.

## 10. Option D, DESIGN ONLY (the lead's order of 2026-12-01 evening; nothing of it built)

**What runs in those pieces today [D, b594187].** `draw.rs` `heap_textures` (the heap pass once a frame, the early
pass, a bake's pass) runs on the translating thread of the list that first needs it, over the due slots
(`texture_slots_due`, at most 4,096; a bake 65,536), within 250 ms (x3 in catch-up; 40 ms early; the bake budget) and
the frame's bytes. Per slot, in order:
1. a recheck look: `texture::fingerprint` reads 3 x 16 KiB of title memory and hashes them (slots uploaded whole are
   looked at again a few times);
2. `mapped_bytes` / `committed` (is the texture's memory mapped, how much);
3. room and admission (`resource::room`, at the pass's start `shadow::let_go_idle` + `resource::let_go_idle` when the
   card has no room; per slot `residency::admit_texture_pass`, `upload_refused`, `take_staging_deferred`);
4. the same-bytes look `texture::unchanged`: reads the WHOLE texture from its first level (`host::read_there`, MBs)
   and digests it against what the host copy holds (`VICTORY_TEXTURE_SAME`, on by default);
5. the slot's view and host copy (`host.mirror`, `resource::host_copy`: a host texture placed in a block if new);
6. `readable` -> `texture::upload_from`: a staging buffer is allocated (`pool::staging` or a committed upload buffer;
   NOT filled here: it is detiled at submission, `defer_texture`) and the copy recorded (`record_upload`:
   aliasing barrier, state, predication, `CopyTextureRegion` per subresource), plus `defer_host` notes;
7. the slot's state: `texture_slot_done / recheck / later / held / flip / show_after / show_ahead`, `SPENT`.
Only 6 and 7 must happen on the list's thread and in the slots' order: they write the list and the shared slot
state the next pass and the submission read. 1, 2 and 4 are reads of title memory and the system's mapping, the same
whatever thread runs them and whenever within the pass; 5 is creation (thread-safe, pool locks). [I, not measured
yet] 4 is the likely bulk of the 60-125 ms (a whole-texture read and digest per due texture that has a host copy),
then 1.

**The change (D1, `VICTORY_TEXTURE_PASS_SPREAD`, default off).** The pass keeps its order, its budgets and every
decision; only the looks (1, 2, 4) are computed ahead by helpers.
- Phase 1 (list's thread): take the due slots as now; for the first N in order (N bounded by the bytes budget as
  today) post a look job per slot: (resource, first level, span, what the slot's state asks: recheck print / same-bytes
  digest / mapped bytes). Helpers: a small pool of our own at NORMAL priority, or the wide helpers' queue
  (`shadow::wide`) when it is idle; never the submitting thread.
- Phase 2 (list's thread): walk the slots in the same order exactly as today; where today it would call
  `fingerprint` / `unchanged` / `mapped_bytes`, it takes the helper's answer (waiting for it if not back yet: never a
  different decision, only an earlier computation). Everything of 3, 5, 6, 7 stays where it is, in the same order.
- Why the same textures still reach the same list in the same frame: phase 2 makes the same decisions in the same
  order with the same budget accounting; a look's answer is a function of title memory at the moment it is read, and
  today's answer is also read "some time before the copy runs": the copy takes the staging buffer's bytes at
  SUBMISSION (detiled then), and the submission's own check stays. The only difference is the moment of the read,
  earlier by at most the pass's length (tens of ms). If title memory changes between the helper's read and phase 2's
  use (a streamed texture still arriving), today's code would also have read it at some moment before the submission;
  the submission's check catches a change after the read in both cases.
- Verify mode `VICTORY_TEXTURE_PASS_SPREAD=verify`: phase 2 ALSO computes each look itself and counts disagreements by
  kind; a disagreement is re-read once more to tell "memory changed between the two reads" (allowed, counted) from
  "the helper's answer is wrong" (must be 0). Plus pictures: the city's texture-heavy captures (the ped faces and
  clothes, the street at the turns) against an off run at full size; the told and card checks.
- Stages: (0) a diagnostic first: spans per step inside `heap_textures` (looks 1/2/4 by kind and bytes read, room and
  let-go, host copies made, staging, record) on S city and X city: proves which step is the bulk before anything
  moves (one run each, diagnostics only). (1) D1 for the same-bytes look (4) only. (2) the recheck prints and mapping
  questions (1, 2). (3) only if 5 shows up in stage 0: host copies made ahead for slots admitted in phase 1.
  Each stage its own switch value, A/B-able, judged on the > 100 ms class (the bound: 64 -> 39 on S city).
- Risk: medium. The looks touch no shared state (reads + digests), so the risk is in the plumbing: the job's lifetime
  against a texture let go meanwhile (`let_go_idle` runs at the pass's START on the same thread, so not during phase
  1-2; a texture released by the title during the pass: the job must hold the host copy / skip a released resource
  exactly as `unchanged` does today), helpers starved (they run at normal priority: phase 2 then computes the look
  itself after a short wait, never worse than today by more than that wait), and memory for the reads (each job reads
  into its own buffer; bounded by N).

**What D needs from the other lanes (their code and documents not touched).**
- **T6 (textures told, `textures-told.md`):** T6's tells answer exactly look 4 (and 1): "written since the host copy
  was filled?" from page generations, without reading. Once T6's `VICTORY_TEX_TOLD` passes its picture gate (today it
  FAILS: the missing shirt print, textures-told.md 0.4), looks 1 and 4 become nearly free and D1's helper work shrinks
  to the mapping questions and what is left. D needs from T6: (a) that the same-bytes answer stays a pure function
  of (texture, generation) callable from any thread, (b) its verdict on whether D1's helper reads can count as "first
  reads" in its census (they read title memory as `unchanged` does today, no more), (c) to be told when its switch is
  clean, so D's stage 2 can be dropped instead of built.
- **V1 (card memory, `card-memory.md`):** on Series X the city re-made 44,346 textures after let go (2,981 MB), and
  all uploads are 2.4x S's; each re-made texture is one more slot through these looks and host-copy making. D needs
  from V1: (a) that let go stays at the pass's start or moves off the list's thread entirely (never during a pass's
  phase 1-2, so a look job never meets a texture released under it), (b) that admission (`admit_texture_pass`,
  `upload_refused`, staging growth) stays a decision made on the list's thread before a slot is posted (D posts only
  admitted slots), (c) its X city census, to size D on X (the hitch class there is likely several times S's).
- Neither lane's change and D conflict on code: D touches `draw.rs` `heap_textures` and adds a look pool; T6 changes
  what a look answers in `texture.rs`; V1 changes the room/keep rule in `resource.rs` / `residency.rs`.

## 11. A and F after the go-ahead (in progress)

**A, `VICTORY_LINE_FIRST` (commit e54ce81) [D].**
- `list\thin.rs`: `Recording::wanted`; `want(recordings)` marks the not-done ones and moves them to the front of
  `READY` (`to_front`: stable, behind wanted ones already there); `WANTED_WAITING` = wanted ones at the front, changed
  only under `READY`'s lock (every insert keeps the wanted ones at the front); `Recording::run` (now `self: &Arc<Self>`)
  puts its recording back behind the wanted ones between two pieces when `WANTED_WAITING > 0` and it is not wanted
  (never before its first piece, so every take makes progress); a put-back recording stays `scheduled`, so no
  second thread can take it until it is popped from `READY`. `hand_over` inserts a wanted recording behind the wanted
  ones (cannot happen today: a recording is wanted only after its submission is in the line, when all its words are
  handed; kept for safety). One line a second: wants, moves, put-backs.
- `queue\behind.rs` `step`: when no head is free, `W::want(ask)` for every head, oldest first (a no-op for waits);
  `Job` implements it for `Ask::Lists`. Costs nothing while something is free; a want of an already wanted list does
  not take `READY`'s lock.
- Not yet checked: thread-locals on the translation path beyond `draw.rs` (seen: counters and caches) - a recording
  already moved between threads before (when it ran dry), so a thread-local that held a list's state across pieces
  would already be a fault today.

**F, the meter [M from `sl-pieces-s-city`'s rows, D].** "The frame meter" on the submitting thread, warm frames: 7,926
frames under 0.2 ms, 271 frames (one a second: the per-second lines) at 0.3 ms median, 11 at 1-3 ms, **68 frames at
37.5 ms median (one every ~5 s: the 5-s lines; 2,547 ms of the 2,721 ms the stage took in all)**. The 5-s lines are
exactly what `VICTORY_METER_THREAD=1` (C3, from another-victory-fork f36a0fc; `host.rs` `meter_lines`) moves to a
thread of its own ("victory-meter", normal priority, not in the chain); it has never run in a bench environment.
The per-second lines (0.3 ms) are not worth moving. So F = that switch, no new code; it is on in the traced on-run,
where "the frame meter" stage in those 68-a-run frames should fall from 37.5 ms to ~0.3 ms.

## 12. A and F in the game (engineer S2, 2026-12-02; build line-2 sha256 8E65B61D..., all city, series-s, 600 s)

**`sl-first-on-s-city` (LINE_FIRST + METER_THREAD + trace + CRIT_PIECES + told/card checks + captures) [M].**
- Gates: left out hook 0, ERROR 0, THE BUG 0 (all 165 fields), told "stale ranges" 0 in every round; complete, exit 0.
- Pipelines made in play to +147 s (9,962); lineattr's warm start 13:20:02 UTC.
- Trace (`tools\sl\attr-sl-first-on-s-city.txt`), warm 11,557 frames: median 44.2, p99 66.9, longest 268; queued for a
  translating thread 0.0 / 0.1 / 0.1 ms a frame in 35-50 / 50-100 / > 100 (before, `sl-pieces-s-city`: 4.1 / 4.8 /
  8.5). Classes per 1,000 warm frames: <= 35: 33 (before 321), 35-50: 804 (492), 50-100: 162 (179), > 100: 1.6 (7.7).
- CONFOUNDED: the checks cost 14.7 (card) + 2.6 (told) ms a frame on the submitting thread; in 35-50 the submitting
  thread is busy 43.2 of 43.2 ms (no idle at all), so the line rarely waits for anything: LINE_FIRST's counter, median
  per-second line: 0.0 recordings waited for (mean 0.11 a frame), 0.06 moved, 0.02 put back. In the untraced
  `sl-pair1-on-s-city` the same counter reads median 15.4 waited for, 13.3 moved to the front, 2.6 put back a frame.
  So this run does not measure criterion 1, and its checks saw LINE_FIRST acting ~100x less than in a real run.
- F [M]: "the frame meter" over 5 ms in 0 warm frames (before: 68 frames at 37.5 ms median); the 5-s meter lines
  still print (2,292 frame lines against 2,315 in the pair-on arm).
- Captures (`captures-sl-first-on-s-city` 2000, 6000, 8000, 10000, 14000, full size): no defect seen. Not matched
  scene for scene with `captures-up-census2-s-city` (the replay drifts; same frame numbers show other places). The
  reference itself shows blocky dark stair-step patches on the road at 8000 and 14000; not seen in the on-run's frames.

**Pair 1 `sl-pair1-off-s-city` / `sl-pair1-on-s-city` [M].** Both complete, exit 0, hook 0, ERROR 0. INVALID for
whole-run figures: pipelines made in play to +68 s in the off arm (2,294), 56 at +21 s in the on arm. No trace in
either arm, so no per-class reading either; only the counter above.

**`sl-first2-on-s-city` (LINE_FIRST + METER_THREAD + trace + CRIT_PIECES + captures, no checks; same trace config as
the before run `sl-pieces-s-city`) [M].** Complete, exit 0, hook 0, ERROR 0. Pipelines made in play to +62 s (1,386);
lineattr warm from 14:17:03 UTC. Outside load 0.2-0.3 processor (machine file); the before run had ~1.0.
- LINE_FIRST counter, median per-second line: 17.2 recordings waited for, 14.7 moved to the front, 3.1 put back a frame.
- Trace (`tools\sl\attr-sl-first2-on-s-city.txt`), the blocking lists during the line's idle, ms a frame, before -> after:

  | class | queued for a thread | translating, on a processor | off a processor | outside its pieces |
  |---|---|---|---|---|
  | 35-50 | 4.1 -> 0.8 | 3.4 -> 9.2 | 0.3 -> 0.4 | 1.0 -> 0.5 |
  | 50-100 | 4.8 -> 1.4 | 7.8 -> 14.0 | 0.9 -> 1.0 | 2.8 -> 2.0 |
  | > 100 | 8.5 -> 4.6 | 23.1 -> 39.7 | 6.3 -> 12.7 | 8.5 -> 8.1 |

  Criterion 1 (under 1 ms): met in 35-50 only. [I] The rest is the hand-over at a piece boundary and wanted lists
  behind other wanted lists; the time moved into the waited list's own translation, as section 9 warned.
- Classes per 1,000 warm frames, before -> after: <= 35: 321 -> 429; 35-50: 492 -> 441; 50-100: 179 -> 126;
  > 100: 7.7 -> 3.7. Warm figures (lineattr): median 39.3 -> 36.8, p99 94.8 -> 77.0, > 50 18.7 -> 13.0 %, > 100
  0.77 -> 0.37 %, longest 183 -> 221. NOT A PAIR: other day, outside load ~1.0 vs 0.25 processor, the before run's warm
  stretch is the later 5.8 min of the replay against 10 min here, F also on. Indicative only.
- F: "the frame meter" over 5 ms in 0 warm frames (before 68 at 37.5 ms).
- Captures 2000, 8000, 14000 at full size: no new defect. 8000 shows blocky dark stair-step patches on the road, the
  same kind as the off reference `captures-up-census2-s-city` 8000 and 14000 (LINE_FIRST off there), so not caused by
  LINE_FIRST [I]; whether it changes their extent is not known (no matched off capture of build line-2).

## 9. Not verified

- The open world: not attributed yet (`sl-pieces-s-ow` queued; read as in the hand-over).
- One quiet city run with the diagnostic (`sl-pieces-s-city`, 5.8 warm minutes); `tx-ab2-s-city` (another build, the
  section card off, `TEX_TOLD` alternating) gives the same classes. Replays drift; no repeat of the city run.
- The bounds are upper bounds: each option takes only its own part off a frame and nothing else grows; a removed wait
  can come back as the next wait (the submitting thread's own work, the title).
- The diagnostic's own cost: not measured (two events a piece, a clock read per span on the translating threads; the
  run's warm p99 94.8 against tx-ab2's 81.6 mixes builds and switches).
- Inside the slow pieces, 15 % of their time is under no long span (plain work or short waits); locks and page faults
  were not measured; the off-processor part inside the texture passes (31-55 %) is not split into waits and preemption.
- The title class: only "not waiting on us"; work against starvation not measured (no scheduler census).
- `VICTORY_LINE_FIRST` (S2, 2026-12-02): built and run (section 12); no valid whole-run pair; told/card checks ran
  only where it barely acted; open world not run; the thread-local audit of the translation path is partial (`draw.rs`).
- The meter lines' cost in a release build: not measured (only diagnostics builds were run).

## 8. Process notes

- **safe-build.ps1 takes U1's wrapper for the test (21:38-21:40) [M].** It finds the running test's `run.ps1` by the
  pattern `run\.ps1["']?\s+<label>`, which also matches U1's `up\uprun.ps1 up-census-s-city ...`; that command line
  has no `VICTORY_AB=` (the settings are in a .set file), so safe-build took the timing test `up-census-s-city` for a
  plain one in its first 180 s and started jobs beside it: PB2's `prime-trial.ps1` (a pipes-1 `victory.exe`, from
  21:38:06), TH's build (21:40:05), and my own attribution job (21:39:45; I stopped my python at 21:41, after ~90 s).
  So `up-census-s-city` had a second game process and a build beside it. Not fixed by me (safe-build is the lead's);
  `slqueue.ps1` does the check with `run.ps1` itself only and hands my jobs to safe-build after that.
- Where my jobs ran: the `line-1` build (21:53-22:06) and the first tx-ab2 analysis beside `tx-v4-s-city` (a plain
  test, started inside its first 180 s); the two analyses of 22:32-22:35 started beside `th-zb1-s-city`, which ended
  after 50 s, so they ran on with no test in the game and held their locks until 22:34:50; pass 2 (22:55-22:56)
  beside `rt-s1a-prison` (plain). My two `sl-pieces` runs carry `VICTORY_AB=20,VICTORY_NOOP_PHASE` so that run.ps1
  and safe-build treat them as timing tests (quiet); `sl-pieces-s-city` had no build lock and ~1.0 processor of
  outside load all run.
