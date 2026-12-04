#!/bin/bash
# K4: the 1,173 programs of K3's spill scan translated with planes-11, VICTORY_SPILL_LANES off and on (host waves
# of 32, the baseline translator switches): which translations change, and the lane writes unspill leaves.
# Output (title-derived, not for the repository): /e/crash/victory-scarlett-5080-runs/k4-spill/
cd /e/crash/victory-scarlett-5080-runs
OUT=/e/crash/victory-scarlett-5080-runs/k4-spill
mkdir -p $OUT
ONLY=$(grep -o '#[0-9a-f]\{16\}' k3-water/spill-scan.txt | tr -d '#' | sort -u | paste -sd, -)
echo "hashes $(echo $ONLY | tr ',' '\n' | wc -l)" > $OUT/run.log
export NO_COLOR=1 VICTORY_HOST_MAX_WAVE=32 VICTORY_LDS_FIRST_INIT=1 VICTORY_LOOPS_WAVE=1 VICTORY_LDS_LOOP_ATOMICS=1 VICTORY_LDS_BOUNDS=1
export VICTORY_TRANSLATE_ONLY=$ONLY VICTORY_LANE_CENSUS=1
date >> $OUT/run.log
VICTORY_SPILL_LANES= ./planes-11/victory.exe translate --list --jobs 4 /e/crash/game/shaders.rpf > $OUT/off.txt 2> $OUT/off.err
echo "off exit $?" >> $OUT/run.log; date >> $OUT/run.log
VICTORY_SPILL_LANES=1 ./planes-11/victory.exe translate --list --jobs 4 /e/crash/game/shaders.rpf > $OUT/on.txt 2> $OUT/on.err
echo "on exit $?" >> $OUT/run.log; date >> $OUT/run.log
