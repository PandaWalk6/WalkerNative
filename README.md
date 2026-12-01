# WalkerNative

A build of the Panda compatibility layer for benchmarks: the program as it was tested, the source it was built
from, and the settings of the measured configuration.

No game files are included. You need your own copy of the game.

## What is here

| Path | What it is |
|---|---|
| `build/victory.exe` | The tested program (Windows x64, diagnostics build). SHA-256 `2837e229c7503069852b54bbd2b491c1943a0969e154add7523fcf4d3ae48e9b` |
| `source/` | The source tree that program was built from (one snapshot) |
| `benchmark-settings.txt` | The settings of the measured configuration, one `NAME=value` per line |
| `benchmark-settings-series-x.txt` | The three settings that differ for the Series X console profile |
| `run-benchmark.cmd` | Sets those settings and starts the program: `run-benchmark.cmd "path\to\game executable"` for the Series S profile, `run-benchmark.cmd "path\to\game executable" series-x` for Series X |

The Series X launch option uses the settings our own Series X test runs used. This build has not been timed or
checked on the Series X profile; all the numbers below are Series S.

To build it yourself from `source/` with Rust 1.98.1 (Windows x64, the same diagnostics profile):

```
cd source
cargo +1.98.1 build --locked --profile diag -p victory --features diagnostics
```

Your own build is then `source\target\diag\victory.exe`. `run-benchmark.cmd` starts `build\victory.exe` if it is
there and your own build otherwise.

## What this build is

The combined build plus the fix for the warped shapes:

- title memory read in place and the pool pull (the "combined" configuration);
- card memory shared by section (`VICTORY_SECTION_CARD=1`), which removes the warped shapes seen near characters
  in the prison.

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
a check run showed it forms the same group, but this exact program has not been timed.

## Known open problems

- A freeze of about one second in roughly half of quiet prison runs of the combined configuration. Cause not found yet.
- Rare black marks on walls under heavy machine load (seen in one run of five).
- Open world: one check run logged a stale byte in memory outside the shared section; two quiet repeats were clean.
  Not attributed.
- City: one check run flagged writes by the upscaler library that were later confirmed picked up. Not settled.
- The first minutes of a session build pipelines and stutter; the numbers above leave that part out.

## Licence

GPL-3.0-or-later; see `source/LICENSE`. Third-party notices are in the source files that carry them.
