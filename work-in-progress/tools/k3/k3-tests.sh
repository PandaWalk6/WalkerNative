#!/bin/bash
# K3: the BCPack merge candidate's tests, with and without diagnostics; log to k3/tests.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/k3/tests.log
T=E:/crash/victory-scarlett-5080/target/planes
{
date
echo "== victory-formats"; cargo +1.98.1 test --offline --locked -p victory-formats --target-dir $T 2>&1 | grep -E "test result|FAILED|panicked|^error"
echo "== victory-hle dstorage (no diagnostics)"; cargo +1.98.1 test --offline --locked -p victory-hle --target-dir $T dstorage 2>&1 | grep -E "test result|FAILED|panicked|^error"
echo "== victory-hle dstorage (diagnostics)"; cargo +1.98.1 test --offline --locked -p victory-hle --features diagnostics --target-dir $T dstorage 2>&1 | grep -E "test result|FAILED|panicked|^error"
echo "== victory-gpu water_writers (diagnostics)"; cargo +1.98.1 test --offline --locked -p victory-gpu --features diagnostics --target-dir $T water_writers 2>&1 | grep -E "test result|FAILED|panicked|^error"
date
} > $LOG 2>&1
