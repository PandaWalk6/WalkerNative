#!/bin/bash
# (Engineer D2) test.sh <filter>: unit tests of victory-gpu matching <filter> (tex_par:: only: no D3D12 device is
# made), diag profile, target texpar. Start ONLY through ..\safe-build.ps1. Log: tools\tp\test.log.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/tp
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-texpar || exit 9
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/texpar -- "$1" > $O/test.log 2>&1
rc=$?
grep -E "^test |test result|panicked|^error|FAILED" $O/test.log | head -40
echo "test rc=$rc"
exit $rc
