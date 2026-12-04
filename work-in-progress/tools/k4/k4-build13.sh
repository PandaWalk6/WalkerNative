#!/bin/bash
# K4: planes-13 = planes-12 + VICTORY_RELAY_ALIAS (off by default); then its cache warmed for pl-alias-1 (prison env
# of pl-relay1-1, translator switches as there). Log: k4/build13.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
main() {
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
T=E:/crash/victory-scarlett-5080/target/planes
date
cargo +1.98.1 build -j 8 --offline --locked --profile diag -p victory --features diagnostics --target-dir $T 2>&1 | grep -E "^error|^\s+-->.*(host|shadow)\.rs|Finished|error\[|^warning: unused" | head -40
echo "diag exit ${PIPESTATUS[0]}"
if [ -f $T/diag/victory.exe ] && [ ! -e /e/crash/victory-scarlett-5080-runs/planes-13 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/planes-13 && cp $T/diag/victory.exe $T/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/planes-13/ && echo "installed planes-13"
fi
date
if [ -f /e/crash/victory-scarlett-5080-runs/planes-13/victory.exe ]; then
  powershell.exe -NoProfile -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\k3\warm9.ps1' pl-relay1-1 planes-13 "VICTORY_RELAY=2;VICTORY_RELAY_ALIAS=1" 2>&1 | tail -3
fi
date
}
main > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k4/build13.log 2>&1
