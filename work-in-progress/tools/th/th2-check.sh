#!/bin/bash
# TH2: cargo check --release of candidate-5080-thin/native (current branch) into target/thin.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/th/check-release-$1.log
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-thin/native || exit 9
{
date
git log --oneline -1
cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/thin 2>&1 | grep -E "^error|^\s+-->|Finished|error\[|generated" | head -40
st=${PIPESTATUS[0]}
echo "check exit $st"
date
} > $LOG 2>&1
exit $st
