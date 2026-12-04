#!/bin/bash
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
L=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/r3/check.log
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sections
cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/sections > $L 2>&1
echo "check rc=$?"
grep -A14 "^error" $L | head -100
tail -2 $L
