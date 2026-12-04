#!/bin/bash
# Diag build of the tex-told worktree, then cargo check --release; output to tx/build.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-textold
LOG=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/tx/build.log
{
date
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/textold 2>&1 | grep -E "^(error|warning: unused)|^\s+-->|Finished|error\[" | head -80
echo "diag exit ${PIPESTATUS[0]}"
if [ "$1" = "rel" ]; then
cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/textold 2>&1 | grep -E "^error|^\s+-->|Finished|error\[" | head -40
echo "check exit ${PIPESTATUS[0]}"
fi
date
} > $LOG 2>&1
