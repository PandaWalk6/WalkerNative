#!/bin/bash
# run-ko.sh <label> <saves: indoor|open> <profile: series-s|series-x> <switch,switch,...> [extra NAME=V;...]
label=$1; saves=$2; prof=$3; sw=$4; extra=$5
base="VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_FRAME_INTERVAL_MS=33.333;VICTORY_TITLE_FPS=59;VICTORY_KO_UNCAP=1;VICTORY_AB_ORDER=single;VICTORY_AB_START_DRAWS=1000;VICTORY_AB_START_AFTER_S=${AFTER:-60};VICTORY_AB=${PHASE:-20},$sw"
[ -n "$extra" ] && base="$base;$extra"
args=()
[ "$saves" = indoor ] && args+=(-Saves bench-saves)
[ "$prof" = series-x ] && args+=(-ConsoleProfile series-x)
NO_COLOR=1 powershell -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1' "$label" ${SECS:-600} "$base" -Build candidate-5080-knock -Who "KNOCKOUT EXPERIMENTS - engineer K (picture may be wrong on purpose)" "${args[@]}"
echo "RUNNER DONE $label"
