#!/bin/bash
# K5: planes-15 = planes-14 (6aefec6) + VICTORY_PED_DUMP (diagnostics, off by default). Log: k5/build15.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
main() {
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
T=E:/crash/victory-scarlett-5080/target/planes
date
cargo +1.98.1 build -j 8 --offline --locked --profile diag -p victory --features diagnostics --target-dir $T 2>&1 | grep -E "^error|^\s+-->|Finished|error\[|^warning: unused|^warning" -A 6 | head -80
echo "diag exit ${PIPESTATUS[0]}"
if [ -f $T/diag/victory.exe ] && [ $T/diag/victory.exe -nt /e/crash/victory-scarlett-5080-runs/planes-14/victory.exe ] && [ ! -e /e/crash/victory-scarlett-5080-runs/planes-15 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/planes-15 && cp $T/diag/victory.exe $T/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/planes-15/ && echo "installed planes-15"
fi
date
}
main > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/k5/build15.log 2>&1
