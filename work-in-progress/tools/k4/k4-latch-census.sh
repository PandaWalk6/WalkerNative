#!/bin/bash
# K4: every program of the title translated with planes-12, VICTORY_LOOP_LATCH_LANES off and on (host waves of 32,
# baseline translator switches): which translations change and which no longer translate.
# Output (title-derived, not for the repository): /e/crash/victory-scarlett-5080-runs/k4-spill/latch-*.txt
cd /e/crash/victory-scarlett-5080-runs
# not beside runs compared frame by frame with another run (the decoder pair, the warm water repeat)
NOW=$(powershell.exe -NoProfile -File E:/crash/victory-scarlett-5080-runs/fault-sites/tools/queue-gui.ps1 -Dump 2>/dev/null | head -1)
case "$NOW" in *"pl-bcx-"*|*"pl-wat-aw-2"*) echo "skipped beside: $NOW" > /e/crash/victory-scarlett-5080-runs/k4-spill/latch-run.log; exit 0 ;; esac
OUT=/e/crash/victory-scarlett-5080-runs/k4-spill
mkdir -p $OUT
export NO_COLOR=1 VICTORY_HOST_MAX_WAVE=32 VICTORY_LDS_FIRST_INIT=1 VICTORY_LOOPS_WAVE=1 VICTORY_LDS_LOOP_ATOMICS=1 VICTORY_LDS_BOUNDS=1
date > $OUT/latch-run.log
VICTORY_LOOP_LATCH_LANES= ./planes-12/victory.exe translate --list --jobs 4 /e/crash/game/shaders.rpf > $OUT/latch-off.txt 2> $OUT/latch-off.err
echo "off exit $?" >> $OUT/latch-run.log; date >> $OUT/latch-run.log
VICTORY_LOOP_LATCH_LANES=1 ./planes-12/victory.exe translate --list --jobs 4 /e/crash/game/shaders.rpf > $OUT/latch-on.txt 2> $OUT/latch-on.err
echo "on exit $?" >> $OUT/latch-run.log; date >> $OUT/latch-run.log
