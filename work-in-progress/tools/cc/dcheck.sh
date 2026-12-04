#!/bin/bash
# engineer CC: cargo check of the diagnostics build of candidate-5080-cardcopy (through safe-build.ps1 only).
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-cardcopy || exit 2
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/cc/dcheck.log
echo "dcheck start $(date +%H:%M:%S) at $(git log --oneline -1) ($(git status --short | wc -l) changed)" | tee $L
cargo +1.98.1 check --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/cardcopy >> $L 2>&1
code=$?
grep -E "^error|Finished|spans.rs" $L | head -20
echo "dcheck end $(date +%H:%M:%S) (exit $code)"
exit $code
