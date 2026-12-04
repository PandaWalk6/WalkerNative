#!/bin/bash
# K4: the 20 programs VICTORY_LOOP_LATCH_LANES changes, translated with VICTORY_WAVE_WHY off and on: which form each takes.
cd /e/crash/victory-scarlett-5080-runs
OUT=/e/crash/victory-scarlett-5080-runs/k4-spill
export NO_COLOR=1 VICTORY_HOST_MAX_WAVE=32 VICTORY_LDS_FIRST_INIT=1 VICTORY_LOOPS_WAVE=1 VICTORY_LDS_LOOP_ATOMICS=1 VICTORY_LDS_BOUNDS=1 VICTORY_WAVE_WHY=1 VICTORY_WAVE_PAIRS_FIRST=1
export VICTORY_TRANSLATE_ONLY=$(cat $OUT/latch-changed-hashes.txt)
VICTORY_LOOP_LATCH_LANES= ./planes-12/victory.exe translate --list --jobs 1 /e/crash/game/shaders.rpf > $OUT/latch-forms-pf-off.txt 2>&1
VICTORY_LOOP_LATCH_LANES=1 ./planes-12/victory.exe translate --list --jobs 1 /e/crash/game/shaders.rpf > $OUT/latch-forms-pf-on.txt 2>&1
date > $OUT/latch-forms-pf.log
