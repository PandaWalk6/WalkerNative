# Knockout ceilings: what the frame would be if a stage cost nothing (round 28K, 2026-11-29)

Status: **interim, current as of 11:50 local**. The indoor prison save is measured in both profiles (Series X: only
the card-off stage ceilings). The open world is not measured. The game slot was handed to the critical-thread
investigation. Section 8 lists the runs still owed, with their exact commands.

## 0. Answer so far

1. **The title is not the limit.** FLOOR knocks out the translation of every draw and the submit thread's stages.
   With it, the indoor Series S frame is **16.0 ms** (n 3, sd 2.3 of the paired difference), with a present wait of
   2.9 ms. That is the title's own limiter, set to 59 fps (16.9 ms) for these runs. So the title, the relay and the
   driver together produce a frame in **<= 16-17 ms**.
2. **Nothing paces frames besides work.**
   - At gameplay frames the frame clock never sleeps (frame waits 0.0 ms in the baseline logs).
   - PRESENT_WAIT lets 3 presents queue instead of 1. The frame changes by +0.1 ms (n 3, sd 0.6), while the title's
     present wait drops to 0.0.
3. **Two saturated walls hold the frame at once.**
   - The `victory-submit` thread is inside `Host::submit` for 38-41 ms of every 42 ms frame.
   - The 4 THIN translation threads are translating for 85-100 % of the frame, all 4 of them.
   - With the card off (EXEC), THIN is at 100 % in *every* phase, with or without submit knockouts.
   - This is why submit-thread fixes that passed their meters did not shorten the frame. Removing every stage of the
     submit thread takes it from 30 to 4.7 ms a frame, but the frame only falls as far as THIN's wall.
4. **Ceilings measured indoors:**
   - all submit stages together, card off: -10.4 ms (Series S) / -14.5 ms (Series X);
   - the card-coupled CPU path (EXEC): -4.4 ms (S);
   - THIN free (no draw translated): -21.5 ms (S). The frame is then the submit thread's fixed part, 19 ms.
5. **Can 30 fps rendered be reached?**
   - **Indoor, Series S: only just.** Two things must both go: most of the submit thread's stages, and the
     card-coupled CPU cost. THIN stays as it is, and with the submit thread idle THIN's own wall is 22.6-32.4 ms at
     5-9k title draws.
   - **Indoor, Series X: not by submit-side work alone.** With the card off and every submit stage gone, the frame is
     THIN's wall: 30.3-33.9 ms. The card-coupled cost (4-6 ms in S) comes on top of that. So THIN itself must get
     3-8 ms cheaper, or scale with threads; run 4 in section 8 decides which.
   - **Open world: not measured.**

## 1. Method

**Build.**
- Source tree: `candidate-5080-knock\source`, a copy of the current state. Every edited file has a `<file>.bak-r28k`
  beside it.
- Built with `--profile diag --features diagnostics` and installed as `candidate-5080-knock\victory.exe` (sha256
  7685B8EB1CDA2445...).
- New module: `crates\victory-gpu\src\knock.rs`.
- Small hooks in `host.rs`, `watch.rs`, `texture.rs`, `draw.rs`, `frame.rs`, `queue\behind.rs`, `list\thin.rs`,
  `ab.rs` and `lib.rs`.

**How a knockout is switched.**
- Every knockout is off by default.
- It can be switched by name through `crate::ab` (`VICTORY_AB=<s>,<VICTORY_KO_..>,..`).
- Or it can be on for a whole run, from the first A/B phase on, through its own variable.
- Each one logs `KNOCKOUT ON/OFF`.
- While off, a knockout costs one relaxed load at each site.

| switch | what is skipped (sites) |
|---|---|
| `VICTORY_KO_REFRESH` | All of `Batch::refresh_front`: planning, clean looks, ask-ahead, the wide jobs and their join. Also `Batch::add`: refreshes between steps, at flushes, in `flush_one`. Textures are still refreshed at their steps. |
| `VICTORY_KO_FILLS` | `Step::Fill` and `Batch::fill` (the per-draw constant snapshots). |
| `VICTORY_KO_TEXTURES` | `texture::Staging::refresh`: in front, at flushes and in the uploads ahead. |
| `VICTORY_KO_CARDCOPY` | `Host::card_before` returns at once. No dirty runs are taken; no staging memcpy; no sync list, CopyBufferRegion, hash passes or compare after the lists; no relay fetches of them. |
| `VICTORY_KO_ASK` | `watch::ask_once`, `ask_ahead` and `ask_once_guarded`. Every `writes_since` (kernel or guards) is answered from the journal as it stands, i.e. nothing new. The descriptor heaps' own askings (`Tracked::take`) are exempt. |
| `VICTORY_KO_HEAPSYNC` | The submit thread's wait for the heaps' round. `SyncedHeaps` is forgotten and the round runs on. |
| `VICTORY_KO_UNDER` | Title bytes under flights' writes (`stale_under_flights`, `settle_stale`). |
| `VICTORY_KO_SETTLE` | The wait for flights whose writes a submission reads (`late_blocked`). |
| `VICTORY_KO_ALL_SUBMIT` | All eight above. |
| `VICTORY_KO_DRAWS[=n]` | At translation, only every n-th draw, indirect draw or dispatch is bound and recorded (n=2). |
| `VICTORY_KO_THIN` | No draw, indirect draw or dispatch is translated. State, copies, barriers and clears stay. |
| `VICTORY_KO_FLOOR` | THIN, plus REFRESH, TEXTURES, CARDCOPY, ASK, UNDER and SETTLE. |
| `VICTORY_KO_EXEC` | The title's submissions are prepared and signalled, but their lists are not given to `ExecuteCommandLists`. The present's own list still runs. |
| `VICTORY_KO_PACE` / `VICTORY_KO_UNCAP=1` | The frame clock's waits end at once. With UNCAP, from the first A/B phase on. |
| `VICTORY_KO_PRESENT_WAIT` | A present may leave 3 presents in the line instead of 1 (`VICTORY_SUBMIT_FRAMES`). |

**A/B helpers added to `ab.rs`.**
- `VICTORY_AB_ORDER=single`: phase 2i+1 has one switch on and even phases have none. So each knockout runs alone
  against its neighbouring baselines.
- `VICTORY_AB_START_DRAWS=1000` with `VICTORY_AB_START_AFTER_S=60`: the phases begin in gameplay, not in loading.
- The phase line now also carries, per present:
  - the title's draws, dropped ones included;
  - the present's wait for the submit thread;
  - the submit thread's time in `Host::submit`, and its number of submissions;
  - THIN's translating thread-ms.

**Analysis and launcher.**
- `tools\kofit.py <label>..` reports two estimates per knockout:
  - paired: the on-phase median minus the mean of its neighbouring off-phases;
  - regression: median ~ title draws + phase index + switches.
- Launcher: `tools\knock-run.sh`.

**Pacing for the runs.** The runs use `VICTORY_FRAME_INTERVAL_MS=33.333;VICTORY_TITLE_FPS=59;VICTORY_KO_UNCAP=1`:
- Menus and loading are paced as before, by our clock at 33.3 ms.
- The title's own limiter and its shortest step are at 16.9 ms. Its per-frame scale stays 1.0 below 60.
- Our clock's waits are gone from the first phase on, so a knockout can show frames below 33.3 ms.
- For frames above 33.3 ms nothing changes: the baseline's frame waits sleep 0.0 ms either way.
- The shipping set is on in every run.

**"Title draws"** counts the title's draw, indirect-draw and dispatch calls, dropped ones included. It measures the
scene's size and is the regressor. The log's "draws a frame" counts draws that ran; it is about half of it.

## 2. Knockouts that cannot be measured with the card running (runs knock-s-in-floor, -bisect, -bisect2)

**What happens with the card on.**
- **REFRESH, ASK or CARDCOPY alone: the card's work explodes on stale copies.**
  - The submit thread waits "on the GPU" for 185-870 ms a frame.
  - Frames are 140-380 ms (median), in 2 of 2 phases each.
- **ALL_SUBMIT:** the submit thread idles (6.8 ms preparing) and the title waits on its fences instead: 200 ms frames.
- **HEAPSYNC:** 450 ms frames, from half-mirrored descriptors.
- **FILLS, right after HEAPSYNC:** device removed (0x887A0006). Run knock-s-in-floor also lost the device at
  ALL_SUBMIT.

**So every stage ceiling is measured with `VICTORY_KO_EXEC=1` for the whole run.**
- The card runs none of the title's lists, so stale data cannot slow it.
- The ceiling of a stage = frame(EXEC) - frame(EXEC + stage).
- EXEC's own ceiling is measured against the normal frame.

**What is safe with the card on.**
- Dropping draws (THIN, DRAWS, FLOOR) and EXEC: they remove work rather than feed the card garbage.
- UNDER, SETTLE and TEXTURES did no harm with the card on (10 s each), but they are not measured yet (section 8).

## 3. Indoor prison save, Series S profile

### 3a. Card on

Run knock-s-in-floor2: 20 s phases, 30 good. Baseline median **42.1 ms**, sd 3.9, n 15, about 7.95k title draws.

Meters while off, per present: wait 18.6 ms, submit 39.1 ms, THIN 156 thread-ms.

| knockout | n | on median | paired (on - neighbours) | regression | meters while on (per present) |
|---|---|---|---|---|---|
| FLOOR | 3 | **16.0** | **-25.3** (sd 2.3) | -26.2 +- 2.2 | present wait 2.9, submit 11.1, THIN 39 thread-ms |
| THIN | 3 | 21.7 | **-21.5** (sd 3.0) | -19.9 +- 2.2 | submit 19.2; the frame is now the submit thread's fixed part |
| DRAWS=2 | 3 | 43.5 | -4.1 (sd 5.5) | -3.5 +- 2.3 | submit 37.9, THIN 138 |
| EXEC | 3 | 38.4 | **-4.4** (sd 2.1) | -4.9 +- 2.2 | submit 30.8 |
| PRESENT_WAIT | 3 | 42.6 | +0.1 (sd 0.6) | -0.3 +- 2.2 | present wait 0.0 |

Run knock-s-in-bisect2 used 10 s phases, in a heavier part of the same replay (about 10k title draws, baseline about
52 ms), with 1 phase each:

| knockout | result |
|---|---|
| FLOOR | 18.5 ms |
| THIN | 27.5 ms |
| DRAWS=2 | -12 ms |
| EXEC | -6 ms |

**The title's own time.** With the card on, the title's present waits 18.6 ms of each 42.1 ms frame, so 23.5 ms are
spent not waiting there. In FLOOR it waits 2.9 ms of 16.0.

### 3b. Card off: stage ceilings on top of `VICTORY_KO_EXEC=1`

Run knock-s-in-stages: 30 good phases. Baseline median 38.0 ms, sd 7.7; the sd is large because the replay goes from
4.1k to 10.4k title draws. Regression residual sd 4.6.

| knockout | n | on median | paired | regression | submit ms on (off 29.9) | THIN busy |
|---|---|---|---|---|---|---|
| ALL_SUBMIT | 3 | 30.7 | **-10.4** (sd 4.7) | -7.8 +- 2.9 | **4.7** | 100 % |
| ASK | 3 | 28.6 | -5.7 (sd 2.7) | -2.5 +- 3.0 | 18.1 | 96-100 % |
| REFRESH | 3 | 32.5 | -2.6 (sd 3.0) | -4.4 +- 2.9 | 17.8 | 100-104 % |
| CARDCOPY | 3 | 40.0 | -1.0 (sd 5.8) | -0.3 +- 2.9 | 25.4 | 94-101 % |
| FILLS | 3 | 39.9 | +1.2 (sd 2.4) | +0.6 +- 3.0 | 28.6 | 94-101 % |

**THIN busy** = translating thread-ms / 4 / frame. It is 100-106 % in every phase of this run, whether the knockout is
on or off.

**THIN's wall with the submit thread idle and the card off** (the ALL_SUBMIT phases):

| title draws | frame |
|---|---|
| 5.0k | 22.6 ms |
| 6.8k | 32.4 ms |
| 9.2k | 30.7 ms |

## 4. Indoor prison save, Series X profile

### 4a. Card on: NOT MEASURED

Run knock-x-in-floor2 was taken off the queue (section 8, run 1).

### 4b. Card off: stage ceilings on top of `VICTORY_KO_EXEC=1`

Run knock-x-in-stages: 30 good phases. Baseline median 45.5 ms, sd 5.0, about 7.1k title draws. Regression residual
sd 4.0.

| knockout | n | on median | paired | regression | submit ms on (off 37.4) | THIN busy |
|---|---|---|---|---|---|---|
| ALL_SUBMIT | 3 | 33.7 | **-14.5** (sd 1.4) | -14.8 +- 2.6 | **5.2** | 99-100 % |
| ASK | 3 | 36.6 | -7.6 (sd 3.4) | -5.9 +- 2.6 | 21.0 | 96-104 % |
| REFRESH | 3 | 37.1 | -4.9 (sd 0.8) | -7.1 +- 2.6 | 21.8 | 101-102 % |
| CARDCOPY | 3 | 43.5 | -4.5 (sd 10.0) | -3.3 +- 2.6 | 30.1 | 100-101 % |
| FILLS | 3 | 48.6 | +0.3 (sd 3.4) | -0.3 +- 2.6 | 35.1 | 95-101 % |

**THIN's wall with the submit thread idle and the card off** (THIN at 99-100 %):

| title draws | frame |
|---|---|
| 5.3k | 30.3 ms |
| 7.1k | 33.9 ms |
| 9.3k | 33.7 ms |

At the same draws, Series X costs more than Series S on both walls:

| meter, with the knockouts off | Series X | Series S |
|---|---|---|
| THIN, thread-ms a frame | 175 | 143 |
| submit, ms a frame | 37.4 | 29.9 |

## 5. Open world (Series S): NOT MEASURED

See section 8, runs 2-3.

## 6. Gap table (indoor; ms; target 33.3)

| scene / profile | now | gap | measured ceilings | what closes it |
|---|---|---|---|---|
| indoor, Series S | 42.1 (card on, this replay; owner's figure 40-42) | 8.8 | EXEC -4.4; submit stages -10.4 (card off); THIN free -21.5 | Both the submit stages (most of ASK and REFRESH) and the card-coupled CPU cost (EXEC). The frame is then THIN's wall, ~29-32 ms: it fits only just. Submit stages alone cannot do it. |
| indoor, Series X | ~54-56 (owner's figure; the card-on run is missing) | ~21-23 | submit stages -14.5 (card off, from 45.5); EXEC not measured (S: 4-6) | Not by submit-side work alone. Card off with every stage gone is THIN's wall, 30.3-33.9 ms. With the card on (~+4-6 ms), THIN must also lose 3-8 ms: cheaper translation, or scaling with threads (run 4). |
| open world, S / X | 53-58 / ~67 | 20-25 / ~34 | none yet | Unknown. THIN's wall grows with draws, so it is expected to bind there too. |

**Notes on the "what closes it" column.**
- Indoor Series S:
  - The submit stages are worth about 10 ms, the card-coupled CPU cost 4-6 ms.
  - THIN's wall of ~29-32 ms is at 7-9k title draws, with THIN unchanged.
  - Submit stages alone (card on) cannot close the gap, because THIN is already at 85-100 %.
- Indoor Series X: the levers for a cheaper THIN are in thin-profile.md:
  - allocation churn, about 31 thread-ms;
  - buffer views, about 25;
  - CBV slots, about 13.5;
  - hashing, about 14.

## 7. The top stages by ceiling, and the mechanism the knockout removed

### 1. THIN translation

Not a submit stage, but the largest ceiling: -21.5 ms (Series S, card on) when no draw is translated. THIN is
saturated in every phase measured.

What the knockout removed:
- `draw::State::draw`, `draw_indexed`, `execute_indirect` and `dispatch` entirely. That is `prepare` and `bind_rest`
  (descriptor tables, `build_slots`, buffer views, CBV slots, root and pipeline sets) and the driver's draw calls.
- Every step those draws queue for the submit thread.

Halving the draws evenly (DRAWS=2) saves only about 4 ms (n 3) at about 8k. The cost follows state changes and tables,
which every kept draw still binds, more than it follows draw calls.

### 2. The submit stages together

ALL_SUBMIT, card off:

| | Series S | Series X |
|---|---|---|
| frame | -10.4 ms | -14.5 ms |
| submit thread, ms a frame | 30 -> 4.7 | 37 -> 5.2 |

| stage | frame, paired (S / X) | frame, regression (S / X) | submit thread, ms a frame (S / X) |
|---|---|---|---|
| ASK | -5.7 / -7.6 | -2.5 / -5.9 | 30 -> 18 / 37 -> 21 |
| REFRESH | -2.6 / -4.9 | -4.4 / -7.1 | 30 -> 18 / 37 -> 22 |

**ASK** is the largest. What it removed:
- every write-watch asking: `NtGetWriteWatch` via `kernel_written`, the submission's one asking, and the askings ahead;
- the guards' work: `guard`, arming again with VirtualProtect under the guards' one mutex, and `Asking::hold`;
- with them, the bytes the refreshes take: the journal says nothing new, so refreshes copy nothing.

**REFRESH** is next. What it removed:
- `refresh_front`'s planning;
- the clean looks (`nothing_new`);
- `ask_ahead`;
- the wide jobs, and the join of their tail;
- the refreshes between steps.

ASK and REFRESH overlap: the submit thread drops by about 12-16 ms with either one. The frame gains less than the
submit thread does, because THIN's wall is just below.

### 3. The card-coupled CPU path (EXEC)

-4.4 ms (Series S, n 3, sd 2.1; -6 in one phase of bisect2). The submit thread goes from 39 to 31 ms.

What it removed:
- `ExecuteCommandLists` of the title's lists;
- everything on the CPU that follows the card's work: the relay's landings and copy-backs ran nearly empty, and
  there were no fence waits;
- the driver's work competing for cores.

The layer cannot drop this cost outright, because the card must run. But the part of it that is CPU work on our side
can go.

### The small ones

- **CARDCOPY:** -1.0 ms (S) and -4.5 ms (X), but with sd 6-10 it is too noisy to rank.
- **FILLS:** about 0 in both profiles.

## 8. What is still unmeasured, and the runs that remain

**How to run them.**
- Command: `fault-sites\tools\knock-run.sh <label> <indoor|open> <series-s|series-x> <switches> [extra]`.
- Defaults: 600 s, 20 s phases, phases from 60 s after the first 1,000-draw frame, single order, and the pacing
  settings of section 1.
- The build is installed and current; runs 1-4 need no rebuild.

| # | label | scene / profile | switches (A/B) | extra (whole run) | what it settles |
|---|---|---|---|---|---|
| 1 | knock-x-in-floor2 | indoor / series-x | `VICTORY_KO_FLOOR,VICTORY_KO_THIN,VICTORY_KO_DRAWS,VICTORY_KO_EXEC,VICTORY_KO_PRESENT_WAIT` | - | Series X: card-on baseline, floor, THIN and EXEC ceilings |
| 2 | knock-s-ow-stages | open / series-s | `VICTORY_KO_REFRESH,VICTORY_KO_ASK,VICTORY_KO_CARDCOPY,VICTORY_KO_FILLS,VICTORY_KO_ALL_SUBMIT` | `VICTORY_KO_EXEC=1` | Open-world stage ceilings, and THIN's wall at 10k+ title draws |
| 3 | knock-s-ow-floor2 | open / series-s | as run 1 | - | Open-world floor, THIN, EXEC |
| 4 | knock-s-in-thin8 | indoor / series-s | `VICTORY_THIN_EXTRA,VICTORY_KO_DRAWS` | `VICTORY_KO_EXEC=1;VICTORY_KO_ALL_SUBMIT=1;VICTORY_THIN_THREADS=8;VICTORY_THIN_BASE=4` | **Does THIN's wall fall with 8 threads once the submit thread and the card are quiet?** Decides between "more THIN threads" and "cheaper translation". |
| 5 | knock-s-in-small | indoor / series-s | `VICTORY_KO_TEXTURES,VICTORY_KO_HEAPSYNC,VICTORY_KO_UNDER,VICTORY_KO_SETTLE` | `VICTORY_KO_EXEC=1` | The small stages' ceilings (not measured at all yet) |
| 6 | (optional) knock-x-ow-floor2 | open / series-x | as run 1 | - | The owner's profile in the open world |

## 9. Confidence and caveats

- **Sample size and noise.**
  - n = 3 phases per knockout per run (single order, 30 good 20 s phases a run).
  - The off-phase sd is 3.9-7.7 ms, because the replay moves between 4k and 10k title draws.
  - The regression residual sd is 3.5-4.6 ms.
  - The paired sds are 0.8-10. CARDCOPY's is 6-10, so it is left unranked.
  - Effects below about 3 ms are not resolved. The floor, THIN, ALL_SUBMIT and EXEC effects are.
- **Stage ceilings are measured with the card off.**
  - They are ceilings of the CPU work. With the card on, the frame also carries the card-coupled cost (EXEC).
  - THIN's wall caps every stage ceiling here; it is the binding limit in every card-off phase.
  - With a cheaper THIN a stage's ceiling would be larger, up to the drop in the submit thread's time: 12-16 ms for
    ASK or REFRESH, 25-32 ms for all stages together.
- **The floor is capped by the title's limiter** at 16.9 ms (VICTORY_TITLE_FPS=59). The true title floor is
  <= 16 ms.
- **The floor could be slightly optimistic.** With draws dropped (THIN, FLOOR), the title may do less work if it reacts
  to GPU results (queries, readbacks).
- The picture is wrong in every knockout phase, by design.
- **"THIN busy" is not pure CPU.**
  - It counts all time inside `translate`: on CPU, preempted, and waiting inside translation (for example on the heap
    lock).
  - So THIN's wall is partly translation work and partly contention with the other ~10 busy threads on 8 cores.
    ALL_SUBMIT shrinks it, because there are fewer competitors.
  - Run 4 separates the two.
