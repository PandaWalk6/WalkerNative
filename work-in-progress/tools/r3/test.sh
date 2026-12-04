#!/bin/bash
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
L=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/r3/test.log
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sections
start=$(date +%s)
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --target-dir E:/crash/victory-scarlett-5080/target/sections -- --ignored sections::tests --nocapture > $L 2>&1
echo "test rc=$? took $(( $(date +%s) - start )) s"
grep -A14 "^error" $L | head -60
grep -E "test result|members share|panicked|FAILED|ok$|adapter" $L | head -20
