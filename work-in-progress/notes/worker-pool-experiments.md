# Worker-pool experiments: does reshaping the title's job pools free processors for our serial stages? (2026-11-29)

Engineer P. Tree `candidate-5080-pool\source`, branch `job-pools`: 6a705b5 (config patch, meters), 5726320 (the
title's own per-worker thread-config calls follow the switches). Exe `candidate-5080-pool\victory.exe` (diag profile,
diagnostics feature). Tools: `fault-sites\tools\poolrun.py` (one line per run), `poolfit.py` (whole-run fit).

**Answer.** No. On the quiet machine, none of the shapes (workers 6,4 / 5,3, pools 0+1 pinned to cores 0-5,
title pools lowered with our chain left at its normal priority) moves frame time by more than the baseline's own
run-to-run spread (prison S: range 3.8 ms, sd 1.7 ms at like draws over 4 quiet baselines). One shape is clearly
harmful: pools 0+1 at priority 1 (ABOVE_NORMAL) with `VICTORY_CHAIN_PRIORITY=2`: **+21 ms**. The title never waits for
submission credits (0 waits in every run). Recommendation: ship none; keep the switches off. The one useful fact for
the chain: lowering the title's pools to BELOW_NORMAL with `VICTORY_CHAIN_PRIORITY=0` is at parity with the
time-critical setting (prison -1.8, open world -2.6 ms, both under the spread), so it can replace it if the
time-critical setting is ever a problem (audio, input, the desktop), but it buys no frame time.

## 1. What is patched, and what was verified

**The configs** (`crates/victory-loader/src/job_pools.rs`), .rdata at +0x6188d28, 4 x 0x18 bytes, checked in the exe
file (file offset 0x6187b28, .rdata) and against `ghidra\out\dump-0x146188d28.txt`: pool 0 {6 levels, 8 workers,
priority 2, table null}, pool 1 {6, 5, 2, null}, pool 3 {6, 1, 15, null}, pool 2 {0, 1, -2, null}. At load all 96
bytes are compared with these; if any differ nothing is written (logged). Written with `VirtualProtect` RW and
back, in `apps/victory/src/run.rs` beside the frame-rate patch, before the title's entry point runs.

**Who reads them** (`tools\xref.py` over the exe, rip-relative references): only 0x14221edc0 (lea at 0x14221ee78 /
0x14221ee86 / 0x14221ee97, passed to 0x14582cab0 -> 0x141ad0d60) and 0x145c8fb10 (pool 2). 0x141ad0d60 copies
`levels` and `workers` into the pool object (0x1471bfd00 + pool x 0x40: +0 worker records, +0x14 count), allocates
`workers x 0x40` bytes of worker records from that same count and starts that many workers; each worker stores its
index in TLS +0x530 and its pool in TLS +0x534 (0x14221c1f0). The job loop is a dependency-counted task graph (jobs
that return false are re-queued; no barrier that needs N workers at once was seen), so a lower count is
self-consistent; a higher one is refused by the switch. Not traced: every reader of TLS +0x530 (an array sized by a
constant elsewhere would only see smaller indices when lowering).

**Priority**: 0x141ad0fd0 creates the thread suspended, `SetThreadPriority(cfg+8)`, `SetThreadGroupAffinity`,
resumes. Our `SetThreadPriority` (victory-hle `kernel.rs` `title_priority`) passes 0..2 and 15, turns -15..-2 into
-1. In our ABOVE_NORMAL process (base 10): **2 = HIGHEST (12)**, 1 = ABOVE_NORMAL (11), 0 = NORMAL (10), -1 / -2 =
BELOW_NORMAL (9), 15 = TIME_CRITICAL (15). Our threads: THIN NORMAL (10), submit ABOVE_NORMAL (11); with
`VICTORY_CHAIN_PRIORITY=2` (stage 1) ours go to TIME_CRITICAL (15) and title threads above HIGHEST (pool 3's
worker) are held at HIGHEST; lowering pools 0/1 below HIGHEST is not touched by chainprio.

**Affinity**: 0x141ad0ef0: cpu c >= 0 -> mask `1 << (c & 31)`; -1 -> `[0x1471be5b8] = ~(-1 << nLogical)` (all).
So the title's table can only pin a worker to ONE processor. Our `SetThreadGroupAffinity` (victory-hle
`affinity.rs`) passes masks to Windows unless `VICTORY_AFFINITY=free` (not set in these runs). For a pool-wide mask,
the table holds 24 + pool (mask 1<<24 / 1<<25, no processor on this PC) and our `SetThreadGroupAffinity` puts the
pool's mask in its place. SMT on the 5800X3D: logical 2n and 2n+1 share core n, so 0x0fff = cores 0-5, leaving
cores 6-7 (logical 12-15) to everyone else.

**The title's second say (found in the first run; not in the Ghidra notes).** After the pools start, 0x142240da0
(game init) looks each worker up by name in the title's thread-config table and calls, per worker, 0x1457d7800(pool,
worker, priority) (-> 0x1418be670 on `records[worker].handle`) and 0x1457f5f10(pool, worker, mask) (-> 0x1419afcc0 =
`SetThreadGroupAffinity`), unrolled for workers 0-7 of pool 0, 0-4 of pool 1, pool 2 (both) and pool 3 (mask). So
the creation-time mask and priority are overwritten, and **the workers are not on "any processor"** (as the
critical-thread notes assumed): measured in every baseline, pool 0's 8 workers have mask **0xff** (logical 0-7 =
cores 0-3), pool 1's 5 **0x1f00** (8-12), pool 3 **0x2000** (13), pool 2 0x3fff; the config's priorities are 2 for
pools 0/1. Logical 14-15 (core 7) carry no title job worker. Consequences handled in 5726320 (only with a switch
set): calls for workers a lowered pool no longer has are made 5-byte nops (they would read handles past the pool's
worker records: the only count dependency found), and with `VICTORY_POOL_CPUS` / `VICTORY_POOL_PRIORITY` those calls
get ours. Verified per run in the pool meter's lines (tid, priority, mask as Windows has them, first and 30th line):
masks 0xfff with the pin, priorities 1 / -1 as asked, counts 6/4 and 5/3 (6 and 10 calls nopped). The title also
changes a worker's priority while running (one pool-0 worker seen at 1 instead of -1 on the 30th line).

**Switches** (all off by default: bytes untouched, one log line of the untouched config):
- `VICTORY_POOL_WORKERS=<p0>,<p1>` (1..8, 1..5)
- `VICTORY_POOL_PRIORITY=<p0>,<p1>[,<p3>]`
- `VICTORY_POOL_CPUS=<p0>/<p1>`: `-`, a list (`0-11`: worker i pinned to the i-th, one processor each) or a mask
  (`0x0fff`: every worker may run on any of it).
- `VICTORY_POOL_METER=1` (`victory-gpu/src/poolmeter.rs`, `victory-hle/src/creditwait.rs`): per frame-rate line,
  the title workers' processor time per pool (`QueryThreadCycleTime` on the handles in the pool objects), the
  credit waits (call 0x140006180 at 0x1402a442d timed through an after stub; the out-of-credit kick at 0x1402a43bf
  counted), and processors busy (this process, the whole machine). Its first and 30th lines list every worker's
  tid, priority and mask as Windows has them (the check that the patch landed).

## 2. Runs

All runs: prison save (`-Saves bench-saves`) unless marked, Series S, 200 s, the baseline string of
`ledger-implementation-notes.md` section 32 (stage 1 + `VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1`, told check
off) + `VICTORY_CRIT_METER=1;VICTORY_POOL_METER=1;VICTORY_AB=20,VICTORY_NOOP_PHASE`, alternated (b, config, b, ...).
**Shared machine** (other engineers' games and work around mine; 15.0-15.7 of 16 processors busy): `pool-b1`,
`pool-pin1`, `pool-b2`, discarded from the timing. **Quiet slot** (given by the coordinator from ~21:20;
`pool-w64a` ran as the slot turned over): all the rest.

### 2.1 Frame time at like draws (prison; `poolfit.py`: phase medians on phase index + draws + config; each run's first gameplay phase, the streaming-in transition, left out)

| config | switches on top of the baseline | runs | frame ms vs the 4 quiet baselines | verdict |
|---|---|---|---|---|
| baseline | none | b3 b4 b5 b6 | run effects 0 / -2.7 / -3.9 / -3.5: **range 3.8, sd 1.7 ms** | the noise floor |
| pin | `VICTORY_POOL_CPUS=0x0fff/0x0fff` (pools 0+1 on cores 0-5) | pin2 | -2.0 (se 0.6) | under the spread |
| workers 6,4 | `VICTORY_POOL_WORKERS=6,4` | w64a w64b | -0.7 (se 0.5) | under the spread |
| workers 5,3 | `VICTORY_POOL_WORKERS=5,3` | w53a w53b | -0.9 (se 0.5) | under the spread |
| priority one step down | `VICTORY_POOL_PRIORITY=1,1` (ABOVE_NORMAL) | p1a | **+21.4 (se 0.7)** | **harmful** |
| c0 | `VICTORY_CHAIN_PRIORITY=0;VICTORY_POOL_PRIORITY=-1,-1,-1` (all title pools BELOW_NORMAL, ours normal) | c0a c0b | -1.8 (se 0.5) | under the spread: parity |
| open world, c0 vs baseline | as c0, `bench-saves-mandy`, both with captures | m-b1, m-c0 | -2.6 (se 0.4, phase sd 0.8, one pair) | under the prison spread: parity |

The estimates are against the mean of the 4 quiet baselines; b3 is the slow one (+3.4 over b4-b6). Against b4-b6
alone every config but p1 is 0 to +1.5 ms. Shared-machine runs for reference: b1 43.5 ms @ 5,182 draws, b2 43.5 @
5,124, pin1 46.1 @ 5,446 (+1.9 vs b1/b2).

### 2.2 Counters per frame (run averages over gameplay; `poolrun.py`)

| run | frame median @ draws | submit jobs wall / CPU, idle in line | THIN thread-ms wall / CPU | title workers CPU ms (pool 0 / 1 / 3) | process / machine CPUs busy | worst 1 s, seconds over 60 ms | to gameplay |
|---|---|---|---|---|---|---|---|
| b3 | 46.9 @ 5,512 | 45.6 / 39.8, 0.5 | 179 / 165 | 135 (89 / 33 / 13) | 10.5 / 13.3 | 52 ms, 0 | 55 s |
| b4 | 42.7 @ 5,519 | 42.2 / 35.6, 0.9 | 186 / 170 | 139 (93 / 33 / 13) | 11.2 / 14.7 | 52 ms, 0 | 53 s |
| b5 | 43.2 @ 5,132 | 44.5 / 37.2, 2.8 | 187 / 159 | 156 (103 / 35 / 19) | 11.3 / 14.2 | 129 ms, 5 | 51 s |
| b6 | 43.5 @ 5,094 | 45.3 / 37.4, 6.4 | 198 / 157 | 157 (102 / 34 / 21) | 11.1 / 14.1 | 289 ms, 5 | 51 s |
| pin2 | 42.2 @ 5,102 | 44.9 / 37.2, 8.1 | 194 / 155 | 163 (110 / 31 / 22) | 11.4 / 14.0 | 296 ms, 5 | 52 s |
| w64a | 44.7 @ 4,737 | 45.3 / 37.8, 2.3 | 196 / 164 | 150 (98 / 32 / 20) | 10.6 / 14.9 | 69 ms, 6 | 53 s |
| w64b | 42.5 @ 4,656 | 43.4 / 36.8, 3.8 | 189 / 157 | 152 (98 / 34 / 20) | 11.3 / 13.9 | 583 ms, 6 | 45 s |
| w53a | 44.1 @ 5,498 | 43.0 / 37.5, 0.8 | 186 / 171 | 136 (88 / 34 / 14) | 11.0 / 15.4 | 51 ms, 0 | 49 s |
| w53b | 43.4 @ 4,867 | 43.8 / 37.0, 2.4 | 183 / 160 | 152 (98 / 34 / 20) | n/a | 88 ms, 3 | 50 s |
| c0a | 43.5 @ 4,768 | 42.2 / 37.1, 0.6 | 179 / 157 | 145 (103 / 29 / 14) | 11.3 / 14.6 | 73 ms, 3 | 58 s |
| c0b | 42.5 @ 4,706 | 42.7 / 37.0, 1.8 | 181 / 151 | 147 (102 / 31 / 14) | n/a | 78 ms, 3 | 50 s |
| p1a | **66.1** @ 5,491 | **64.5 / 57.3**, 0.2 | 192 / 167 | 135 (88 / 31 / 15) | **8.1 / 11.6** | 78 ms, **24** | 53 s |
| m-b1 (open world) | 44.4 @ 6,159 | 49.2 / 40.6, 8.8 | 267 / 198 | 144 (84 / 32 / 29) | 11.2 / 14.1 | 1,686 ms (capture on), 5 | 43 s |
| m-c0 (open world) | 43.7 @ 6,303 | 45.7 / 39.6, 2.1 | 241 / 200 | 129 (84 / 28 / 17) | 11.1 / 13.8 | 282 ms (capture on), 2 | 44 s |

- **Submit thread wait vs ready**: the crit meter gives wall minus on-processor inside its jobs (wait and ready
  together): 5.1-8.6 ms a frame in every run (p1 7.2), no config outside the baselines' 5.8-7.9. Not split into wait and ready: the census
  (`schedstate.py`) was not run, to keep its ~1 processor off the timing runs.
- **Credit waits** (the wait at 0x1402a442d, the out-of-credit kick at 0x1402a43bf): **0 in every run**, both saves.
  The submit batching's credits never run out in the bench, so there is nothing to gain there.
- **Title job workers**: 129-163 ms of processor a frame (~3.0-3.6 processors), pool 0 two thirds of it. Fewer
  workers do not lower it (the same work on fewer threads); the pin and fewer workers leave it equal or higher.
- **Machine load** (GetSystemTimes): 13.3-15.4 of 16 logical processors busy even in the quiet slot, our process
  10.5-11.4 of that; the rest is the driver/system, the shader-compiler helper and the desktop. The machine has no
  spare core to give, which is why moving the title's workers does not shorten our chain.

### 2.3 Harm watched

- **p1 (pools 0+1 at ABOVE_NORMAL, chain at TIME_CRITICAL)**: +21 ms. The submit thread's CPU in its jobs rises
  37 -> 57 ms a frame while the title workers' and THIN's CPU stay the same, and the process runs fewer processors
  (8.1 vs ~11). Mechanism not identified. Unlike c0 (no harm), in p1 pool 3's worker and any other title thread at
  HIGHEST (12) outrank pools 0/1. A title thread spinning at HIGHEST on pool 0/1 jobs fits the numbers, but that is a
  hypothesis.
- **Hitches**: the streaming-in transition phase is 40-125 ms mean in the baselines, 44-163 ms in the configs;
  single slow seconds of 129-289 ms in b5/b6 as well as pin2 (296) and w64b (583). One run per config cannot separate
  these from noise. Nothing exceeds what the baselines show, except w64b's 583 ms second (seen once).
- **Loading**: 43-58 s to gameplay in every run; no difference.
- **Audio**: no underrun or starvation lines in any run. The layer logs neither kind, so this proves little.
- **Picture**: open-world captures viewed at full size (baseline frame 4450; c0 frames 4450 and 5950): normal
  geometry, textures, lighting, water and UI. The frames show different moments (timing differs), so this checks for
  breakage only; it is not a pixel comparison. No prison captures were taken (the combination run was dropped).

### 2.4 Not done (dropped at the owner's request as unable to change the recommendation)

The c0+pin combination; pin and a second baseline on the open world; repeats of p1 and pin; the mirror variant
(pinning our chain): chainprio has no affinity, and the critical-thread investigation's `VICTORY_CRIT_ISO` (iso1:
the submit thread alone on a core) already measured +2.2 (se 2.0).

## 3. Recommendation

Ship none of the pool shapes; leave `VICTORY_POOL_*` off (the default). Never lower pools 0/1 alone below the title's
other HIGHEST threads while `VICTORY_CHAIN_PRIORITY=2` holds pool 3 at HIGHEST (+21 ms). If the time-critical chain
setting causes trouble elsewhere, `VICTORY_CHAIN_PRIORITY=0;VICTORY_POOL_PRIORITY=-1,-1,-1` is a measured
replacement at frame-time parity (prison and open world). Processor time for the serial stages has to come from
doing less work per frame, not from moving the title's workers: the title already keeps its job workers off logical
14-15, and the rest of the machine is busy.

Not verified: the wait vs ready split of the submit thread (no census); every reader of the worker index (TLS
+0x530) when counts are lowered (four lowered-count runs ran cleanly to the end); the p1 mechanism; Series X; the open
world beyond one pair; audio beyond the absence of log lines.
