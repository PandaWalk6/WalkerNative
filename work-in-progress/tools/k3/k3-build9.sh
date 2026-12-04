#!/bin/bash
# K3: planes-9 = the water rewrite in the translator; shader tests (incl. the title's two programs), diag build
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/k3/build9.log
{
date
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/planes 2>&1 | grep -E "^(error|warning)|^\s+-->|Finished|error\[" | grep -v "victory-gpu.*generated 12" | head -60
echo "diag exit ${PIPESTATUS[0]}"
date
K3_WATER_DIR=E:/crash/victory-scarlett-5080-runs/k3-water cargo +1.98.1 test --offline --locked -p victory-shader --target-dir E:/crash/victory-scarlett-5080/target/planes water_writers -- --include-ignored 2>&1 | grep -E "^test |test result|^error|panicked|assert" | head -20
echo "shader tests exit ${PIPESTATUS[0]}"
date
} > $LOG 2>&1
