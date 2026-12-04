#!/bin/bash
# sweep-build.sh (lead): diag build of branch `sweep` into sweep-1. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sweep || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/sweep-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -A14 "^error" ../fault-sites/tools/sweep-build.log | head -40; tail -1 ../fault-sites/tools/sweep-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/sweep-1; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
