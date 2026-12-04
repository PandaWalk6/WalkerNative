# Pipelines ahead of play (engineer PB, 2026-12-01)

> **HAZARD (for every engineer): stored unordered static-sampler blobs can band.** Any run whose configuration
> (switches, thread counts, start-up path, build) differs from the one that stored the shared `=graphics` blobs
> (`cache-async-study\pipelines\static-sampler-blobs-v1`) can load pipelines that read through other static samplers
> than their own (posterized light: contour bands on smooth ceilings, blotchy floors). Shown once: `pb-ctl1-s-prison`
> banded on every capture, the same build with the sampler order on was smooth (`pb-ordprime-s-prison`); mechanism
> fits, proof pending (`pipes-diag`). Check: `python fault-sites\tools\pb\bands.py <frame.png>`; over 0.3 on warm frames
> (not the loading screen, which reads ~0.85) marks the run's pictures as not usable. A scan of all 209 captured runs
> since 11-29 found no other banded run (`tools\pb\bandscan.tsv`). Piece 1 (`VICTORY_SAMPLER_ORDER=1`) makes stored
> blobs independent of who made them.

> **CONFIGURATION of PB's runs so far: "run.ps1 base only"** — the base env file plus GRAPHICS_NO_BACK and
> STORE_BESIDE, WITHOUT the switch set other engineers pass (ALLOC=mimalloc, PLACED_NORMAL, the four LDS/LOOPS
> translation switches, CHAIN_PRIORITY=2, NATIVE_UPLOADS, TOLD_*, SPARE_BATCH, FRESH_OPEN, HEAP_SYNC_AT_SUBMIT,
> ASK_HOLD_PAGES, BURY_ASIDE, LEDGER_SUBMIT_TELL, WC_INPLACE, POOL_PULL; THIN_THREADS 4 not 6). An oversight. The
> pb-ctl1 / pb-ordprime / pb-ord1 set is internally consistent; its stability figures describe that configuration only
> and are not comparable with other engineers' runs. Neither is it the owner's (Play-5080-candidate.cmd: play-3070
> defaults without -Fast, plus ALLOC=mimalloc, PLACED_NORMAL, LDS_FIRST_INIT, LOOPS_WAVE, LDS_LOOP_ATOMICS,
> LDS_BOUNDS; no static-sampler blobs).

Job (owner-approved): no graphics pipeline built while the game is played; start from the title's stored pipeline
cache. Owner's rule: "A stable 30fps is just as important as hitting 30fps". [M] measured, [I] inferred, [code] read.

Probes (read-only, mine, in the session scratchpad `pb\`): `probe_cache.py` (finds and unpacks the cache from
shaders.rpf), `probe_match.py` (cache records against our book), `probe_states.py` (blend normalisation on the book),
`firstruns.py` (made/loaded of the first runs of each cache folder). The unpacked cache is NOT kept in the repo.

## 1. Facts

### a. The title's cache [M]
- `shaders.rpf` (411,695,600 B) is RPF9; its table of contents is not plain. The cache is the archive's last 137.5 MB:
  4,205 zlib streams (4,204 x 64 KiB + 1) from offset 274,173,952 to the end, 275,540,780 B unpacked. Magic
  0x09005350, build "0x65F41EDD", driver "930.048.020".
- 25,471 graphics records (0x70 B), 2,693 compute records (0x18 B), 54,576 state/metadata blocks (31.1 MB), 21,522
  native GFX10 programs (240.9 MB). A record: u64 key, two state-block indices, five u64 hashes (graphics), up to 7
  stage slots (code index, metadata index). Graphics slot patterns: pixel+vertex 13,383, pixel+mesh 10,726, mesh only
  1,336, vertex only 24, three slots 2.
- A stage names its source container by the DXBC "HASH" part's digest: in its metadata block (entry 0x43) and in the
  code's first 6 dwords; both agree in all 52,275 stages that have them; 2 have neither.
- Boot burst: the warning logs at powers of two, so 0x1c8 was called 16,384-32,767 times and 0x218 2,048-4,095:
  consistent with one call per record [I].

### b. Our key [code]
- `pipeline/make.rs:194-222`: blake3 over (stage name + 16 hex digits of blake3(container)) per shader in the
  stream's order, then `GraphicsState::describe()` (`pipeline/host.rs:376-405`: blend (8 targets), sample mask,
  raster, depth + bounds, input elements with names, strip cut, topology, all 8 RT formats, depth format, samples),
  after console->PC formats (`host.rs:249-324`) and `integer_targets_unblended` (`pipeline.rs:793`). No root
  signature (ours is derived from the translations). Book entry: `pipeline/known.rs:91-123`.
- From a record: shader identity yes (digest -> container: 49,568/49,584 graphics and 2,689/2,693 compute stages are
  among the book's 19,135 containers; 1,443 graphics records ambiguous: 18,750 digests for 19,135 containers).
  The state: only in the console-native state blocks (not decoded). Variants for bound formats (`make.rs:374-394`)
  are ours, made at draw time, never title pipelines and never in the book.

### c. Does the title create them the ordinary way? [M offline, shader level]
- 25,464 of 25,471 graphics and 2,689 of 2,693 compute records have exactly the shader set of a pipeline of the book
  (which only the title's ordinary creations write, `pipeline.rs:632`). Book: 83,610 pipelines (80,847 graphics),
  15,095 shader sets; 83,050 share a set with some record. Used (early) 3,258: 3,194 share a record's set.
- So seeding the book from the cache adds next to nothing; the cache could only be a SELECTION (28k of 83.6k), and
  that needs the state decoder. Per-run confirmation run prepared, not queued (`pb-meth-1`, section 2).

### d. Builds in play [M, logs]
- Shared warm cache (cache-async-study), per run made / loaded: prison 355-356 / ~1,285; open world 357 /
  1,333-1,406; city 359-398 / 1,352-1,430. Made = static-sampler pipelines in every run (th-crit-s-city 364 of 364):
  ~357 compute (blobs are graphics only, `VICTORY_SAMPLERS_MADE=1` keeps them out of the library) + new graphics
  blobs (city 1-24 per run = the first-met pipelines of 15.8; open world 0-1; prison 0).
- Slow lane: th-crit-s-city at play start (07:30:46) 1,421 pending, 1,419 in the slow lane (2 of 10 makers), made=0
  for the 21 s before play with 2 makers busy; 577 dropped in the first play frame (2,355 ms stall); drained over the
  first 2 min of play. `slow-pipelines.txt`: 2,352 keys, 2,341 of the 3,258 used (graphics 1,358, median 2.7 s cold;
  compute 994, median 3.2 s); a key stays slow for good (`library.rs:960-1000`, note_time only adds).
- The same at every scene's play start (`tools\pb\pbcounts.py`; play = 5 s before result.json's scene_at):
  th-crit-s-city slow lane 1,419 of 1,421 pending, 492 draws/frame dropped in the first play line, 639 pipelines
  began to be dropped in the first 15 s; cc-ab3-s-ow 1,519 / 1,518, 1,672 dropped/frame, 865; r3-pic10off-s-prison
  slow 1,704, 499 dropped/frame, 187. Warm shared cache in all three.
- Fresh caches: bind-s1-warm-prison made 2,225 (1,419 static-sampler) loaded 480; bind-t4-on4-prison (new
  translation) 1,253 / 943; th-pic1 (after warm --used) 507 (378 static-sampler) / 1,264. "Made" = library miss,
  driver-cache hits included.
- Blend normalisation (sunward 2c8e88a idea) on the book: 80,847 graphics states -> 80,843 (used 2,117 -> 2,115).
  Worthless here.

### Why the warm leaves nothing for the game [code]
- `known.rs:214-219` opens the shader cache only ("the pipeline library is not used: what is made here is the
  driver's to keep"); `known.rs:225-252` -> `HostPipeline::new` -> `library::pipeline` has no library (`library.rs:647-652`)
  -> plain create, dropped. Only static-sampler pipelines in blob mode are written (`library.rs:637-641`).
- The driver's disk cache misses static-sampler pipelines across processes: their sampler places follow each
  process's first-make order (`samplers.rs:7-16`, foxhound's measurement). `VICTORY_SAMPLER_ORDER=1` (round 23, in
  main, off, never in a bench env) makes the order the cache's list in every process.

### Owner's launcher [read only]
- `Play-5080.cmd` -> `play-3070.ps1 -GpuProfile RTX5080 -PrewarmIfNeeded -Pipelines`. LIBRARY_SAVE_S unset (0);
  STATIC_SAMPLER_BLOBS unset (only -Fast sets "graphics", line 196; no launcher passes -Fast); SAMPLERS_MADE=1
  (line 161): every static-sampler pipeline, graphics and compute, made fresh every session (seriesx-thin-control
  without blobs: 1,107). -PrewarmIfNeeded: `victory shaders` on a new exe/settings stamp (283-305). -Pipelines: `warm
  --used --jobs 4` (320-325), driver cache only.
- A bad ending loses at most ~20 s of library additions (saved by a maker at most every 20 s, `make.rs:906-917`,
  `library.rs:835`, and at clean exit) and that window's used/slow-list changes; the book flushes every 2 s, blobs at
  once [code, not measured].

### The shared cache's blobs (the lead's question) [code]
- Runs on `VICTORY_STATIC_SAMPLER_BLOBS=graphics` never look a compute blob up: `library.rs` `pipeline()` takes the
  blob path only for `All` or `Only(kind)` of the pipeline's own kind; a compute pipeline is made (as before). So the
  unordered compute blobs the lead's two `=1` demo runs wrote into `cache-async-study\pipelines\static-sampler-blobs-v1`
  are read by nobody on `=graphics`.
- But every `=graphics` run DOES load the graphics blobs of that same folder, and all 3,372 there (graphics from
  every `=graphics` run, both kinds from the `=1` runs) were stored without `VICTORY_SAMPLER_ORDER`: their sampler
  places are their storing process's. That is the bench's state since graphics blobs became its setting; whether any
  pictured graphics pipeline samples wrongly because of it is not established. With pipes-ahead and the order on,
  that folder is never read (`blob_folder_for`).

## 2. Design (go-ahead 2026-12-01: pieces 1 and 2; 3 only if 1 leaves a backlog; 4 undecided)
See the message of 2026-12-01; pieces in order of builds removed: (1) static-sampler pipelines kept across runs with
the sampler order fixed; (2) the warm builds into what the game loads; (3) the slow lane, only if (1) leaves the
backlog; (4) the title's cache as the warm's selection (state decoder), optional; blend normalisation dropped.

### Code (branch `pipes-ahead` from main d80c261, worktree `candidate-5080-pipes`; not pushed, not merged)
- Piece 1, `e3ca07e`: with `VICTORY_SAMPLER_ORDER=1`, stored static-sampler pipelines (`VICTORY_STATIC_SAMPLER_BLOBS`)
  live in `static-sampler-blobs-v1-ordered-<list name>`; a list this tree makes starts with `# list <name>` (parse
  passes it by; older lists are named by a hash of what they hold); a process whose list could not be opened or
  written stores/loads none (`samplers::list_broken`). Without the order: unchanged (folder, warm fingerprint text).
  Tests: `library::tests::blobs_made_without_the_order_are_not_loaded_under_it`,
  `samplers::tests::a_list_is_named_by_its_first_line_or_by_what_it_holds`. Diagnostics line "host pipelines since
  the start: made, loaded, blobs" beside "pipelines pending" (read by `tools\pb\pbcounts.py`).
- Piece 2 (next commit): `victory warm --store` (after the making, one process at a time opens the cache's library,
  makes its share, writes the library; `warm-stored.txt` per fingerprint; `--store-these` hidden); format variants
  noted into the book (`make::variant`); the warm's sampler-order fingerprint uses the list's name, not its bytes
  (a resumed warm is not restarted by samplers added on the way). `make::title_key` factored out. Tests:
  `known::tests::a_real_book_gives_back_its_keys` (with `VICTORY_TEST_BOOK`), `a_variant_comes_back_from_the_book_
  with_its_formats`, `warm::tests::what_is_stored`.

### Own caches (`E:\crash\victory-scarlett-5080-runs\pipes-caches\`, made by `tools\pb\make-cache.sh`)
Book files copied (appended in place); translations, library file, blobs and image dlls hard-linked (only ever
replaced whole, so a replacement in PB's folder leaves the shared file as it was). `ctl-1`: as the bench (library,
unordered graphics blobs). `ord-1`: the same without blobs (the order's folder starts empty).

## 3. Results

**Headline [M]: 58 % of the used pipelines have static samplers** (the first 800 of the 3,258 used, made by `warm`
with the order on: 468 stored as static-sampler blobs). With no blobs, as in the owner's launcher, every one of them
is made again in every session (`VICTORY_SAMPLERS_MADE=1` keeps them out of the library).

- Priming ord-1, chunk 1 (`warm --used --limit 800`, order + `=1`): 800 made in 451 s (8 processes; ms each median
  747, p90 11,593, p99 44,866, most 97,107); list named `06d179def88f50e7` (20 samplers); 468 ordered blobs.
- **Picture: the control banded, the ordered run was smooth, same build** (pb-ctl1 vs pb-ordprime; `tools\pb\
  bands.py` "spiky" of the top quarter, blurred: pb-ctl1 frames 3450/4450/5450/6730 0.810/0.920/0.438/0.897,
  pb-ordprime 0.097/0.078/0.060/0.074; references th-pic1b 0.085, r3-pic10off 0.100, int-pic-base 0.080 at 4450;
  viewed at full size by PB and by the lead). Mechanism (unordered blobs loaded under another process's sampler
  places) fits; proof pending (the sampler-place counter, diagnostics branch).
- **pb-ord1 (the loaded arm, "run.ps1 base only"): NOTHING built in the whole run.** made 0 (static 0, other 0),
  loaded 1,433 from the library, 1,541 from ordered blobs (rejected 0); at play start pending 0, slow lane 0; 0
  pipelines began to be dropped in the first 15 s (the 1,818 draws/frame dropped are the left-out ray-tracing
  resolves, by design); stalls >= 0.5 s: 0 (pb-ctl1 6 / 3.3 s); stability median 45.5, p99 94.6, p99.9 169.5, longest
  338 ms, >100 ms 0.81 % (pb-ctl1 1.92 %), 89 hitches (pb-ctl1 190); all 34 captures warm from frame 1024 (pb-ctl1:
  from 3450); bands.py all 33 frames under 0.3 (mean 0.12; dorm 3450/4450/5450 0.071/0.093/0.104; the highest, 0.25
  at 6730, is a dark foggy cell, viewed: smooth); 0 left out hook, 0 ERROR.
- pb-ordprime (first session with the order; NOT the loaded arm): made 942 (929 static-sampler), loaded 1,421, from
  blobs 612 (stored by warm processes, rejected 0); in play made 579; slow lane at play start 1,696; 679 dropped/frame
  in the first play line; 183 pipelines began to be dropped in the first 15 s; stability median 43.8, p99 118.6,
  >100 ms 1.27 %, 144 hitches, longest 935 ms; 0 left out hook.
- pb-ctl1 (control): made 372 (359 static-sampler compute), loaded 1,419, from blobs 1,181; in play made 251; slow
  lane at play start 1,814; 1,200 dropped/frame in the first play line; 870 pipelines in the first 15 s; warm from
  frame 3450 (~2.5 min of play); stability median 49.5, p99 155.1, >100 ms 1.92 %, 190 hitches, longest 603 ms;
  0 left out hook.
- Dry check (stored blobs read in another process): warm chunk 3 (400 made in 51 s, median 8.4 ms) rewrote 0 of the
  1,602 ordered blobs stored before it (a refused blob is made again and rewritten under its name); pb-ordprime
  loaded 612 stored by warm processes, rejected 0.
- Two title pipelines, one blob: pb-ordprime "saved=929" wrote 921 files; 8 names were written twice in the run. A
  blob's name is the library name, a hash of everything the host description holds (kind, our root signature with
  its static samplers, the translated code, the state's describe(); `library::name`), so two title pipelines that
  reach the same name ask the driver for the same pipeline: either blob serves both. Both writes are whole-file
  renames (last one wins, never a torn file); the driver checks a cached blob against the description it is given
  and refuses a mismatch (then it is made). Not a silent collision [code]; the cost is one extra compile.
- Runs queued (lead's placement): `pb-ctl1-s-prison` (control: ctl-1, =graphics, no order), `pb-ordprime-s-prison`
  (first session with the order: ord-1, order + =1; its counts are reported as such, never as the loaded arm),
  `pb-ord1-s-prison` (the loaded arm). All 480 s, bench-saves, series-s, captures at TH's 31 frames.

- Piece 2's store stage, first exercise (ord-1 chunk 4, `warm --used --store --limit 400`, 58 s): compile phase 400 in
  54 s (median 8.9 ms: mostly loads); "store: 2000 made under 5722c0ad492b2e99, 0 stored before; 400 to store ... 400
  stored in 4 s (0 not stored)". The library file was NOT rewritten (still pb-ordprime's 11:46 save): all 400 were
  already in the copied bench library or static-sampler (blobs), so nothing was added and `save` wrote nothing, as
  designed. A store that writes needs a cache without a library: the first-visit test.
- Priming time for the whole used set under the order (ord-1, 8 processes, alone): 800 in 451 s (cold), 400 in 172 s,
  400 in 51 s, 400 in 54 s (the last two mostly loads of what pb-ordprime had stored); 2,000 of 3,258 done.

### Owner-configuration city trio (queued; the deliverable's numbers)
`pb-own-ctl-s-city` (his six + `VICTORY_STATIC_SAMPLER_BLOBS=off`, cache own-ctl), `pb-own-prime-s-city` (his six +
order + `=1`, fresh ordered folder, cache own-ord, NO offline priming before it: "switched on without priming"),
`pb-own-ord-s-city` (the same, loaded). His six: ALLOC=mimalloc, PLACED_NORMAL, LDS_FIRST_INIT, LOOPS_WAVE,
LDS_LOOP_ATOMICS, LDS_BOUNDS (Play-5080-candidate.cmd).

**Results [M]** (city, his six; pb-own-ctl-s-city was a warm-up, 27 non-static made in play; repeated as ctlb):

| | ctlb (today: no blobs) | prime (order on, unprimed) | ord (loaded from store) |
|---|---|---|---|
| complete / left out hook / ERROR | yes / 0 / 0 | yes / 0 / 0 | yes / 0 / 0 |
| made in play static / other | 992 / ~0 | 1,041 / 5 | 0 / 0 |
| static-sampler made, whole run | 1,554 | 1,507 | 0 |
| library / ordered blobs / rejected | 1,447 / - / - | 1,440 / 55 / 0 | 1,446 / 1,559 / 0 |
| slow lane at play start | 1,752 | 1,704 | 140 |
| dropped pipelines first 15 s | 65 | 641 | 14 |
| stalls >= 0.5 s | 76 / 42.1 s | 25 / 13.4 s | 0 / 0 s |
| median / p99 / >100 ms / hitches / longest | 52.8 / 180.5 / 1.90 % / 199 / 1,013 ms | 53.7 / 117.0 / 1.49 % / 159 / 576 ms | 55.0 / 98.5 / 0.95 % / 103 / 408 ms |
| warm captures from | 4150 (17) | 3450 (20) | 1250 (33) |
| bands.py max on warm frames | 0.114 | 0.068 | 0.100 |

How the test still differs from his play, and whether it could change the counts:
- run.ps1 always adds the bench base file: THIN=1 and its threads, the WC-arena/demand-readback set, NARROW_WRITES,
  etc. (play-3070's -Fast block), which his launcher (no -Fast) does not set. They change CPU load and timing (how
  fast the slow lane drains, stall lengths), not which pipelines a run makes [I].
- `VICTORY_SAMPLERS_MADE=1` and `VICTORY_PIPELINE_WAIT_MS=500`: the same in both (play-3070:161 and :183).
- Cache: his `%LOCALAPPDATA%\victory-scarlett-5080\cache` holds his own sessions' library and used list; the test's is
  a copy of the bench cache. A pipeline his sessions never met but the bench did (or the reverse) would count
  differently; the control's "other made" in play shows whether the copy is as warm as a long-played library.
- Exe: pipes-1 (diag profile with the diagnostics feature, extra log lines) against his `target\ship\release`.
- Saves: bench-saves-city, not his own save.

## 4. Hand-over (kept current)
- **(PB2, 2026-12-01 22:35; PB's session is gone, PB2 carries the lane) The owner's order: "Pipeline store into a
  trial launcher". State in section 5.** Done: `pipes-caches\owner-trial` primed (626 s) and rechecked; verification
  run `pb-trial-s-city` on its copy: **NOT PASSED** (243 made in play, 31 stalls >= 0.5 s; cause: 313 pipelines the
  bench city route needs that his sessions never drew with). The launcher is NOT written to `E:\crash`.
  **(22:45) Lead: option 1 + series-x.**
- **STATE AT THE 23:30 RESTART (PB2, 23:23) — a successor starts here:**
  - `pipes-caches\owner-trial-2` is COMPLETE (primed and checked, 5g). Check: `tools\pb\prime-trial2.log` ends with
    "primed."; its step 4 says "83743 pipelines known, 3836 made before (a806ac3c174e81de), 0 bad; 0 to make";
    `owner-trial-2\pipelines\warm-stored.txt` = 191,800 B (3,836 lines), blob folder
    `static-sampler-blobs-v1-ordered-e5151f99e849f964` = 1,991 files, `host-pipelines.bin` = 66,293,306 B. Nothing may
    run a game or a warm on it (it is what the owner gets).
  - `pipes-caches\owner-trial-2-verify` is a whole, UNUSED copy (27,748 files, 1,501,453,359 B, `copy-trial2.log`):
    `pb-trial2-x-city` was queued 22:44 but never started (the slot went to others); PB2 withdrew it at 23:21 before
    the restart. If `bench-pb-trial2-x-city` exists after the restart, the copy is spent: make a new one with
    `-To ...\owner-trial-2-verify-2` (copy-trial.ps1 accepts `owner-trial(-N)-verify(-N)`) and use that in the Set.
  - Draft launcher (cache line already `owner-trial-2`): `tools\pb\Play-5080-pipes-trial.cmd.draft`. NOT in `E:\crash`.
  - **Remaining before delivery:** (1) run `pb-trial2-x-city` (exact line below); (2) read it: `pb\pbcounts.py`,
    `stability.py`, scratch-free check of stalls vs captures (89 captures cost >100 ms frames: in pb-own-ord 30 of 103
    hitches fell on a capture, no stall >= 0.5 s did), `th\capwarm.py`, `pb\bands.py` on warm frames, ERROR / left out
    hook / "device removed" greps, pictures at full size, and note in which frames 6000-9000 the road markers are black
    or amber (the lead: no run spent on the markers); if series-x draws with pipelines neither used list has, count
    them from `owner-trial-2-verify\pipelines\early-pipelines.txt` after the run (3,836 before) and TELL THE LEAD
    before any second priming; (3) only if it passes (made in play near 0 after the first seconds, 0 stalls >= 0.5 s,
    0 left out hook, 0 ERROR, no device removed, bands < 0.3, pictures right): copy the draft to
    `E:\crash\Play-5080-pipes-trial.cmd` and report with the owner paragraph (the lead's two added sentences: the trial's
    program is main of late November + the store, not his play build with one change; the marker spots come and go as
    in his play build, the store neither causes nor fixes them).
  - **(PB3, 23:31, after the restart; PB3 carries the lane) [M] both caches whole, verify copy unused; `pb-trial2-x-city`
    queued 23:31:35 with the exact line below on `owner-trial-2-verify` (output `tools\pb\run-pb-trial2-x-city.out`).**
    Checks: `prime-trial2.log` ends "primed." after "3836 made before (a806ac3c174e81de), 0 bad; 0 to make"; both
    folders 27,748 files / 1,501,453,359 B, newest file 22:42:39 (nothing wrote after the priming); `warm-stored.txt`
    191,800 B (3,836 lines), blobs 1,991, `host-pipelines.bin` 66,293,306 B, used list 3,836 in both; the 2,001
    `pipelines` files of the copy SHA256-equal to the source's; no `bench-pb-trial2-x-city`; `pipes-1\victory.exe`
    still F65E875D...1054B.
  - **(PB3, 01:05) DONE: `pb-trial3-x-city` PASSED (0 made in play, 0 stalls >= 0.5 s, 0 hook/ERROR/device removed,
    bands < 0.07; 5i). Launcher delivered: `E:\crash\Play-5080-pipes-trial.cmd` -> cache `owner-trial-3`; not
    started. Not verified: the launcher itself (play-3070's own start path), his save and his routes, a driver or
    program update. Spent copies kept as evidence: owner-trial-verify, owner-trial-2-verify, owner-trial-3-verify.
    owner-trial-2 kept (no longer the launcher's).**
  - **(PB3, 00:13) `pb-trial2-x-city` ran: NOT PASSED (5 first-visit pipelines made in play, 3 stalls >= 0.5 s from
    one of them; 0 hook/ERROR/device removed; section 5h). `owner-trial-3` primed with those 5 (5h); the LAST run
    allowed, `pb-trial3-x-city`, queued 00:13 on `owner-trial-3-verify`.** If it passes: deliver the launcher with
    CACHE_DIR = `owner-trial-3`. If not: stop and report (no further priming).
  - Re-queue, exactly (PowerShell, from anywhere; `pb-` is quiet-listed, so it waits for build locks by itself):
    `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 pb-trial2-x-city 600 "VICTORY_ALLOC=mimalloc;VICTORY_PLACED_NORMAL=1;VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_SAMPLER_ORDER=1;VICTORY_STATIC_SAMPLER_BLOBS=1;VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-2-verify;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-pb-trial2-x-city;VICTORY_CAPTURE_FRAMES=1250,1350,1450,1550,1650,1750,1850,1950,2048,2250,2700,2750,2825,3450,3950,4150,4200,4250,4450,4750,4950,5200,5450,5700,5950,6000,6050,6100,6150,6200,6250,6300,6350,6400,6450,6500,6550,6560,6600,6650,6700,6730,6750,6800,6850,6900,6950,6960,7000,7050,7100,7150,7200,7250,7300,7350,7400,7450,7500,7550,7600,7650,7700,7750,7800,7850,7900,7950,8000,8050,8100,8150,8200,8250,8300,8350,8400,8450,8500,8550,8600,8650,8700,8750,8800,8850,8900,8950,9000" -Saves bench-saves-city -ConsoleProfile series-x -Build pipes-1 -Who 'PIPELINE STORE TRIAL 2 - engineer PB2 (Series X, copy of owner trial cache 2)' *> E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\run-pb-trial2-x-city.out`
  - A fresh verify copy if needed (through safe-build): `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Shell powershell -Who 'PB (copy of owner trial cache 2)' "& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\copy-trial.ps1' -From 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-2' -To 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-2-verify-2' -Log 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\copy-trial2b.log'; exit `$LASTEXITCODE"` NEVER run a game or a warm on `owner-trial` itself: it is the owner's trial cache (a re-prime goes
  into a NEW folder). `owner-trial-verify` is spent (the run wrote into it); keep it as evidence.
- Lesson (PB2): a `tail -F` (Monitor) on a log a PowerShell script appends to makes Add-Content fail ("being used by
  another process"); and TaskStop leaves the tail.exe running. Watch safe-build's own output instead.
- Code: branch `pipes-ahead` (worktree `candidate-5080-pipes`): `e3ca07e` piece 1, `cbf941a` piece 2; tests pass
  (30 pipeline tests incl. the real-book key test over 83,610 entries; `warm::tests::what_is_stored`). Build folder
  `pipes-1` = cbf941a (diag profile). Not pushed, not merged. Branch `pipes-diag` (worktree
  `candidate-5080-pipes-diag`, uncommitted, UNBUILT by the lead's decision): `VICTORY_DIAG_SAMPLER_PLACES` (=1 logs
  this process's first-make sampler order; =<ordered blob folder> loads those blobs order-off and counts/names the
  swapped samplers). Build it only if an order-on run ever reads over 0.3 in bands.py (the lead's standing order).
- Tools (`fault-sites\tools\pb\`): `pbcounts.py <label>` (made/loaded/blobs, in play static/other, per 5-s line,
  slow lane at play start, first play line, pipelines dropped in the first 15 s, stalls >= 0.5 s, left out hook),
  `bands.py <png>` (posterization; over 0.3 = banded; the loading screen reads ~0.85), `bandscan.py`, `pbdiff.py`,
  `make-cache.sh` (own caches; book copied, the rest hard-linked: safe, see 3.), `warm.ps1` (TH's with -Store/-All;
  refuses any cache outside pipes-caches).
- Caches (`pipes-caches\`): ctl-1 (prison control), ord-1 (ordered; list `06d179def88f50e7`; chunks 1-3 made 1,600 of
  the 3,258 used; chunk 4 = 400 more with `--store`, the first exercise of piece 2's store stage: check its log
  `tools\pb\warm-ord1-4.log` (UTF-16) for "store: N stored" and that `warm-stored.txt` grew), own-ctl and own-ord
  (owner-configuration city trio).
- Next, in order: (1) read the city trio as each ends: `pbcounts.py`, `stability.py`, `th\capwarm.py`, `bands.py`
  on warm frames (all three must be under 0.3; any ORDER-ON run over 0.3 = stop and tell the lead at once); if the
  control's "other made" in play is not about 0, report it as a warm-up and repeat it once (4 city runs max); (2)
  write the owner paragraph (switches his launcher needs; a session's start against today; the first start after an
  update; "prime offline with warm --used --store under the order, then switch on", with the measured priming time);
  (3) the first-visit test (fresh cache with no library: `warm --used --store` vs `warm --used`, then the city) only
  on the lead's word; (4) open world / prison in the owner's configuration only after the lead has read the city.
- Wording rule until proof: "the ordered run was smooth and the control banded on the same build; mechanism fits,
  proof pending".

## 5. Trial launcher (engineer PB2, 2026-12-01; the owner's order "Pipeline store into a trial launcher")

### a. The launcher: `E:\crash\Play-5080-pipes-trial.cmd`
Line by line against `Play-5080-candidate.cmd` [D]: same `@echo off`, `setlocal`, `VICTORY_DATA_DIR` (his saves),
script (`play-3070.ps1`), `-GpuProfile RTX5080 -Game ... -PrewarmIfNeeded -Pipelines`, the same six `-More` switches,
`%*`, `exit /b`. Different: the two `rem` lines; `PLAY_EXE` = `victory-scarlett-5080-runs\pipes-1\victory.exe`;
one added line `set VICTORY_CACHE_DIR=...\victory-scarlett-5080-runs\pipes-caches\owner-trial-3` (delivered 2026-12-02
01:00 by PB3 after `pb-trial3-x-city` passed, 5i; trial-settings.json still shows cache 1, only the folder differs); `-More` ends with
`;VICTORY_SAMPLER_ORDER=1;VICTORY_STATIC_SAMPLER_BLOBS=1`.
- Cache redirection without editing the script [D]: `play-3070.ps1:88-90` clears inherited `VICTORY_*` EXCEPT
  `VICTORY_CONFIG/GAME_DIR/CACHE_DIR/DATA_DIR`; `:166` sets the default cache only `if (-not $env:VICTORY_CACHE_DIR)`;
  `:254` takes `$cache` (where `launcher-shaders-verified.txt` lives) from the same variable; the program reads
  `VICTORY_CACHE_DIR` before its config file (`victory-core\src\config.rs:88`). The store switches must go through
  `-More` (inherited ones are cleared at :90). Checked with the script's own print-only mode (`-ShowSettings`, exits at
  :258 before any check, prepare step or game): `tools\pb\trial-settings.json` (cache = owner-trial, exe = pipes-1,
  76 settings incl. the eight).
- His launcher's console is **series-x** (`play-3070.ps1:43`, RTX5080 without -NativeDirtyPages); PB's city trio and the
  verification run are series-s (run.ps1). Which pipelines a console profile asks for is not established [I: may differ].

### b. Program: `pipes-1` (cbf941a, diag profile = release code generation + the `diagnostics` feature) [D]
Not a new ship build, because a ship build cannot be verified by the pass criteria: the counters `pbcounts.py` reads
("host pipelines since the start", the pending/slow-lane line, "begin to be dropped") exist only with the
`diagnostics` feature (`pipeline\make.rs:843`, `library.rs:385`, `pipeline.rs:584`). And a cache is primed for ONE
exe: the translation fingerprint includes the build's diagnostics flag (`victory-shader\src\emit\mod.rs:409`) and the
source hash, the warm's done list is keyed by it (`known.rs:202`), the library by the translated code (`library::name`).
So the launcher's exe, the priming exe and the verified exe are the same file: sha256 F65E875D...1054B (the exe of
`pb-own-ord-s-city`). `[profile.diag] inherits = "release"` with no changes (Cargo.toml:80), so against his
`target\ship\release` the difference is the diagnostics code and log lines, not the optimisation. A plus: his trial
sessions' logs (`victory-scarlett-5080-runs\RTX5080-*.log`) carry the pipeline counters, so his own play can be read.
`pipes-1` must not be removed or rebuilt while the trial launcher exists.

### c. Trial cache `pipes-caches\owner-trial`, primed offline (`tools\pb\prime-trial.ps1` through safe-build) [M]
- Step 0, COPY of his play cache's `pipelines` files (book `known-pipelines.bin`/`known-shaders.bin`, which `warm`
  needs to know what a used key is; library `host-pipelines.bin`; used list `early-pipelines.txt`; slow list; empty bad
  list; NOT `warm-done.txt`, whose fingerprints are other exes'): 4 s, every copy equal to its source by SHA256, his
  files' sizes and write times the same before and after. His cache was only read. His book: 83,593 pipelines; his
  used list: 2,066, all in his book (bench: 3,833 used, his 2,066 all among them).
- Environment: exactly the launcher's (`trial-settings.json`), every other `VICTORY_*` cleared.
- Step 1 `victory shaders shaders.rpf --jobs 8`: 267 s (25,712 translations, 863 MB).
- **Step 2, the priming, `victory warm --used --store --jobs 4`: 626 s (10.4 min)** (21:42:33-21:52:59, beside other
  engineers' runs). Fingerprint `9e4398726bb269b4`: 2,066 made, 2,066 stored (`warm-done.txt`, `warm-stored.txt`);
  1,084 ordered static-sampler blobs (list `a0173ef0021a7c15`); library 33,352,780 -> 33,625,652 B ([I] most non-static
  used pipelines were already in his library under the same name: it grew by 0.8 %); slow list 499 -> 577.
- Step 3 `victory shaders` (as -PrewarmIfNeeded runs it at his first start, no stamp yet): 1 s. Step 4 `warm --used
  --jobs 4` (as -Pipelines runs it every start): 0 s. The stamp file is NOT written by us: play-3070 writes it at his
  first start. (The program's own summary lines of steps 1-4 were lost: a reader held the log file.)
- Re-run of steps 3-4 with output kept (`tools\pb\recheck-trial.ps1`, log `recheck-trial.log`): `shaders` "25689
  shaders in the cache, 200 do not translate, 3 s" (195 containers without a vertex/pixel/compute/mesh program, 5 "a
  descriptor read only as data": as always); `warm --used --jobs 4` "83593 pipelines known, 2066 made before
  (9e4398726bb269b4), 0 bad; 0 to make", 1 s: the launcher's own warm has the priming's fingerprint. All 1,093 files of
  the cache's `pipelines` hashed before and after: none changed.
- Verification copy `pipes-caches\owner-trial-verify` (`tools\pb\copy-trial.ps1`, robocopy): 26,805 files,
  1,295,575,566 B, the same count and bytes as the source, 43 s. The trial cache itself is not used by any run.

### d. Verification run `pb-trial-s-city`: NOT PASSED (made in play and stalls) [M]
run.ps1 as `pb-own-ord-s-city` (540 s, bench-saves-city, series-s, -Build pipes-1, his six + order + `=1`, the same 31
capture frames), cache = `owner-trial-verify`. 22:07-22:19.

| | ctlb (today) | prime | ord (PB, bench-derived cache) | **trial (his library + used list)** |
|---|---|---|---|---|
| complete / left out hook / ERROR | yes / 0 / 0 | yes / 0 / 0 | yes / 0 / 0 | **yes / 0 / 0** |
| made in play static / other | 992 / ~0 | 1,041 / 5 | 0 / 0 | **132 / 111** |
| made, whole run | | | 0 | **271** |
| library / ordered blobs / rejected | 1,447 / - / - | 1,440 / 55 / 0 | 1,446 / 1,559 / 0 | **1,041 / 1,116 / 0** |
| slow lane at play start | 1,752 | 1,704 | 140 | **0** |
| dropped pipelines first 15 s | 65 | 641 | 14 | **32** |
| stalls >= 0.5 s | 76 / 42.1 s | 25 / 13.4 s | 0 / 0 s | **31 / 17.2 s** |
| median / p99 / >100 ms / hitches / longest | 52.8 / 180.5 / 1.90 % / 199 / 1,013 | 53.7 / 117.0 / 1.49 % / 159 / 576 | 55.0 / 98.5 / 0.95 % / 103 / 408 | **58.1 / 146.0 / 1.74 % / 168 / 977** |
| warm captures from | 4150 (17) | 3450 (20) | 1250 (33) | **1024 (all 33)** |
| bands.py max on warm frames | 0.114 | 0.068 | 0.100 | **0.073** |

- Why: coverage, not the priming. The run drew with 313 pipelines his used list does not hold (verify copy's used list
  after the run: 2,379 = his 2,066, none dropped, + 313); 305 of the 313 were in his book (the title created them but
  his sessions never drew with them), 306 are in the bench's used list; his book grew by 9. Loads (library 1,041 +
  blobs 1,116 = 2,157) cover his 2,066 [I: arithmetic, not key by key]. All 31 stalls fall within 6 s of pipelines
  made in play (`made=` lines), each ~0.5 s = `VICTORY_PIPELINE_WAIT_MS=500`.
- The bench route is a first visit for those pipelines; whether his own play (series-x, his save) meets pipelines
  outside his used list is not measured. The median (58.1 vs 55.0) is not comparable: the stalls put the trial's
  timeline ~100 frames ahead (it reached the road scenes earlier; fewer draws, more dropped) [I].
- Pictures [M, viewed at full size]: 1250, 1450, 3450, 4450, 6960, 8192 right. Frame 1350 all black (1,586 B): the cut
  between the fly-over and the street, reached earlier when the start stalls (pb-own-prime 1350 and pb-own-ctl 1450 are
  the same 1,586-B black frame). Opaque black ovals on the road at 6960 and 8192 (beside normal orange road markers):
  ALSO in `pb-own-prime-s-city` 8192 (same pipes-1, PB's cache, no trial cache), so not from the store; whether the
  owner's play build shows them is not checked.

### e. State: the launcher is NOT in `E:\crash` (the run did not pass); waiting for the lead
- Draft (checked: `fc` against the candidate shows only the header, PLAY_EXE, the CACHE_DIR line and the two switches;
  all five paths exist) is in PB2's scratchpad, text as 5a.
- Sized option (not run: a configuration nobody has run): add the bench's used pipelines to the trial's used list
  before priming: 1,770 bench used not in his, 1,620 of them in his book (makeable); they cover 300 of the 313 the run
  lacked. Estimated +~8 min priming [I: 626 s per 2,066], then a fresh copy and one more city run.
- **The lead's decision (22:45): option 1 into `owner-trial-2`, verified on series-x (`pb-trial2-x-city`); the road
  marker spots are not to hold the launcher (the owner: in his own play build the markers "are working on and off").**

### g. Trial cache 2 `pipes-caches\owner-trial-2` (the lead's option 1; `tools\pb\prime-trial2.ps1`, log `prime-trial2.log`) [M]
- Copy of his `pipelines` files as before (1 s, SHA256-equal, his files unchanged). Step 0b `tools\pb\union-used.py`:
  used list = his 2,066 (his order, first) + the bench's 1,770 he lacks = 3,836 (the bench's list at 22:32, kept as
  `bench-early-snapshot.txt`; his 2,066 are all in it); the 150 of those not in his book appended to the book copy from
  the bench's book with the 2 shader containers they name (book 83,593 -> 83,743; read back: old records unchanged,
  every used key in the book, every shader present). The bench cache only read.
- shaders (cold) 207 s; **`warm --used --store --jobs 4`: 425 s (7.1 min): 3,836 made in 400 s (median 8.9 ms, p99
  5.3 s: many answered by the driver's disk cache after the first priming [I]), 3,836 stored in 25 s, 0 bad**;
  fingerprint `a806ac3c174e81de`; library 66,293,306 B; 1,991 ordered blobs (list `e5151f99e849f964`). The launcher's
  own start steps afterwards: shaders 1 s; warm "3836 made before (a806ac3c174e81de), 0 bad; 0 to make", 0 s.
- `owner-trial` (cache 1) kept as it was.
- **Before `pb-trial2-x-city` (lead's word, 22:45): first run of series-x + his six + the store switches in the bench
  harness**: run.ps1, 600 s, bench-saves-city, -ConsoleProfile series-x, -Build pipes-1, the S base plus the three
  Series X settings of `lead-bench-x-play-city` (WC_ARENA_MB=2199, WC_ARENA_WINDOW=0x22210000,0x6600000, its
  DEMAND_READBACK), cache = a copy `owner-trial-2-verify`, 89 captures (the usual 31 + every 50 from 6000 to 9000).

### h. Verification run `pb-trial2-x-city` (Series X, owner-trial-2-verify; PB3): NOT PASSED, 5 first-visit pipelines [M]
Ran 23:56:58-00:09, after RT2's warm. result.json complete, exit 0, console series-x, exe F65E875D...1054B.
| | **trial 2 on Series X** |
|---|---|
| left out hook / ERROR / device removed | **0 / 0 / 0** |
| made in play static / other (pbcounts) | **4 / 1** (whole run 31; 26 before play; first 12 five-second lines of play: all 0) |
| made in play at (play from 04:57:43 UTC) | +73 s, +176 s, +265 s, +395 s, +405 s (one each) |
| loaded from library / ordered blobs | 1,674 / 1,703 |
| slow lane at play start / dropped pipelines first 15 s | **0 / 0** (the 1,110 draws/frame dropped in the first play line are the left-out ray-tracing resolves; 0 being made) |
| stalls >= 0.5 s | **4 / 2.1 s**: 528+520+515 ms at 112-113 s = the pipeline first dropped 04:58:49 frame 2206 (mesh `MSNC_VS_CascadeShadows_drawskinned...`), made 04:58:56; 546 ms at 513 s on a capture |
| median / p99 / >100 ms / hitches / longest, all frames | 61.4 / 170.5 / 3.96 % / 409 / 546 ms (10,334 frames) |
| the same without capture frames (tight: the present holding the save line) | 61.4 / 148.0 / 3.13 % / 318 / 546 ms (91 hitches on a capture) |
| the same without capture frames (wide: + 0.5 s before each save) | 61.4 / 142.1 / 2.94 % / 284 / 528 ms |
| warm captures | all 92 from 1024 (capwarm: 0 being made at each) |
| bands.py | max 0.083 (8300) on frames 1250-9000, mean 0.047; frame 1024 0.820 (loading screen value) |
- Not comparable with the series-s table (5d): Series X draws more (8,859 draws/frame in result.json vs 7,800) with
  its own arena/readback settings; dense captures (91 in the scored part) add their own >100 ms frames.
- Coverage: the copy's used list 3,836 -> 3,841: **5 pipelines neither used list had**, all already in the book (the
  copy's `known-pipelines.bin`/`known-shaders.bin` byte-equal to trial 2's). The game rewrote the list in its own order.
- Lead's brief step 4: ONE more priming round -> `owner-trial-3` (`tools\pb\prime-trial3.ps1`, log `prime-trial3.log`,
  through safe-build: robocopy of trial 2, used list = trial 2's 3,836 + the 5 appended, `warm --used --store`, the
  launcher's two start steps, then the copy `owner-trial-3-verify`), then ONE more run `pb-trial3-x-city` (same line,
  CACHE_DIR/CAPTURE changed). If that does not pass: stop and report.
- **owner-trial-3 primed [M]** (safe-build 00:10:52-00:12:33): copy 27 s (27,748 files, equal); used list 3,836 + 5 =
  3,841; `warm --used --store`: "3836 made before (a806ac3c174e81de) ... 5 to make", 5 made in 2 s, "5 of 5 stored",
  3 s; launcher start steps: shaders 10 s, warm "3841 made before ... 0 to make", 1 s; "primed.". owner-trial-3:
  27,752 files, 1,501,801,102 B; `owner-trial-3-verify` the same ("copy whole."). owner-trial-2 only read; kept.
- **`pb-trial3-x-city` queued 00:13** (the 4h line with `owner-trial-3-verify` and `captures-pb-trial3-x-city`; output
  `tools\pb\run-pb-trial3-x-city.out`).

### i. Verification run `pb-trial3-x-city` (Series X, owner-trial-3-verify; PB3): PASSED [M]
Ran 00:46-00:58 (waited ~33 min in the queue). result.json complete, exit 0, series-x, exe F65E875D...1054B.
| | trial (S, 5d) | trial 2 (X, 5h) | **trial 3 (X)** |
|---|---|---|---|
| left out hook / ERROR / device removed | 0 / 0 / - | 0 / 0 / 0 | **0 / 0 / 0** |
| made in play static / other | 132 / 111 | 4 / 1 | **0 / 0** (whole run 26, all during loading; every 5-s line of play 0) |
| library / ordered blobs | 1,041 / 1,116 | 1,674 / 1,703 | **1,675 / 1,708** |
| slow lane at play start / dropped pipelines first 15 s | 0 / 32 | 0 / 0 | **0 / 0** |
| stalls >= 0.5 s | 31 / 17.2 s | 4 / 2.1 s | **0 / 0 s** |
| median / p99 / p99.9 / >100 ms / hitches / longest, all frames | 58.1 / 146.0 / 544.5 / 1.74 % / 168 / 977 | 61.4 / 170.5 / 279.2 / 3.96 % / 409 / 546 | **59.5 / 172.2 / 286.1 / 3.70 % / 401 / 465** (>35 ms 94.7 %, >50 ms 77.4 %; 10,852 frames) |
| the same without capture frames, tight | 58.1 / 145.3 / - / 1.57 % / 151 / 977 | 61.4 / 148.0 / 279.7 / 3.13 % / 318 / 546 | **59.5 / 140.8 / 283.2 / 2.90 % / 310 / 465** (91 hitches on a capture) |
| the same, wide (+0.5 s before each save) | | 61.4 / 142.1 / 258.6 / 2.94 % / 284 / 528 | **59.3 / 135.6 / 280.6 / 2.73 % / 278 / 465** |
| warm captures / bands.py | all 33 / 0.073 | all 92 / 0.083 | **all 92 / max 0.067 on 1350-9000 (mean of all 92 0.059)**; 1024 0.821 and 1250 1.040 are the loading screen's artwork (viewed) |
- Used list 3,841 before and after; book byte-equal to trial 3's: Series X on the bench route drew with nothing the
  trial cache lacks. The remaining hitches are not pipeline builds (0 made, 0 begun to be dropped); their cause is not
  read [I: streaming, captures nearby].
- Pictures [M, viewed: 8 labelled sheets of all 92 + full-size 8300 + full-resolution road crops of 8000-8450 and
  8750-8950]: all right (street, alley, graffiti wall; 1024/1250 loading art; no banding, no missing objects seen).
  Road markers: the double yellow line is in view at 8192-8450 and 8850-8950; its markers are BLACK at 8192, 8200,
  8250, 8300, 8350, 8400, 8450 (dark dots along the line), one dark mark at 8850, too far/blurred to call at 8000-8150
  and 8900-8950; amber in none. An opaque black rounded square at the alley's mouth in 8000, 8150, 8192, 8250-8450,
  8750, 8800, 8850 (the "black ovals" of 5d/5f). The known old fault (5f): not the store.
- **Delivered: `E:\crash\Play-5080-pipes-trial.cmd`** = the draft with `VICTORY_CACHE_DIR=...\pipes-caches\owner-trial-3`
  (draft updated the same; CRLF like the candidate; 1,047 B). `fc /n` against `Play-5080-candidate.cmd`: only the two
  header `rem` lines, `PLAY_EXE` (pipes-1), the added CACHE_DIR line and `;VICTORY_SAMPLER_ORDER=1;
  VICTORY_STATIC_SAMPLER_BLOBS=1` at the end of `-More`. Paths checked to exist: `victory-local\data`, `pipes-1\
  victory.exe` (F65E875D...1054B), `pipes-caches\owner-trial-3`, `victory-scarlett-5080\scripts\play-3070.ps1`,
  `game\game_scarlett_master.exe`. NOT started. `owner-trial-3` is the owner's: no run or warm on it; `pipes-1` must
  stay as it is while the launcher exists.

### f. Black spots at the road markers (beside the double yellow line): not the store [M, viewed at full size]
- Store's switches OFF, same build: `pb-own-ctl-s-city` (pipes-1, his six, `STATIC_SAMPLER_BLOBS=off`, no order) frame
  6960: opaque black blobs at every marker on the double yellow line (enlarged), 8192 dark spots by the line; also
  black in `pb-own-prime` 8192 and `pb-trial` 6960/8192 (switches on). `r3-pic-s-city-off` 7250 (sections-12, blobs
  =graphics, no order) shows the road but too far away to call the markers; `tx-pic-s-city` (T's) is on that road too.
- With the owner's word (on and off in his play build, no store, no textures told): an older intermittent fault; the
  store neither causes nor fixes it. No run spent on it (the lead).
