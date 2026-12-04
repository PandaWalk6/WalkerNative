#!/bin/bash
# tn/replay-strides.sh (engineer TN1, 2026-12-04, lever (a)): the frame tn-rec1-x-city recorded, run again by the
# replay of tstride-1, as recorded against the stride tables ("element strides by view heap slot") moved into card
# memory, turn by turn (--compare), every command timed (--timing detailed). Heavy (the card, ~10+ GB of capture):
# start ONLY through safe-build.ps1.
EXE=/e/crash/victory-scarlett-5080-runs/tstride-1/victory.exe
CAP='E:\crash\victory-scarlett-5080-runs\rec-tn-rec1'
OUT=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/tn
cd /e/crash/victory-scarlett-5080-runs || exit 9
echo "start $(date +%T)"
"$EXE" replay "$CAP" --loops 21 --compare --buffers vram --only-buffers "name=element strides" --timing detailed --top 40 --awake --image "$OUT/replay-strides.png" > "$OUT/replay-strides-1.txt" 2>&1
echo "compare rc=$? $(date +%T)"
# The same frame, lists timed only (less timer cost in the frame time), as a second view of the frame's card time.
"$EXE" replay "$CAP" --loops 21 --compare --buffers vram --only-buffers "name=element strides" --awake --image "$OUT/replay-strides-2.png" > "$OUT/replay-strides-2.txt" 2>&1
echo "lists rc=$? $(date +%T)"
