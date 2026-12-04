# Work in progress

Everything in this folder is **unfinished work that is NOT in the published program** (`build/victory.exe`). Nothing here has passed the checks a published build must pass. It is here so others can read it, not as something to run.

Start with `../FINDINGS-FOR-OTHERS.md`: a short summary of what we measured and what did not work.

| Folder | What it is |
|---|---|
| `notes/` | Our engineering notes, one file per line of work. Raw working documents: they contain dead ends, corrections and paths on our test PC. |
| `source-play/` | Source snapshot of branch `play` (a02d02f): the current play candidate, with DLSS Super Resolution (off by default). |
| `source-rays-dlss/` | Source snapshot of branch `rays-dlss` (4fa8720): the ray tracing work with DLSS. |
| `patches/` | Each open line of work as one patch against branch `chainscan` (5833344), which is fully contained in `source-play/`. |
| `tools/` | Our test queue, benchmark and analysis scripts. They assume our folder layout. |

Patches: `ntex` (texture stalls and the bake fix), `pwait` (pipeline store and loading all pipelines at start), `keep` (sliced texture sweep), `nmlock` (ranged mapping lock), `tstride` (stride table in card memory), `whook` (write-path hooks and census), `tbench` (frozen-frame translation bench).

Not included, on purpose: game files, saves, captures and screenshots of the game, logs, and any NVIDIA file. DLSS needs `nvngx_dlss.dll` from NVIDIA's own DLSS SDK, under NVIDIA's licence; get it there yourself.

Licence: GPL-3.0-or-later, like the rest of this repository.
