#!/bin/bash
# lto-build.sh (lead, 2026-12-03): branch chainscan (the source of chainscan-4) built with whole-program optimisation:
# fat LTO and one codegen unit, set through the environment so Cargo.toml and Cargo.lock stay as they are. Its own
# target folder (changed code generation settings would otherwise rebuild the shared one). Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
export CARGO_PROFILE_DIAG_LTO=fat CARGO_PROFILE_DIAG_CODEGEN_UNITS=1
T=E:/crash/victory-scarlett-5080/target/lto1
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-chainscan || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l); started $(date +%T)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/lto-build.log 2>&1
rc=$?; echo "build rc=$rc at $(date +%T)"; grep -A14 "^error" ../fault-sites/tools/lto-build.log | head -40; tail -1 ../fault-sites/tools/lto-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/chainscan-4-lto; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && ls -l $D/victory.exe /e/crash/victory-scarlett-5080-runs/chainscan-4/victory.exe