#!/bin/bash
# K3: victory-hle dstorage tests without diagnostics (after e7a4648); log to k3/tests2.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-planes
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/k3/tests2.log
{ date; echo "== victory-hle dstorage (no diagnostics)"; cargo +1.98.1 test --offline --locked -p victory-hle --target-dir E:/crash/victory-scarlett-5080/target/planes dstorage 2>&1 | grep -E "test result|FAILED|panicked|^error"; date; } > $LOG 2>&1
