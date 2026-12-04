#!/bin/bash
# TH2: diag build of candidate-5080-thin/native (branch thin-moved) into target/thin, installed as build folder $1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
OUT=$1
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/th/build-$OUT.log
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-thin/native || exit 9
{
date
git log --oneline -1
git status --short | head -5
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/thin 2>&1 | grep -E "^(error|warning)|^\s+-->|Finished|error\[|generated" | head -80
st=${PIPESTATUS[0]}
echo "diag exit $st"
if [ "$st" = "0" ] && [ "$2" != "noinstall" ]; then
  mkdir -p /e/crash/victory-scarlett-5080-runs/$OUT
  cp E:/crash/victory-scarlett-5080/target/thin/diag/victory.exe E:/crash/victory-scarlett-5080/target/thin/diag/victory.pdb /e/crash/victory-scarlett-5080-runs/$OUT/ && echo "installed $OUT"
  sha256sum /e/crash/victory-scarlett-5080-runs/$OUT/victory.exe
fi
date
} > $LOG 2>&1
exit $st
