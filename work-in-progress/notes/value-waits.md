# Value waits: what holds the submitting thread at the title's wait-for-value (engineer W)

## Hand-over (kept current)

- **State:** DONE. Both runs read; no further runs (two used). Fix 2 (dba6483) ready for the lead's cherry-pick.
  Writer-first: NOT worth building (ceiling ~0.2-0.3 ms a frame). Nothing else of mine is open.
- **Branch / worktree:** `value-waits`, `E:\crash\victory-scarlett-5080-runs\candidate-5080-waits`. Not pushed. Commits:
  c18e7ff (diagnostic `VICTORY_WAIT_LOG`), **dba6483 (fix 2: library save; own commit; applies cleanly to main 4b02ce6
  and pipes-ahead cbf941a by `git merge-tree`)**, 68d4a5f (sizing: behind / turn).
- **Builds:** `waits-1` = c18e7ff; `waits-2` = 68d4a5f (diag).
- **Labels:** `vw-log1-s-city` (waits-1), `vw-log2-s-city` (waits-2); both complete, left out hook 0, ERROR 0, THE BUG 0.
- **Readers:** `tools\w\waitlog.py <label>` (fixed 2026-12-01 evening: an unknown head time "?" now counts as behind, as
  the frame lines do; outputs `tools\w\read-vw-log1.txt`, `read-vw-log2.txt`), `tools\w\framevents.py <label> <warm epoch>`.
- **Open for others:** long frames at library saves are the 500 ms pipeline wait (PB: no pipelines made in play); slow
  single-list translations (TH2, list below); the line's "behind" (waiting for an earlier part of its own queue).

## Fix 2 (dba6483): a library save no longer delays a pipeline being made

`pipeline\library.rs`: the store at the end of `pipeline()` goes through `store_or_defer`: with `saving` free it stores
at once (as before); while a save holds `saving` for writing, the store is put in `DEFERRED` and the pipeline is returned
at once; the save does the deferred stores once it lets go (`AfterSave`, dropped last), and a store that finds the save
already gone does them itself. Same pipelines stored, only later. With `VICTORY_LIBRARY_LOCK=1` (off by default) stores
still wait behind the save, as before. Size: +93 -7 lines in one file (62 code and comments, 31 test).
Why not the plain "publish first, then store": the store sits inside `library::pipeline`, under `HostPipeline::new` for
four pipeline kinds, and `made` is set only when that returns; moving the store after `made` means carrying name and
pipeline out through all four (three files), and the worker would still block in the store for the whole save instead
of making the next pipeline a translation may be waiting for. Setting the store aside keeps it in one function and frees
the worker too.
Test `pipeline::library::tests::a_store_during_a_save_does_not_wait_for_it`: passes on the fix; on the old store it
fails ("the store waited for the save", 2 s timeout) [M, `tools\w\safe-build-2.txt`].

## What a held wait is in our code (combined build: `VICTORY_ASYNC_SUBMIT=1`, `VICTORY_THIN=1`, cut waits on)

1. **Recorded:** the title's `Wait32BitValueX` / `Wait64BitValueX` (list slots 71/72) are recorded by the thin front on
   the title's thread and replayed on a translating thread into `list.rs` `wait_for`, which cuts the host list there:
   the wait stands before the next part (`gate`). MaskValue and Flags (5th and 6th arguments) were never read before
   this branch; they are still never applied.
2. **Tested:** a submission enters our line (`queue\behind.rs`; one thread of ours does the line) as one entry
   (`Job::Lists`, unfolded into parts and `Job::Value` waits once translated). The line looks at each queue's first
   entry, oldest first; a wait at a queue's head goes when `value_met`: memory meets it now; or a write of a flight of
   ours in the air will (`host::late_met_known`); or, when that is not known, after our flights are settled (waits for
   the card, `host::settle_now`). With nothing free the line looks again after at most 1 ms.
   **What a wait holds back** (from the source, not measured): with waits cut (`VICTORY_CUT_WAITS` unset, the
   default, and in the combined build) a wait stands before the NEXT PART of its list only: what the list recorded before
   the wait is in the earlier part and goes on its own. What the wait holds is that part and everything after it in its
   queue (as the console's GPU does). Configurations that still hold more:
   - `VICTORY_CUT_WAITS=0` without the line (`queue.rs` `submit_split`): the whole list that waits, and the lists after
     it in its submission ("shortcut: a wait still holds its whole list").
   - `VICTORY_SPLIT_WAITS=0` (or `VICTORY_QUEUE_WAIT=0` turns waits off): the whole submission (`list.rs`
     `unmet_waits`, "shortcut: a wait holds its whole list (and submission) back").
   - With cuts on, if no fresh host list is to be had (`list.rs` `cut`, logged once as "no host list for the part after
     a wait"), the wait moves to the start of the part it was recorded in: the commands before it are held too.
   - (Read only, not tried) The line (`VICTORY_ASYNC_SUBMIT=1` / `VICTORY_THIN=1`) builds its jobs from cut lists
     (`behind.rs` `jobs_of`); with `VICTORY_CUT_WAITS=0` on the line the waits would not reach it at all.
3. **Released / forced:** a queue standing at an unmet wait holds everything behind it in that queue. When no queue's
   head is free, nothing is still being translated, and a present is in the line, the oldest entry goes regardless
   (`forces`, "a wait is not kept across frames"; counted as forced).

## The diagnostic (commit on `value-waits`)

`crates\victory-gpu\src\waitlog.rs` plus hooks (`list.rs` wait record, `list\thin.rs` record and translation-done time,
`queue\behind.rs` put / unfold / test / join / go, `queue.rs` present, `host.rs` write ranges). Reads only. Installs no
hook (the two existing list slots now declare the title's 5th and 6th arguments; the thin record carries them).

Per wait held longer than <ms>: `WAITLOG held <ms> #id by <forced|flight|landed|settled|cpu> frame <recorded>-><now>
queue kind address width cmp ref mask flags first <value> release <value> mask-meets-first <bool> last-unmet <ms>;
writer: <the part of ours whose bottom-of-pipe write covers the address: when it reached the line, was translated, went,
relative to the first look | none of ours>`.
- `flight`: a part of ours sent to the card (not landed) writes a value that meets it.
- `settled`: met in memory after we waited for our flights.
- `landed`: met in memory, and a part of ours that writes there went during the hold.
- `cpu`: met in memory and no part of ours wrote there during the hold: the title's own CPU write (or one we do not see).
- `forced`: the present in the line.
Per shape (comparison, width, mask, flags): a line when first seen; all counts every 30 s. Per second: recorded, met at
once, held, forced, over the limit, ms held. Per frame (title present to present): ms held in it by cause (forced, title =
the writing part not yet given to our line, translate, behind = translated and not yet sent by the line, card = sent and
not yet seen written, cpu). After a forced wait: a line when a part of ours writing there goes later (within 2 s).

## Results: `vw-log1-s-city` [M = measured, I = inferred]

Warm from 239 s after the first log line (last frame-rate line with more than 5 pipelines being made) [M].
`stability.py --skip 240`: 11,495 frames, median 38.4, mean 40.9, p95 62.0, p99 81.6, p99.9 110.2, longest 418 ms,
>100 ms 0.19 %, 22 hitches [M]. (Whole scored part: p99.9 505, 102 hitches: the cold part.)

**Mask/flags [M]:** every wait is 64-bit, comparison 7 (>=), at 0x966200000. The 5th stack slot's low 32 bits are always
1, its high half and the 6th slot are leftover stack (0x49.., 0x7ffc.., 0x0). [I] `Wait64BitValueX`'s 5th argument is a
32-bit value 1 (likely a flag), not a 64-bit MaskValue; the user reference quotes only the 32-bit signature. **No mask
fix; applying this slot as a mask would break every counter wait** (`gdk-reference-check.md` 1.4 should say so).

**Held ms in a frame by where the writing part was** (all holds, summed over waits, so it can exceed the frame; warm) [M]:

| frames | n | mean ms | forced | title (writer not yet given to the line) | translate (writer in translation) | behind (translated, not yet started by the line) | send (line sending it, until the wait is seen met) | cpu |
|---|---|---|---|---|---|---|---|---|
| <= 60 ms | 10,994 | 38.4 | 0 | 1.0 | 13.9 | 39.4 | 27.7 | 0 |
| 60-100 | 902 | 70.3 | 0 | 1.4 | 21.9 | 60.9 | 46.3 | 0 |
| > 100 | 25 | 126.3 | 0 | 1.3 | 72.2 | 139.8 | 81.2 | 0 |
| > 100 with a pipeline event in it or the frame before | 5 | 175.9 | 0 | 2.3 | 167.2 | 292.2 | 83.6 | 0 |
| > 100 without | 20 | 113.9 | 0 | 1.1 | 48.4 | 101.7 | 80.5 | 0 |

(The log's last column is named "card"; it starts when the line BEGINS the writer's submission, so for `flight` releases
it is the line's own sending work, not the card [I from the code]. Released by: flight 99 %, landed 1 %, forced 0,
settled 0, cpu 0 [M].)

**Pipelines made in play** (share of warm frames whose interval or the one before holds the line; frame times from
the WAITLOG frame lengths placed on the log clock, 99 % of held releases fall in their frame within 5 ms) [M]:

| frames | first bind | shader translated | pipeline made | library saved | drops begin |
|---|---|---|---|---|---|
| <= 60 (10,950) | 1.7 % | 0.1 % | 0.2 % | 0 | 0 |
| 60-100 (898) | 3.3 % | 0.3 % | 0.4 % | 0 | 0 |
| > 100 (25) | 20 % | 8 % | 8 % | 8 % | 8 % |

The two warm 80.4 MB library saves fall in frames 6609 (425 ms, the run's longest) and 10923 (128 ms), each with first
binds, a pipeline made and "begin to be dropped" [M]. 20 of the 25 frames > 100 ms have no pipeline event in them or
the frame before (nearest first bind 143 ms to 21 s earlier) [M]: pipelines explain the longest frames, not most.

**Can the 80 MB save block a translation?** Yes, on the translating thread's path [I, code; co-occurrence M]: a draw
whose pipeline is not made calls `pipeline::make::ready` -> `wait(p, frame)`, up to the 500 ms frame budget
(`VICTORY_PIPELINE_WAIT_MS=500`), on the translating thread. The worker making it publishes it only after
`library::pipeline` returns, i.e. after `StorePipeline` under `saving.read()` (`library.rs` ~695, inside
`made.get_or_init`). The save (`library.rs` `save`, run by a worker when the make queue drains, at most every 20 s)
holds `saving.write()` across `GetSerializedSize` + serialising the whole 80 MB. So a pipeline finished during a save
waits for it, and the list translation waiting for that pipeline waits too. Which thread translated entries
211007/372063/380427/518852 and where its time went: NOT in the log (no thread ids; hang watch and crit trace were
off).

**Answer [I]:** nothing here is the title's pacing (title ~1 ms a frame, cpu 0) and nothing is forced at present
(0). The mask is not a question. All held time is ours: the writing part still in translation, or translated and not
yet sent by our single line thread, or being sent. The longest frames (6609, 10923) are pipelines made in play plus the
library save blocking them; the waits pass that stall to the other queues. The other 20 frames over 100 ms and the
60-100 ms class have no pipeline events above base rate: there the held time is translation (48 ms/frame summed) and
the line's throughput (behind 102 + send 81).

## Proposed fixes (none built; lead decides)

1. **No mask fix** (see above). Size 0.
2. **Library save must not delay a pipeline being made** (PB's class): publish the made pipeline before storing it in
   the library (store after `made` is set, or queue stores during a save), or skip saves while the title is in play.
   ~10-20 lines in `pipeline\library.rs` / `make.rs`. Risk low (the library's content is unchanged; only the order of
   publish and store). Gain here: frames 6609 and 10923 (2 of 22 warm hitches, incl. the 418-425 ms one).
3. **Writer first in the line** (the only wait-handling fix left): in `queue\behind.rs` `step`, when a queue's head
   is an unmet value wait, take first a ready head whose host lists write that value (`host::will_meet`) before older
   heads of other queues. ~30-40 lines. Risk medium (cross-queue submission order; heap marks and joins must stay
   right). Gain unknown: "behind" mixes "behind an earlier entry of its own queue" (cannot be helped) and "behind other
   queues' heads" (helped). One diagnostic line (the writer's place in its queue when the wait begins) and a second run
   would size it before building.
4. The "send" share is the line's own work per submission (CC's refreshes / work spread) and the "translate" share
   outside pipeline frames is TH's (slow single-list translations): not wait handling.

## For TH2: the latest-translated writer entries in the 20 frames over 100 ms without pipeline events [M]

From `vw-log1-s-city` WAITLOG held lines (the writing part of the longest-translated writer per frame). "Translation
took" = from the submission reaching the line to its last list translated (the `Recording` done time); "done" = relative
to the wait's first look. All on queue 0x1c40cfd0000; the waits held on it are on a compute queue (kind 2).

| frame | entry | translation took | done after the wait began |
|---|---|---|---|
| 10949 | 372063 | 108 ms | +82 ms |
| 14918 | 518852 | 90 ms | +91 ms |
| 7046 | 227895 | 86 ms | +53 ms |
| 6661 | 212986 | 82 ms | +69 ms |
| 6853 | 220445 | 79 ms | +63 ms |
| 6645 | 212359 | 72 ms | +56 ms |
| 6534 | 208142 | 56 ms | +19 ms |
| 15381, 10944, 6647, 7042, 8322 | 536246, 371916, 212459, 227799, 275115 | 22-35 ms | +11..+26 ms |
| 13294, 6530, 6402, 8286, 12772, 15003 | 459102, 207987, 203199, 273816, 439833, 522223 | 11-17 ms | -5..+15 ms |

(Frame 14915: writer translated before the wait began; its hold is line time, not translation.) Which thread
translated them is not in the log (no thread ids).


## Results: `vw-log2-s-city` (waits-2 = fix 2 + sizing line) [M = measured, I = inferred]

Warm from 248 s after the first log line [M]. Frame classes (warm, title present to present): <= 60 ms 9,710 (mean
39.4), 60-100 1,171, > 100 62 (mean 147.4) [M]; vw-log1 had 10,994 / 902 / 25. One run each [I: not blamed on the
fix; see below].

**Writer-first ceiling ("turn")** [M]: held ms a frame summed over waits, behind / turn: <= 60: 39.7 / 0.2 (0.5 % of the
frame); 60-100: 61.3 / 0.2 (0.3 %); > 100: 263.8 / 0.3 (0.2 %). The reader's section 2 first showed the opposite; that
was a reader bug: 17,628 of 18,877 held waits (93 %) have head time "?" (the writer went JOINED behind its queue's head,
never a head itself) and the reader read "?" as 0, putting all of it in "turn"; the frame lines put it in "behind".
Fixed in the reader. For the 1,249 writers that were heads themselves the split is exact: behind 24,284 ms, turn 190
ms; turn per wait median 0.10 ms, p90 0.30, max 13 ms [M]. [I] A free head is taken by the line within ~0.1-0.3 ms; a
joined writer's group head is a head like any other, so its turn is the same. **Writer-first: not worth 30-40 lines.**

**Fix 2 in play** [M]: three 89 MB saves in the warm part (40, 379, 459 s after the warm start; the lead's +139 s save
is before it). The save at 459 s falls in frame 15265 (501 ms), between frames 15263 (501 ms) and 15267 (289 ms).
Timeline: 22:54:35.787 first bind of mesh pipeline a449e8c4; 35.831 first bind of c5c53075, and "begin to be dropped"
for both (frame 15262); 36.287 a449e8c4 made (0.50 s after its first bind); 36.404 library saved (it starts when the
make queue drains, i.e. after a449e8c4); 37.165 c5c53075 made (1.33 s after its first bind, 0.76 s after the save).
[I] The 501 ms frames are the 500 ms per-frame pipeline wait (`VICTORY_PIPELINE_WAIT_MS=500`) for pipelines being
compiled, not the save's lock: the save comes after the first one is made and before the second, and with fix 2 a store
never waits for it. The same pattern (first binds, made, drops, save) was in vw-log1's 425 / 128 ms frames, so the
save there was most likely a marker of the burst, not its cause; the log cannot separate them. The count of stores
set aside by fix 2 is not logged. **Verdict:** fix 2 removes the lock wait (unit test); the long frames at saves are the
pipeline wait, which only "no pipelines made in play" cures.

**Worse pacing than vw-log1?** [M] The submitting thread's per-frame meters ("preparing per frame") are within 0.2-0.5 ms
of vw-log1 (medians 4.5 / 16.4 / 7.7 against 4.3 / 16.2 / 7.2). Held time in usual frames is the same (84 against 82 ms
summed). "behind" in frames over 100 ms rose (264 against 140). [I] Nothing points at fix 2 (it acts only during a
save). The sizing line does add work on the line thread: one take of the log's lock per step, while the line's own
state lock is held (`behind.rs` `step`, `waitlog::heads`), and a 30-s prune of up to 200,000 counters under the log's
lock. Not measured; a same-build A/B with `VICTORY_WAIT_LOG` off/on would tell. The diagnostic should stay off in
timing runs.
