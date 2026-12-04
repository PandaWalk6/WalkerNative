# WalkerNative

A build of the Panda compatibility layer for benchmarks: the program as it was tested, the source it was built
from, and the settings of the measured configuration.

No game files are included. You need your own copy of the game.

## What is here

| Path | What it is |
|---|---|
| `build/victory.exe` | The tested program (Windows x64, diagnostics build). SHA-256 `c32ec82093fefedd5a9c1b29338b668254d806d54d54b0c71537c4d2b42588b4` |
| `source/` | The source tree that program was built from (one snapshot) |
| `benchmark-settings.txt` | The settings of the measured configuration, one `NAME=value` per line |
| `benchmark-settings-series-x.txt` | The three settings that differ for the Series X console profile |
| `benchmark-input-scripted.txt` | The scripted input of our prison test run (off unless asked for) |
| `run-benchmark.cmd` | Sets those settings and starts the program |

## Running it

```
run-benchmark.cmd "path\to\game executable"                      Series S profile, you play
run-benchmark.cmd "path\to\game executable" series-x             Series X profile, you play
run-benchmark.cmd "path\to\game executable" series-s scripted    the scripted replay of our prison test run
```

- **You play by default.** Keyboard and controllers both work. Nothing presses buttons for you: load your save from
  the game's own menu.
- **`scripted`** replays the input of our prison test run (menu presses by frame number, then a fixed walk). It only
  makes sense with the same save, and your own input is ignored while it is on. An earlier version of this package
  had the scripted input on always, which is why the controls did not respond.
- **`series-x`** uses the settings our own Series X test runs used. One 10-minute Series X prison run of this build
  paced at a 33.3 ms median with no freeze after warm-up; it has not been through the full checks on that profile.
  One hand-played Series X prison run of this exact program (529 s counted after warm-up, a single run): 28.1 fps
  average, 29.9 fps median, 1 % low 9.6 fps, 5 % low 14.2 fps, one freeze over 200 ms (875 ms). Like every run here it
  used a 960x540 window (an earlier version of this text said 1920x1080: the larger window had been asked for but the
  settings kept 960x540). The numbers below are Series S.

To build it yourself from `source/` with Rust 1.98.1 (Windows x64, the same diagnostics profile):

```
cd source
cargo +1.98.1 build --locked --profile diag -p victory --features diagnostics
```

Your own build is then `source\target\diag\victory.exe`. `run-benchmark.cmd` starts `build\victory.exe` if it is
there and your own build otherwise.

## What this build is

The combined build plus the fix for the warped shapes and the texture decoder fix:

- title memory read in place and the pool pull (the "combined" configuration);
- card memory shared by section (`VICTORY_SECTION_CARD=1`), which removes the warped shapes seen near characters
  in the prison.
- the BC7 texture decoder fix (the dictionary's indices read from the right place). It corrects how BC7 textures
  are decoded; a dark patch seen on a face with the old decoder is the likely symptom, not yet shown on a matched
  pair. Added in this version of the package.

## Measurements

Test machine: Ryzen 7 5800X3D (8 cores, 16 threads), RTX 5080 16 GB, 64 GB, Windows 11. Console profile
Series S, window 960x540, no frame generation, no lowered detail. Frame times are rendered frames from the
present trace, warmed-up stretches only, both runs of a pair cut at the same second.

| Prison scene | Before | After |
|---|---|---|
| Combined configuration against the earlier baseline, median frame (3 pairs) | 41.8 ms | 33.4 ms |
| Shared card memory on top of it, translation threads' processor time a frame (3 pairs) | | 17.2 ms less (standard error 1.9) |
| Shared card memory on top of it, frames over 35 ms (1 verified pair) | 44.3 % | 18.3 % |
| Warped shapes in the doorway shot (frames with shapes / frames looked at) | 16 / 77 | 0 / 93 |

The timing pairs for shared card memory were run on the build before this one, which chose the memory section by
buffer size. This build chooses it by the section's reserved size (`VICTORY_SECTION_CARD_AT=section+297,section+710`);
a check run showed it forms the same group, but this exact program has not been timed. The decoder fix was added after the
timing runs as well; it changes how textures are decoded when they load, not the per-frame work.

This exact program then passed a 7-minute prison check run (Series S): the told check 105 passes and no failure,
the card check 12,620 frames with no mismatch, one memory section chosen, no errors; faces and the doorway shot
looked right in its captures.

## Known open problems

- A freeze of about one second in roughly half of quiet prison runs of the combined configuration. Cause not found yet.
- Rare black marks on walls under heavy machine load (seen in one run of five).
- The player's legs render black for a moment in the prison corridor walk. Seen at the same moment in five runs of
  five, including a run with none of this build's changes switched on (no in-place memory, no pool pull, no shared
  card memory), so it is older than those changes. Cause not found; not yet compared with the console's picture.
- Open world: one check run logged a stale byte in memory outside the shared section; two quiet repeats were clean.
  Not attributed.
- City: one check run flagged writes by the upscaler library that were later confirmed picked up. Not settled.
- The first minutes of a session build pipelines and stutter; the numbers above leave that part out.
- City: raised road markers close to the camera render as flat black blobs on and off (farther away they are right).
  Seen in every build we have, so it is older than this build's changes. Cause not found.
- City: some runs spend the first 45 to 70 seconds of play compiling about 3,860 start-up pipelines, whatever the
  settings. Cause not found; it makes whole-run city timings unreliable, so none are given here.

## In progress, not in this program

Work that has passed its own checks on separate branches but is not merged, so it is NOT in `build/victory.exe` or
`source/` here (state of 2026-12-02):

- The game's uploads told at the write: "told" memory read 36.0 -> 14.8 MiB a frame and second copies of constants
  17,429 -> 5,148 a frame in the city, with memory checks and pictures clean in city, open world and prison for each
  of the two hooks. No valid whole-frame timing yet.
- A pipeline store that builds pipelines ahead and loads them at start: in a 10-minute Series X city test no pipeline
  was built in play and there was no stall of half a second or more. It needs a cache filled on your own machine.
- Fewer buffer creations in play (pools), native descriptor binding (about 5 % less translation thread time in the
  prison, no frame gain measured), and ray tracing through the game's own structure builder (runs at 30 fps in the
  prison on the Series S profile in one off/on pair; picture not yet verified beyond a few views).

## Licence

GPL-3.0-or-later; see `source/LICENSE`. Third-party notices are in the source files that carry them.

## Findings and work in progress (added 2026-12-04)

- `FINDINGS-FOR-OTHERS.md`: what we measured on the Series X profile, what causes the stutters, and what did not work.
- `work-in-progress/`: our notes, tools, source snapshots and patches for work that is **not** in the published program and has not passed its checks. See its README.

The published program is unchanged.
