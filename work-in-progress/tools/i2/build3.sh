#!/bin/bash
# (Engineer I2) integrate-3: the told-FFX quick no by told blocks. Diag build installed to integrate-3, then the ffx unit
# tests run with and without diagnostics. Run inside quiet.ps1 (it holds the game slot). Log: build3.log beside this.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-integrate || exit 9
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/i2/build3.log
echo "start $(date +%T) at $(git log --oneline -1)" > $L
git status --short >> $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/integrate >> $L 2>&1
d=$?
echo "diag exit $d at $(date +%T)" >> $L
if [ $d -eq 0 ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/integrate-3
  cp /e/crash/victory-scarlett-5080/target/integrate/diag/victory.exe /e/crash/victory-scarlett-5080/target/integrate/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/integrate-3/
  echo "installed $(date +%T): $(sha256sum /e/crash/victory-scarlett-5080-runs/integrate-3/victory.exe)" >> $L
fi
cargo +1.98.1 test --offline --locked -p victory-gpu --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/integrate --lib ledger::ffx::tests >> $L 2>&1
echo "tests (diagnostics) exit $? at $(date +%T)" >> $L
cargo +1.98.1 test --offline --locked -p victory-gpu --target-dir E:/crash/victory-scarlett-5080/target/integrate --lib ledger::ffx::tests >> $L 2>&1
echo "tests (no diagnostics) exit $? at $(date +%T)" >> $L
exit $d
