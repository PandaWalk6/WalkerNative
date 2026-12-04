#!/bin/bash
# K4: planes-12 = planes-11 + VICTORY_PAIRS_FIRST_TAGS (unset: no change) + the reworked loop test. Then the card test
# of a lane hand-over in a loop one host wave has left (ignored test, run alone, 120 s limit), the cache warmed for
# pl-wat-pf-1, and the census of K3's 1,173 spill-idiom programs. Log: k4/build12.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
main() {
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
T=E:/crash/victory-scarlett-5080/target/planes
date
echo "== diag build"
cargo +1.98.1 build -j 8 --offline --locked --profile diag -p victory --features diagnostics --target-dir $T 2>&1 | grep -E "^(error|warning: unused)|^\s+-->.*(lower|mod|wave64|translate)\.rs|Finished|error\[" | head -40
echo "diag exit ${PIPESTATUS[0]}"
if [ -f $T/diag/victory.exe ] && [ ! -e /e/crash/victory-scarlett-5080-runs/planes-12 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/planes-12 && cp $T/diag/victory.exe $T/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/planes-12/ && echo "installed planes-12"
fi
date
echo "== warm-up for pl-wat-pf-1 (planes-12, VICTORY_PAIRS_FIRST_TAGS)"
if [ -f /e/crash/victory-scarlett-5080-runs/planes-12/victory.exe ]; then
  powershell.exe -NoProfile -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\k3\warm9.ps1' pl-wat-base-1 planes-12 "VICTORY_PAIRS_FIRST_TAGS=dd96a4a916a162b7,8ea43934218a8a8f" 2>&1 | tail -4
fi
date
echo "== victory-shader: wave64 tests"
cargo +1.98.1 test -j 8 --offline --locked -p victory-shader --target-dir $T wave64_tests -- --nocapture --test-threads 1 2>&1 | grep -E "^test |test result|^error|panicked|VICTORY_SPILL_LANES|ran on the hardware|thread .* dword|assert" | head -60
echo "shader tests exit ${PIPESTATUS[0]}"
date
echo "== the card test (ignored; VICTORY_K4_CARD=1, 120 s limit; only beside a pl- run: barriers in divergent loops)"
NOW=$(powershell.exe -NoProfile -File E:/crash/victory-scarlett-5080-runs/fault-sites/tools/queue-gui.ps1 -Dump 2>/dev/null | head -1 | tr -d "")
echo "slot: $NOW"
case "$NOW" in *"NOW: pl-"*) CARD=1 ;; *) CARD=0; echo "card test skipped (not beside one of ours)" ;; esac
[ $CARD = 1 ] && VICTORY_K4_CARD=1 timeout 120 cargo +1.98.1 test -j 8 --offline --locked -p victory-shader --target-dir $T on_the_card -- --ignored --nocapture --test-threads 1 2>&1 | grep -E "^test |test result|panicked|per lane|host-wide|not the console|not run" | head -20
echo "card test exit ${PIPESTATUS[0]}"
date
echo "== census of the spill-idiom programs (planes-11)"
bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/k4-census.sh
cat /e/crash/victory-scarlett-5080-runs/k4-spill/run.log
date
}
main > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/build12.log 2>&1
