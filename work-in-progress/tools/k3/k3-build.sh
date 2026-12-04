#!/bin/bash
# K3: victory-formats tests, then the diag build of the planes worktree; log to k3/build.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/k3/build.log
{
date
if [ "$1" != "nobuild-tests" ]; then :; fi
cargo +1.98.1 test --offline --locked -p victory-formats --target-dir E:/crash/victory-scarlett-5080/target/planes 2>&1 | grep -E "^test |test result|^error|^\s+-->|panicked|assert" | grep -v " ok$" | head -60
echo "formats tests exit ${PIPESTATUS[0]}"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/planes 2>&1 | grep -E "^(error|warning)|^\s+-->|Finished|error\[" | head -80
echo "diag exit ${PIPESTATUS[0]}"
date
} > $LOG 2>&1
