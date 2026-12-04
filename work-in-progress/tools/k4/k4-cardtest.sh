#!/bin/bash
# K4: the ignored card test of a lane hand-over in a loop one host wave has left, run alone beside one of our water
# runs (view-matched, so a short load does not matter). Log: k4/cardtest.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
{
date
NOW=$(powershell.exe -NoProfile -File E:/crash/victory-scarlett-5080-runs/fault-sites/tools/queue-gui.ps1 -Dump 2>/dev/null | head -1)
echo "slot: $NOW"
case "$NOW" in *"NOW: pl-wat-dec-1"*|*"NOW: pl-wat-pf-1"*) ;; *) echo "skipped: not beside pl-wat-dec-1/pf-1"; exit 0 ;; esac
VICTORY_K4_CARD=1 timeout 120 cargo +1.98.1 test -j 4 --offline --locked -p victory-shader --target-dir E:/crash/victory-scarlett-5080/target/planes on_the_card -- --ignored --nocapture --test-threads 1 2>&1 | grep -E "^test |test result|panicked|per lane|host-wide|chosen|not the console|not run" | head -20
echo "card test exit ${PIPESTATUS[0]}"
date
} > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/cardtest.log 2>&1
