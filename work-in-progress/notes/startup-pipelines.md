# Start-up pipelines in city timing runs: why some runs are still making pipelines 45-70 s into play (engineer PC1, 2026-12-02)

[M] measured from logs/files, [D] read from code, [I] inferred. Read-only work: no game, no warm job, nothing edited but this
file. Scripts used (mine, scratchpad): ex.py, pend.py, stat.py, night.py, corr.py; plus `tools\up\warmwin.py` and
`tools\pb\pbcounts.py`.

## 1. The eight cases [M]

All eight used `cache-async-study` (env.txt). How it gets there [D]: `run.ps1:132-135` passes every line of
`bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt` (line 65: `VICTORY_CACHE_DIR=...\cache-async-study`) unless the
run's set names the variable; `scripts\play-3070.ps1:166-171` would only choose a folder when it is unset. So every bench lane shares one folder (library `host-pipelines.bin`, book, `early-pipelines.txt` = used
list, `slow-pipelines.txt`, `static-sampler-blobs-v1`).

"Drained" = first "pipelines pending: 0" after play start (play = scene_at - 5 s, as pbcounts). "Lib" = "host pipeline
library loaded bytes"; "prev" = the previous run of the same build. Made / loaded = the "host pipelines all made" and
"library saved" lines; blobs = "static sampler pipeline blobs used". Static = static-sampler pipelines made (all made fresh
every run, `VICTORY_SAMPLERS_MADE=1`) by play start, of ~366. No bench log has a "made before (hash)" line (that line is
written only by `victory warm`); the list check below uses list sizes and the library's byte count.

| run (build) | lib bytes (vs prev run of build) | early list (prev) | made / loaded / blobs | static done at play | pending / slow lane at play (workers) | made in the 10 s before play | drained | last "being made" line | translated (changed) |
|---|---|---|---|---|---|---|---|---|---|
| up-tm0 (uploads-3) WARM | 89,569,050 (up-on1: 89,270,678, grew) | 3,858 (3,850) | 366 / 1,707 / 1,366 | 366 | 1,224 / 1,534 (10) | 854 | +25 s | +16 s (56) | 3,649 (0) |
| up-tm1 (uploads-3) cold | 89,569,050 (same) | 3,859 | 368 / 1,706 / 1,366 | 295 | 1,564 / 1,975 (10) | 39 | +77 s | +67 s | 3,649 (0) |
| up-tm1b (uploads-3) cold | 89,569,050 (same) | 3,862 | 366 / 1,704 / 1,369 | 178 | 2,076 / 2,074 (2) | 46 | +72 s | +62 s | 3,645 (0) |
| up-tm0b (uploads-3) cold | 89,569,050 (same) | 3,862 (same) | 366 / 1,703 / 1,369 | 235 | 1,703 / 2,081 (10) | 437 | +57 s | +47 s | 3,647 (0) |
| sl-pair1-off (line-2) cold | 89,890,890 (sl-first-on: same) | 3,864 (same) | 366 / 1,706 / 1,369 | 224 | 2,034 / 2,032 (2) | 53 | +78 s | +68 s | 3,646 (0) |
| sl-pair1-on (line-2) warm | 89,890,890 (same) | 3,864 (same) | 366 / 1,705 / 1,369 | 365 | 1,548 / 1,546 (2) | 618 | +31 s | +21 s (56) | 3,652 (0) |
| up-census2 (bench-build-2) warm | 89,122,654 (up-census: 89,098,646, grew) | 3,836 (3,833) | 366 / 1,694 / 1,359 | 364 | 192 / 190 (2) | 519 (1,725 the 10 s before) | +31 s | +22 s (3) | 3,634 (0) |
| sl-pieces (line-1) COLDEST | 89,122,654 (first run of line-1) | 3,836 | 365 / 1,694 / ~1,011 at +80 s | 161 | 1,947 / 2,050 (10) | 173 | not within 200 s (all made at +5 min 29 s) | 473 still being made at +118 s | 3,628 (0) |

- **sl-pieces is not a warm control**: it was the first run of build line-1 (its driver cache folder was created at its start,
  section 2) and is the coldest of the eight.
- Between each warm run and the cold one that followed, nothing in the shared folder that a run reads changed: same library
  bytes (tm0 = tm1 = tm1b = tm0b; pair1-off = pair1-on), early list +0..+3 keys, book 83,774 in all four tm runs, the same
  number of shaders translated (no re-translation), the same made/loaded/blobs at the end. **The cold runs made no more
  pipelines than the warm ones; the same loads took longer.**
- U2's 03:33 rewrite is up-tm1b's own maker save (its "library saved" line at play - 35 s = 03:33:04 local, early 3,862 =
  what it read). Every run rewrites the early and slow lists at its saves; the slow list was last written 09:26:52 by
  sl-first2-on.

## 2. What differs between warm and cold starts

Ruled out [M]:
- List rewritten by another run or a warm job: lists unchanged across each warm-to-cold step (above). The warm jobs used
  other folders (pipes-caches, rays-caches).
- Library grown or replaced: identical bytes across tm0 -> tm1 -> tm1b -> tm0b and pair1-off -> pair1-on.
- Different key from a switch: same translation counts, same totals made/loaded; tm0/tm0b and tm1/tm1b differ only in
  `DE_AFTER`, pair1 only in `LINE_FIRST`, and warm and cold occur on both sides of each switch.
- Run order after a warm job or a rays run: tm1 (cold) came after tm0 (warm) with only th-pr0b (thin-8 prison) between and
  no warm job anywhere from 01:06 to 03:26; census2 (warm) started 5 s after PB2's prime-trial2 warm ended (22:42); tm1b
  (cold) started 1 s after the rays warm warm-s3-2 ended. No consistent sign.
- Outside load or a second game process: `th\machine-up-tm0/tm1-s-city.txt` show 0.1-0.3 processors outside the game and
  one victory.exe; every run started 5-7 s after the previous log ended.
- Time since the 23:26 restart: warm runs at 22:42 (before), 02:54 and 08:41; cold ones in between.

Established [M, D]:
1. **The driver keeps a cache per executable path.** `%LOCALAPPDATA%\D3DSCache\<id>\...VEN_10DE&DEV_2C02...dxcache` (the
   5080's) gets a new folder at the first run of every build folder (creation times = those runs' start times: uploads-1
   00:21:42, uploads-2 01:11:15, uploads-3 01:43:58, uploads-4 05:18:52, uploads-5 05:59:28, uploads-6 06:16:13,
   views-writer-1/-2 07:23:44 / 07:47:47, line-2 08:16:39, line-1 22:19:43, textold-10/-11 23:32:11 / 00:34:06). Every
   first run of a new build drained at +147..+185 s (sl-pieces > 200 s), whatever cache-async-study holds.
2. **"Cold" is the usual state of later runs, not the exception.** Second and later runs of a build drained at +51..+95 s
   (up-dev3-s-ow 93, up-on1-s-city 73, tm1 77, tm1b 72, tm0b 57, up-cbon1-s-city 69, up-both1-s-city 69, sl-pair1-off 78,
   sl-first2-on 72 ...); only up-tm0 (25), up-census2 (31), sl-pair1-on (31) and a few prison runs got under 36 s.
3. **Where the time goes: the same loads at about 20 times the cost, in a lane two workers wide.** About 12 s before play
   the title brings the scene's batch (~1,000 more pending). Warm runs make 520-850 of it in those 10 s; cold runs 39-53
   (tm1, tm1b, pair1-off). In the play tail of tm1 the two slow-lane workers finish ~5 a second (~0.4 s each) where tm0's
   did ~130 a second (~15 ms each); those are blob and library loads (blobs 1,191 -> 1,362 from +20 to +70 s), not
   static-sampler makes (all 366 done by +2 s in tm1). A load that costs 0.4 s is the driver compiling [I].
4. **The amplifier is the slow lane** [D `make.rs:478-495`, `library.rs:925-962`]: a key whose make ever took >= 1 s in any
   run is slow for good, and slow keys no draw has asked for get `workers/4` = 2 of 10 makers. The slow list now holds
   2,821 keys, 2,809 of the 3,866 start-up keys (median noted time 2,888 ms; 420 over 10 s), filled by the first runs of
   new builds. Through the whole ~60 s of loading the pending lines read "workers busy 2 of 12" with 900-2,000 in the slow
   lane: eight makers idle while the start-up set goes two at a time. So a few hundred driver compiles, which ten workers
   would absorb on the loading screen, spill 50-70 s into play (and use CPU there).

Not decided: why the driver compiles ~250 loads in one run of a build and ~0-50 in the next, with identical inputs. The two
most likely:
- **A. NVIDIA's own shader cache is at its size limit and evicting** [I]. The victory.exe family in
  `%LOCALAPPDATA%\NVIDIA\DXCache` (`*a91cd953f4b6..bf.nvph`, shared by every build and every warm job) is 10.5 GiB [M]
  (8 GiB + 512 MiB + 8 x 256 MiB), which fits a 10 GB limit (the setting itself was not read). Each run adds ~366
  static-sampler pipelines that no later run reuses (their sampler places follow each process's first-make order,
  pipelines-ahead 1), and each warm job adds thousands. Predicts: cold or warm whatever the switches and the run order,
  loads that compile, and it ends with a larger NVIDIA shader-cache size (an owner's system setting). Against or open: the
  nvph files' times changed only during warm jobs (03:31-03:32, 04:10-04:12, 08:53), never during the 40-odd bench runs,
  so it is not shown that the bench game writes this family (mapped writes need not update file times).
- **B. The per-run static-sampler order** [I]. The ~366 static-sampler pipelines get a new sampler order each process,
  so whether the driver knows them is a matter of thread timing. Fits: all four warm city runs had 338-366 of them done by
  play start, the cold ones 105-303. Predicts: `VICTORY_SAMPLER_ORDER=1` ends the variation after one run. Against: tm0
  and tm1 finished them 3 s apart (-1 s / +2 s) and tm1's tail is loads, not these. B adds to the cost; it does not
  explain the tail.

## 3. What would make every timing run start warm

- Own cache folder per lane: no help. The layer's inputs were identical in warm and cold runs, and the driver's caches are
  per build or machine-wide, not per folder.
- A warm-up arm in general: not enough (tm1 after warm tm0, same build and scene; sl-pair1-off after sl-first-on).
  **Needed for one case: the first run of every new build folder is never a timing arm** (fact 1).
- Freezing the lists during bench runs: no help (they did not change).
- **Smallest fix to try: `VICTORY_PIPELINE_SLOW=0` in the timing arms' environment** [D: the switch is in main's
  `make.rs:485-490`; the string is in uploads-3, line-2 and uploads-6 `victory.exe` [M]; no run has ever used it]. All ten
  makers then work the start-up set during loading instead of two, whichever of A or B holds. Cost: the slow lane exists
  for first runs of new builds (programs of tens of seconds holding every maker while the title loads), and those are
  excluded by the rule above.
- **Check line for run.ps1** (reads stderr.log after the run; no change to the game): print the "pipelines pending" line
  nearest before play (pending, slow, workers) and "queue drained at +N s" (the first "pipelines pending: 0" after play),
  and flag `COLD START` when N > 30. Whole-run pairs count only when both arms drained by +30 s. Today's "clean" cut at
  +70 s is not clean for cold arms (tm1 had 25 pending at +67 s and drained at +77 s).

## 4. The test: `pc-slow0-s-city` (lead's go-ahead; 10:01-10:13 local; line-2; sl-pair1-off's line + `VICTORY_PIPELINE_SLOW=0`)

What the switch does [D, line-2's source `candidate-5080-line\...\pipeline\make.rs:522-613`]: the slow-lane limit becomes
unlimited, so slow-listed start-up keys go into the ordinary early queue (title creation order) and all 10 makers take
them. Draw-asked and screen pipelines still go first, the slow list is still written, and nothing else reads the
switch. What the slow lane protects (the code's own note, run shaders-1): on a fresh cache (new translator or driver),
start-up programs of tens of seconds held all makers through loading, and the first 1.5 min of play ran at 0.5-1.6 s a
frame with up to 2,900 draws dropped. env.txt differs from sl-pair1-off's only by that switch [M].

| [M] | sl-pair1-off (2 makers in the slow lane) | **pc-slow0 (switch on)** | sl-pair1-on (warmest 2-maker run) |
|---|---|---|---|
| makers busy in loading (pending lines) | 2 (once 6) | 10, then 7 | 2 |
| made in the 10 s before play | 53 | 1,664 | 618 |
| static-sampler pipelines done by play | 224 / 366 | 365 by -15 s | 365 |
| pending / slow lane at play start | 2,034 / 2,032 | **0 / 0** (queue empty from -16 s; a second batch done by -5 s) | 1,548 / 1,546 |
| queue drained | +78 s | **before play** | +31 s |
| frame lines with pipelines being made, +0..+120 s | 14 (6,743 in all) | **0** | 5 |
| pipelines made or loaded after play start | 2,058 | 24 (all in the first 5 s) | 1,572 |
| pipelines whose draws began to be dropped, first 15 s | 625 | **0** | 214 |
| first 120 s from scene_at: mean / p99 / longest; frames >100 ms / >250 / >=500 ms | 45.8 / 97 / 559 ms; 24 / 9 / 4 | **40.7 / 74 / 269 ms; 4 / 1 / 0** | 39.8 / 70 / 240 ms; 7 / 0 / 0 |
| loading (first log line to play) | 60 s | 62 s | 56 s |
| whole run: fps / frame ms / min fps | 28.95 / 34.55 / 19.2 | 28.5 / 35.1 / **8.3** | 28.85 / - / 19.9 |
| stalls >= 0.5 s (whole run) | 4 (2.1 s) | 2 (2.3 s) | 0 |
| ERROR / WARN / device removed / left out hook | 0 / 561 / 0 / 0 | 0 / 558 / 0 / 0 | - |

- The start-up backlog was gone before play: nothing was made in play after +5 s and no draw waited for a pipeline.
- **Something else changed, and its cause is not found:** one 1.7 s stall (with 486 and 607 ms frames beside it) at
  scene_at + 464-469 s (15:10:14-15:10:20 UTC, title frame ~13,450). The 1-s line read 8.3 fps with 0 pending, 0 made and
  0 being made, so pipelines did not cause it. No machine sampler ran beside this run; up-hv1f-s-city (another build) had a
  0.9 s stall at +490 s. Not seen in sl-pair1-off/-on or the tm runs.
- What the slow lane protects did not show: makers were busy in loading only, the loading took 2 s longer than
  pair1-off's (within the 56-63 s spread), and no draw waited. But line-2's driver cache was not fresh (fifth run of the
  build), so this run says nothing about a new build's first run, the case the lane exists for.
- A or B: the test separates neither, because with 10 makers both are absorbed while the game loads. B is shown to be
  part of the load-time work (the static-sampler set, made fresh every run, held the 2 slow-lane makers through loading in
  every cold run; here it was done 15 s before play). B does not explain tm1's slow tail of loads after its static set
  was done; that stays driver-side (A-like) and unproven. Neither is needed for the fix.

## 5. Lines for run.ps1 (fix 3; the lead makes the edit)

Append after the last line (`$mutex.ReleaseMutex()`), so the slot is free before the log is read. Dry-run on five
finished runs (my copy, no file written): tm0 "+25 s"; tm1 "+77 s ... COLD START"; pair1-off "+78 s ... COLD START";
pair1-on "+31 s ... COLD START"; sl-pieces "NOT drained by +300 s ... COLD START". The lines read the log only and write
one line to `bench-<label>\pipelines-at-play.txt`.

```powershell
# (PC1, 2026-12-02) Start-up pipelines: what was still pending when play began and when the queue drained (play =
# result.json's scene_at - 5 s, as pb\pbcounts.py). Over 30 s = COLD START: the run's whole-run timing is not comparable.
try {
    $bd = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
    $res = Get-Content "$bd\result.json" -Raw | ConvertFrom-Json
    $play = [datetime]::ParseExact($res.scene_at.Substring(0, 19), 'MM/dd/yyyy HH:mm:ss', $null).AddSeconds(-5)
    $atPlay = $null; $drained = $null
    foreach ($l in [System.IO.File]::ReadLines("$bd\stderr.log")) {
        if (-not $l.Contains('pipelines pending: ')) { continue }
        $t = ([datetime]::ParseExact($l.Substring(0, 19), 'yyyy-MM-ddTHH:mm:ss', $null) - $play).TotalSeconds
        if ($t -le 0) { $atPlay = $l; continue }
        if ($l.Contains('pipelines pending: 0 distinct')) { $drained = [int]$t; break }
        if ($t -gt 300) { break }
    }
    if ($atPlay -and $atPlay.Contains('pipelines pending: 0 distinct')) { $drained = 0 }
    $p = if ($atPlay -match 'pipelines pending: (\d+) distinct.*?slow (\d+), workers busy (\d+) of (\d+)') { "pending $($Matches[1]) (slow lane $($Matches[2]), makers busy $($Matches[3]) of $($Matches[4]))" } else { 'no pending line before play' }
    $d = if ($null -ne $drained) { "queue drained at +$drained s" } else { 'queue NOT drained by +300 s' }
    $line = "PIPELINES AT PLAY ($Label): $p; $d"
    if ($null -eq $drained -or $drained -gt 30) { $line += " -- COLD START: start-up pipelines were still being made in play; whole-run timing of '$Label' is not comparable" }
    Write-Host $line
    Set-Content -Path "$bd\pipelines-at-play.txt" -Value $line -Encoding utf8
} catch { Write-Host "PIPELINES AT PLAY ($Label): not read ($($_.Exception.Message))" }
```

## Not verified
- NVIDIA's cache-size setting and whether the bench game reads or writes the nvph family; that "loaded" pipelines
  recompile inside the driver (inferred from rates; no per-pipeline timing in the logs).
- `VICTORY_PIPELINE_SLOW=0`: shown in one run of line-2 (section 4); not on a new build's first run (what the slow lane
  protects), not repeated, and the 1.7 s stall at +467 s in that run is not explained.
- The static-sampler order per run (nothing logs it).
