#!/bin/bash
# pfrun.sh <label> <build folder> "<extra NAME=V;...>" [saves] [seconds] [frames]
# Runs the stage-1 baseline + extra switches through fault-sites/tools/run.ps1, own cache, captures.
label="$1"; build="$2"; extra="$3"; saves="${4:-bench-saves}"; secs="${5:-70}"
frames="${6:-1480,1490,1500,1510,1520,1530,1540,1550,1560,1570,1580,1590,1600,1610,1620,1630,1640,1650,1660,1670,1680,1690,1700,1710,1720}"
STAGE1='VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_CHECK=1'
# later NAME=V pairs override earlier ones of the same name
declare -A val; order=()
IFS=';' read -ra pairs <<< "$STAGE1;$extra"
for p in "${pairs[@]}"; do
  [ -z "$p" ] && continue
  n="${p%%=*}"; v="${p#*=}"
  [ -z "${val[$n]+x}" ] && order+=("$n")
  val[$n]="$v"
done
set=""
for n in "${order[@]}"; do
  [ "${val[$n]}" = "UNSET" ] && continue
  set="$set$n=${val[$n]};"
done
set="${set}VICTORY_CACHE_DIR=E:\\crash\\victory-scarlett-5080-runs\\candidate-5080-picfix\\cache;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-$label;VICTORY_CAPTURE_FRAMES=$frames"
echo "$(date '+%F %T') START $label build=$build saves=$saves secs=$secs set=$set" >> "$(dirname "$0")/runs.log"
export NO_COLOR=1
powershell -NoProfile -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1' "$label" "$secs" "$set" -Build "$build" -Saves "$saves" -Who "PICTURE FIXES / EYES BISECT - overnight" 2>&1 | tail -5
echo "$(date '+%F %T') END $label" >> "$(dirname "$0")/runs.log"
