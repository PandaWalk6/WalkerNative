#!/bin/bash
# engineer CC: cargo check --release of candidate-5080-cardcopy (through safe-build.ps1 only).
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-cardcopy || exit 2
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/cc/check.log
echo "check start $(date +%H:%M:%S) at $(git log --oneline -1)" | tee $L
cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/cardcopy-check >> $L 2>&1
code=$?
grep -E "^error|Finished|-->|warning: unused" $L | head -40
echo "check end $(date +%H:%M:%S) (exit $code)"
exit $code
