# VIctory: working fork for Direct3D 12 (RTX 5080 test PC)

A Rust compatibility layer that runs an Xbox Series game dump on Windows through Direct3D 12. This
repository is a personal working tree, tuned on one PC: Ryzen 7 5800X3D, RTX 5080, 64 GB RAM, Windows 11.

**This repository contains no game files, code or assets.** You need your own copy of the game and
must dump it yourself. It is not affiliated with or endorsed by the game's developer or publisher.

Licensed GPL-3.0-or-later. See [LICENSE](LICENSE).

## What this is

The layer loads the title's original x86-64 image, implements the Xbox system API surface it imports,
and translates its Direct3D 12.X command streams and GPU memory onto host Direct3D 12.

The goal of this fork is to make the game tell the layer when it writes memory. The game's own writer
functions get hooks that feed a "ledger", instead of the layer discovering writes with write-watch
queries and guard pages. It is a function-by-function port of the renderer's memory layer.

Target: 30 rendered frames a second (33.3 ms a frame), without frame generation and without lowering
the game's graphics settings. **Not reached yet.**

## Status

Measured at round 30b (diagnostics build, 960x540 bench window):

- Series S profile: about 41 ms a frame indoors.
- Series X profile: about 52 ms a frame indoors, about 62 ms a frame in the open world.

Port status:

- Told at submit, working on both test saves: the constant pool, descriptors and views.
- Still discovered by the layer: the FidelityFX upscaler DLL's upload buffer, some long-lived pool
  blocks, cached GPU memory writers, and one fixed region (round 31, in progress).

Known open defects:

- Character eyes can look glowing or clouded in one indoor scene.
- The card-side check occasionally reports short, still unexplained bursts of unmarked memory.

## What has been done in this fork

All figures are frame times on the test PC, measured with the diagnostics build. Run-to-run noise between
phases is about 2 to 2.5 ms, so smaller differences are not counted as gains.

The port (game tells the layer about its writes):

- Hooks on the game's copy routines and on its "allocate and copy constants" path feed a ledger of exact
  written ranges. The constant pool, descriptors, views and the first ring entry no longer need discovery.
- Told at submission: what each command list binds over pool blocks is told before the refreshes run, with
  a re-bind tell for long-lived blocks rewritten in place. The staleness check reads zero stale pool ranges
  on both test saves.
- A writer probe that makes a chosen buffer read-only for a frame and logs each writer's stack. It
  identified the upscaler DLL as the writer of the last old-path upload buffer.

Processor time and scheduling:

- Found that the game's job workers, at highest priority, were preempting the layer's own submit and
  translation threads. The layer's chain now runs at time-critical priority with six translation threads.
- mimalloc as the process allocator: about 3.1 ms (measured twice).
- Five submit-path changes (batched spares, fresh opens, heap sync at submit, held pages, bury aside): about
  1 to 2.4 ms together.
- Together ("stage 1"), against the previous candidate build: Series S indoors 47.3 to 40.9 ms, Series X
  indoors 58.8 to 52.3 ms, Series X open world 70.4 to 61.6 ms.

Picture fixes:

- Stray flying quads in the open world: memory written by the GPU was being skipped by compare-before-send;
  such memory is now marked unknown.
- Exploding character meshes: the skinning palette pool is now told at the write, not at frame end.
- Water and horizon artifacts: four shader-translation fixes ported from foxhound.
- A corrupted strip at the bottom of the picture on the Series X profile on NVIDIA.

Measurement and checking tools:

- Same-run A/B of any switch (`VICTORY_AB`), a told check that compares told ranges with the real memory,
  and a card-side check that compares what the card holds with the game's memory.
- Knockout experiments that remove one stage at a time to find its ceiling. They showed the frame waits on
  two serial stages (the submit thread and draw translation) and that the game alone makes a frame in under
  17 ms.

Tried and not kept, or no measurable gain: changing the game's submit batching, keeping the write-combined
arena in place in card memory (runs correctly, no frame gain shown), link-time optimisation, and several
view and table caches.

## Layout

- `Cargo.toml`: workspace (`crates/*`, `apps/*`, `xtask`). `tests/fixtures` is excluded and built on demand.
- `apps/victory`: the `victory` command-line front end (its manifest: "inspect, census, convert, run").
- `crates/victory-core`: shared plumbing: configuration, paths, the asset-policy guard, logging.
- `crates/victory-formats`: platform-level data formats: texture layouts, compressed textures, audio codecs.
- `crates/victory-game`: everything specific to the title: its containers, build identities, patches.
- `crates/victory-gpu`: D3D12.X command streams and GPU memory, translated onto host D3D12. This is where
  the ledger, the chain priority and the allocator switches live.
- `crates/victory-hle`: the layer's implementation of the Xbox system API surface the title imports.
- `crates/victory-loader`: runs the title's original x86-64 image natively inside the process.
- `crates/victory-pe`: read-only analysis of PE32+ images and COFF import libraries.
- `crates/victory-pipeline`: offline conversion of user-supplied game data into host formats, with a
  content-addressed cache.
- `crates/victory-shader`: Xbox shader containers (DXBC/DXIL and precompiled GFX10) to host shaders.
- `xtask`: repository maintenance: asset-policy enforcement and git hooks.
- `tests/fixtures/hle-probe`: a standalone fixture crate built by integration tests.
- `rust-toolchain.toml`: pinned toolchain.

## Experimental switches

All experimental behaviour is behind `VICTORY_*` environment variables, default off. The ones that can be
confirmed in `crates/` at this commit include:

- `VICTORY_LEDGER`: known writes instead of discovered ones. `0` or unset is off, `verify` checks the
  ledger against the guards, `1` uses the ledger (`crates/victory-gpu/src/ledger.rs`).
- `VICTORY_LEDGER_SUBMIT_TELL`: `1` or `verify`. At submission, what the lists bind over pool blocks is
  told to the ledger before the refreshes run (`crates/victory-gpu/src/ledger/submit.rs`).
- `VICTORY_NATIVE_UPLOADS`: the umbrella for the told modes that are safe together, `1` or `2`
  (`crates/victory-gpu/src/ledger.rs`).
- `VICTORY_CHAIN_PRIORITY`: `0` off; `1` runs the threads a frame waits for at highest priority; `2` also
  raises the translating threads and holds the title's threads at highest while on
  (`crates/victory-gpu/src/chainprio.rs`).
- `VICTORY_THIN_THREADS`: number of threads that translate recorded list calls, default 8, range 1 to 32
  (`crates/victory-gpu/src/list/thin.rs`).
- `VICTORY_ALLOC`: the allocator for the process. Unset is the system heap; `mimalloc` selects mimalloc
  (`crates/victory-gpu/src/alloc_pick.rs`, `crates/victory-gpu/src/copystat.rs`).

The lab notes for each round, and the full list of switches with their measurements, are not yet in this
repository. They live outside it for now. Do not treat any switch not listed here as documented.

The `diagnostics` feature adds meters and per-frame logs. Its build is the one used for measuring.

## Building

Toolchain: Rust `1.98.1`, pinned in `rust-toolchain.toml` (target `x86_64-pc-windows-msvc`, with rustfmt and
clippy). The workspace declares `rust-version = "1.88"` and edition 2024. You also need the MSVC C++ build
tools with a Windows SDK (the `mimalloc` crate builds C with MSVC).

Diagnostics build, the one used for measuring:

```powershell
cargo build --offline --locked --profile diag -p victory --features diagnostics
```

Release build:

```powershell
cargo build --release -p victory
```

The `diag` profile is defined in `Cargo.toml` as release code generation; the `diagnostics` feature is
defined in `apps/victory/Cargo.toml`.

## Running needs your own game dump

You must supply your own dump of the game. The layer reads the title's files from the folder you point it
at; the repository does not contain them, and nothing here ships or downloads them. The
`victory` binary's subcommands are `inspect`, `census`, `convert` and `run`. The launcher scripts and
settings used on the test PC are not part of this repository's current tree.

## What is not here

- The game, its dump, its saves, captures, shader caches and analysis databases. None of these are, or
  will be, committed.
- Lab notes and per-round measurements (see Experimental switches above).

## License and lineage

Licensed GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE).

- Based on [VIctory](https://github.com/Marvisak/VIctory) by Marvisak and its contributors: the loader,
  the runtime services, the Direct3D 12 back end and the shader recompiler.
- The earlier README of this tree named [Op-lite/victory-scarlett](https://github.com/Op-lite/victory-scarlett)
  as its upstream, which was itself based on [fxceless/victory-fork](https://github.com/fxceless/victory-fork)
  and Marvisak/VIctory. That attribution is kept here.
- [DexNom/VIctory](https://github.com/DexNom/VIctory): ray tracing fixes, cube gradients, sparse textures.
- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD): the ambient light idea,
  pipeline workers, and work by romainhedouin.
- [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY).
- [myokex/victory-amd](https://github.com/myokex/victory-amd): the guard over every view of a page (with
  Spexivus, joroyt and tightfall), and Joshua Odom's reads into title memory.
- Geckomacabre and cxy0072019-sketch: the texture read-back.
- [readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound) (GPL-3.0-or-later): shader-translation
  fixes, a texture channel-rotation fix and the allocator-selection idea, each marked in the source.
- [mimalloc](https://github.com/microsoft/mimalloc) (MIT), used as an optional allocator.
- [XCL](https://github.com/ivall/xcl) (GPL-2.0-only) was read for how the same title behaves under another
  layer; no code of it is here.

Changes in this fork were made with [Claude Code](https://claude.com/claude-code).
