#!/bin/bash
# K4: spill-lane tests (victory-shader, on the card) and build planes-11 (diag): VICTORY_SPILL_LANES (off),
# VICTORY_PAIRS_FIRST_TAGS (unset), VICTORY_LANE_CENSUS for `victory translate --list`, WAVE_WHY block offsets.
# Then: the cache warmed for pl-wat-pf-1 (planes-11, the water's two programs in the paired form), and the census
# of K3's 1,173 spill-idiom programs (k4-census.sh). Log: k4/build11.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/build11.log
T=E:/crash/victory-scarlett-5080/target/planes
{
date
echo "== victory-shader: spill-lane tests and the wave64 tests"
cargo +1.98.1 test -j 8 --offline --locked -p victory-shader --target-dir $T wave64_tests -- --nocapture --test-threads 1 2>&1 | grep -E "^test |test result|^error|^warning|-->|panicked|VICTORY_SPILL_LANES|picked lane|ran on the hardware|not run|thread .* dword|assert" | head -120
echo "shader tests exit ${PIPESTATUS[0]}"
date
echo "== victory-shader: ir (unspill) tests"
cargo +1.98.1 test -j 8 --offline --locked -p victory-shader --target-dir $T ir:: 2>&1 | grep -E "test result|FAILED|panicked|^error" | head -20
date
echo "== diag build"
cargo +1.98.1 build -j 8 --offline --locked --profile diag -p victory --features diagnostics --target-dir $T 2>&1 | grep -E "^(error|warning)|^\s+-->|Finished|error\[" | grep -v "victory-gpu.*generated 12" | head -60
echo "diag exit ${PIPESTATUS[0]}"
if [ -f $T/diag/victory.exe ] && [ ! -e /e/crash/victory-scarlett-5080-runs/planes-11 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/planes-11 && cp $T/diag/victory.exe $T/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/planes-11/ && echo "installed planes-11"
fi
date
if [ -f /e/crash/victory-scarlett-5080-runs/planes-11/victory.exe ]; then
  echo "== warm-up for pl-wat-pf-1 (planes-11, VICTORY_PAIRS_FIRST_TAGS)"
  powershell.exe -NoProfile -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\k3\warm9.ps1' pl-wat-base-1 planes-11 "VICTORY_PAIRS_FIRST_TAGS=dd96a4a916a162b7,8ea43934218a8a8f" 2>&1 | tail -5
  date
  echo "== census of the spill-idiom programs"
  bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/k4-census.sh
  cat /e/crash/victory-scarlett-5080-runs/k4-spill/run.log
  date
fi
} > $LOG 2>&1
