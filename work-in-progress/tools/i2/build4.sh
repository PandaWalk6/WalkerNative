#!/bin/bash
# (Engineer I2) integrate-4 = integrate-3 (81f13a5) + VICTORY_WC_INPLACE_BELOW (default 40 = no change). Diag build
# installed to integrate-4. Start through fault-sites\tools\safe-build.ps1. Log: build4.log beside this.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-integrate || exit 9
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/i2/build4.log
echo "start $(date +%T) at $(git log --oneline -1)" > $L
git status --short >> $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/integrate >> $L 2>&1
d=$?
echo "diag exit $d at $(date +%T)" >> $L
if [ $d -eq 0 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/integrate-4
  cp /e/crash/victory-scarlett-5080/target/integrate/diag/victory.exe /e/crash/victory-scarlett-5080/target/integrate/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/integrate-4/
  echo "installed $(date +%T): $(sha256sum /e/crash/victory-scarlett-5080-runs/integrate-4/victory.exe)" >> $L
fi
cargo +1.98.1 check --release --offline --locked -p victory --target-dir E:/crash/victory-scarlett-5080/target/integrate >> $L 2>&1
echo "release check exit $? at $(date +%T)" >> $L
exit $d
