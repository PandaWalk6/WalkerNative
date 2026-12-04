# What we learned running the Series X build through the Victory layer

Written 4 December 2026. Notes from one team's work on a fork of the Victory compatibility layer (host: Direct3D 12 on Windows). Everything here was measured on one PC: Ryzen 7 5800X3D, RTX 5080 16 GB, 64 GB RAM, 2560x1440 output, Series X profile only, no frame generation.

How to read it:

- **Measured** means we ran it and have the numbers. **Reading** means we concluded it from code or logs and have not proven it with a run.
- Switch names such as `VICTORY_HASH_WORDS` are environment switches in our fork. Some exist upstream, some are ours. Treat them as names for ideas, not as things your build has.
- Numbers are from our machine and our route through the city. Yours will differ. The ratios and the causes should carry over.
- Status: we do **not** have a steady 30 fps in the moving city yet. Typical native rate on our city route is about 20 to 26 fps, typical frame 33.5 to 41 ms.

---

## 1. Where a frame's time goes

The layer's pipeline is: the game's own threads record command lists, six translation threads turn them into host commands, one submit thread sends them, and helper pools do copies.

On a moving city frame (median about 40.6 ms):

| Part | Time per frame |
|---|---:|
| Submit thread | 21.2 ms |
| Game's main thread | 17.0 ms (11.4 work + 5.5 pacing) |
| Translation of the longest list | 8.9 ms |

Translation in total is about 54,000 to 57,000 calls and 260 thread-ms per frame, spread over the six threads:

- Binding is 80 % of it (211 ms).
- Descriptor tables are 57 % (151 ms). Nearly all of that is tables that contain per-draw buffer views placed in guest memory.
- One indirect mesh draw costs about 13.5 µs on the bench, 9.5 of it in tables.

So the steady cost is binding, not shader work and not texture conversion. Pure texture format conversion was 1.22 thread-ms per frame out of about 26, which is why converting all textures ahead of time is not worth doing.

Shared (unified) memory handling could give about 1 ms now and 4.5 to 5.5 ms at best. It is real, but on our measurements it is not the main bottleneck in the city. The floor we estimate for it is 13 to 15 ms of the submit thread.

The PC is also simply full: 490 to 615 ms of processor time per frame, with 1.5 to 3.5 cores busy on things outside the game (RGB software, audio service, background services). Closing those is free frame time.

## 2. What causes the stutters (measured)

Three different causes, three different sizes.

**Half-second freezes.** A translation thread is waiting for a pipeline that has never been compiled. The wait is capped at 500 ms per attempt (`VICTORY_PIPELINE_WAIT_MS`), and the same unfinished pipeline can charge that wait on several frames in a row. In one moving run, 26 of 33 frames over 300 ms were this. One particle pipeline took 4.3 seconds for the driver to build.

**150 to 350 ms stutters.** Texture work done inside the translation of one list: the heap pass, the early pass, and bake uploads. The biggest single piece is a list blocking, up to one second, on a texture upload that has already started and not finished. That added up to 35 seconds over one run. Creating a new host texture costs about 320 µs each; a new pool heap costs about 95 ms.

**Slow stretches, not single hitches.** In outdoor street views with vegetation the draw count doubles (about 1,850 to 3,700 per frame) and the summed waits of readers on the memory-mapping lock rise about ninefold. Reading: a reader that asks for the whole address space waits behind any writer. Not yet proven to be what holds the frame.

A trap in the logs: a line on the submit thread that looks like "waiting on the card" was, in our case, the submit thread sitting idle waiting for our own translation of one list. A wait at the end of a frame does not mean the graphics card is the limit.

Turning the camera stutters because it brings first-seen textures and first-seen pipelines into view at once. Both causes above fire together.

## 3. Pipelines: compile everything before play

This is the one stutter cause we have fully removed.

- One Series X run creates about 83,580 pipelines.
- All of them can be compiled offline into a store on disk: 74,773 files, about 2.2 GiB, about 20 minutes with 12 processes on our machine.
- Loading every one at start gave 83,236 live pipelines, no device loss, and **zero pipeline waits** during play.

What it costs:

- About 4.9 minutes before the game is playable (the loading gate alone is 219 seconds).
- About 10 GB more process memory.
- About 1.6 GB more card memory. With everything else, we end at 95 % of the card's budget on a 16 GB card. On a smaller card this will not fit as is.

Things that surprised us:

- Zero pipeline waits did not mean zero hitches. That run still had 50 frames over 150 ms, from the texture causes in section 2.
- A "used last time" list is not enough. A new route reaches effects and characters that earlier runs never drew. The game creates many pipeline descriptions during loading, a median of 309 seconds before first draw, but that still does not name every key.
- More compile workers do not fix a single multi-second driver compile.
- A safety net that waits only once per pipeline and then draws without it **loses draws that are only issued once**. In our test a van turned black in 2 of 2 runs and stayed white in the control. Shorter waits that drop one-shot work are a picture bug, not a fix.
- Any change to how shaders are lifted (for example hoisting loads) makes the stored pipelines stale. Decide shader translation first, build the store second.

## 4. DLSS

DLSS at Quality works on the Series X profile: the scene is rendered at 1706x960 and upscaled to 2560x1440.

- About 40,000 upscalings in testing, none failed.
- The upscale costs 0.7 ms, against 0.4 to 0.5 ms for the game's own anti-aliasing.
- In a fair pair of runs both sides held 30 fps with a 33.4 ms median. With DLSS the card was at 71 % and 12.5 GB; without, 82 % and 13.5 GB.

So in a processor-limited scene DLSS does not raise the frame rate. What it gives is card headroom and about 1 GB of card memory back, which matters a great deal for ray tracing (section 5).

Two things to know:

- In our fork the swap-chain priority scan had to be moved off the frame path (`VICTORY_CHAIN_PRIORITY_SCAN=aside`). Without that we got 400 to 950 ms stalls every 64 frames.
- Do not judge DLSS from a run with per-pass timing switched on. The timing itself made the run look card-limited and slower. We made that mistake once.

Open gaps: no fallback if DLSS fails in the middle of a run, and NVIDIA's runtime rewrites the permissions of its model folder under `C:\ProgramData\NVIDIA\NGX\models`.

## 5. Ray tracing

- Hardware ray-traced shadows with DLSS: 20.8 fps through the prison section, with at least 343 MB of card memory to spare throughout.
- The same without DLSS collapses to about 3.4 fps. It happens at a game event near frame 3,300 to 3,450, when free card memory is under roughly 250 to 300 MB.

The collapse is a memory cliff, not shader cost. The timed parts (structure builds, preparation, one shadow pass) come to about 3 ms together. If hardware ray tracing falls off a cliff and stays there, look at card memory margin first.

Known picture problems with our hardware path:

- The canteen is too dark: its background is about 55 % as bright as with software rays, and the console shows the wall lit. Our fault, cause not found yet. Reading: something is treated as an occluder that should not be.
- Colours come out grey where the console is warm orange, in every mode. That one is layer-wide, not ray tracing.
- White faces in a late flashback, possibly from two resolve pipelines missing at first use.

Things checked and ruled out or left open: bursts of alias copies also happen in the healthy software control, so they are not the cause of the collapse. The acceleration-structure arenas grow to 1,168 MB against 333 MB actually held. About 12 % of the game's rehydrated static structures have zero leaves.

Not yet measured: hardware ray tracing in the open city.

## 6. Translation cost, and a way to measure it

Whole-run frame rates were too noisy to judge a 3 % change. Two replays of the same recorded input differed by about 7.7 ms in the median. So we built a **frozen-frame bench**: freeze the game at a point on the route and translate the same frame's lists over and over.

- It resolves about ±1.4 to 1.9 %.
- Bench time is about 0.55 to 0.60 of real in-game time for the same work, so use it for comparing A against B, not for absolute numbers.
- It measures steady cost only. It says nothing about stutter.

What it showed:

| Change | Result on the bench |
|---|---|
| Hash state by machine words instead of bytes (`VICTORY_HASH_WORDS=1`) | −6.7 % translation. Must be set from startup. |
| Remember root descriptors across lists (`VICTORY_ROOT_MEMO`) | −4.7 %. Had a lifetime bug; needs an identity check before trusting. |
| Native binding path, for speed | −1 %, not significant |
| Direct bind, table sharing, view keep, lean slots, list batching | no gain |
| Batching indirect draws by 4 | not worth it |

One-view root descriptors cost 24.7 thread-ms per frame and the addresses repeat about 97 % of the time, yet the per-list cache hits only about 15 %. That gap is the opportunity, estimated at 2 to 4 ms on the longest list. Neither of the two wins above has been confirmed on a moving route yet.

## 7. Guest memory writes

The layer re-checks guest memory because it cannot be sure it was told about every write. We went looking for the writers it is not told about.

- We found exactly **one** real untold writer class: the game's instance writers, which store straight through the GPU view of the memory. Hooking those cut physical misses on view verification from 628 to 445.
- Everything else our census caught was metadata on CPU-side objects, not graphics data.

So "hook every missing write path" turned out to be a short list. Trusting the game's writes instead of re-checking is possible only where every writer is known, and the saving available is the modest one in section 1.

## 8. Textures and memory upkeep

- Clearing a texture's last-used stamp when its copy is released lets later sweeps skip it (`VICTORY_SWEEP_USED_ZERO=1`). Room sweep went from 43 ms average and 70 peak to 24 and 46. This is the cheapest confirmed win we have.
- Cutting the sweep into slices across frames is under test.
- Letting the translator carry on once a texture copy has been submitted, with the consuming queue waiting on the copy's fence, is under test. It targets the biggest texture stall. It has to be judged on pictures as well as timing: a shorter wait with a black or stale texture is a failure.

## 9. Things that did not work

Listed so nobody repeats them.

- **Mirroring the game's descriptor heap index for index.** The driver accepts exactly 1,000,000 shader-visible slots. The game's pool spans indices 330,000 to 1,245,183. It cannot fit.
- **Capping the texture pass at 25 ms.** Long passes fell from 142 to 5, but the backlog moved into bakes, the median got worse, and objects went solid black.
- **Raising or capping the game threads' priority.** No gain.
- **More translation workers, split lists, parallel texture passes.** Nothing that survived a repeat run.
- **Starting a texture upload at the game's copy command** as we first built it. It started zero early uploads, because it looked for descriptors that did not exist yet. The idea is not disproved; the first build of it measured nothing.
- **Copying out of shared memory in place.** Median 34.2 to 34.8 ms, tail mixed. Left out.
- **Purging the allocator.** Nothing shown.
- **Pre-converting all textures.** See section 1.
- **Placing small textures at 4 KiB.** Already done upstream.
- **Wait once per pipeline, then draw without.** See section 3.

## 10. How to measure without fooling yourself

- **Count frames between presents.** The median of five-second fps reports said 29.9 where counting native presents said 26.0. One 100-second stretch inside that run was at 20.9.
- **Report the tail.** Median, 99th percentile, share of frames over 50 and 100 ms. In one run 69 % of the time over budget came from frames under 100 ms, so removing only the big freezes would not have reached 30.
- **A recorded-input replay drifts.** The same recording does not put the camera in the same place twice. Compare at the same landmark and similar draw counts.
- **Diagnostic switches change the result.** Per-pass timing and wide card instrumentation both moved our numbers, the second by using enough memory to change the test.
- **Alternate A and B inside one run, or repeat in reverse order.** Single fast runs misled us more than once.
- **A summed wait across threads is not frame time.** Waits on worker threads overlap. Samples with 0.2 ms and 1,970 ms of summed lock wait had the same 33.3 ms median frame.
- **Exclude loading and the frames around a screenshot save** from timing, the same way on both sides.
- **Someone other than the author looks at the pictures.** About 1 capture in 50 had a black object and 1 to 2 in 100 had tile-shaped dark ground patches. Timing alone would have passed them.

## 11. Build and tooling lessons

- **One build output folder per branch.** With a shared Cargo target folder, crates without a build script were linked from another branch's build. Tests then ran code that was not the code under test.
- **One game run at a time**, with a queue. Two runs at once ruin both timings. Builds beside a timing run also ruin it, so builds need their own windows.
- **Give every line of work a turn.** A plain priority queue starved the lower lines for hours.
- **Long inline shell text can be blocked by antivirus script scanning.** Write the text to a file and append from the file.

## 12. Known picture faults, not yet fixed

- Tile-shaped black or lighter patches on the ground, in about 1 to 2 % of captures. Suspect: tiled lighting, or stale depth maps used for culling. It appears to depend on camera position.
- Black objects from textures that are null at draw time, about 1 in 50 captures. Reading: a bake may be marked as served for a generation it did not actually cover.
- One fully black frame at a specific cut.
- Grey where the console is warm orange (section 5).

Not a fault: the minimap losing its roads while the player is wanted is the game's own look.

## 13. Open questions

1. Does the whole-address-space reader on the mapping lock actually hold frames in dense street views?
2. Why does the hardware shadow path over-darken the canteen?
3. Can the loading gate (219 s) be shortened without giving up "everything loaded before play"?
4. Do the two bench wins (word hashing, root descriptor memo) show up on a moving route?
5. What is in the 55 % of texture staging volume labelled only "other picked by index"?
6. How does hardware ray tracing behave in the open city?
