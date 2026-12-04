#!/bin/bash
# best-build.sh (lead): diag build of branch `best` (worktree candidate-5080-best) into E:\crash\best\victory.exe
# (the previous one is kept as victory-settings-needed.exe). Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-best || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/best-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -A14 "^error" ../fault-sites/tools/best-build.log | head -40; tail -1 ../fault-sites/tools/best-build.log
[ $rc -ne 0 ] && exit $rc
B=/e/crash/best
[ -e $B/victory-settings-needed.exe ] || mv $B/victory.exe $B/victory-settings-needed.exe; mkdir -p /e/crash/victory-scarlett-5080-runs/best-3 && cp $T/diag/victory.exe /e/crash/victory-scarlett-5080-runs/best-3/victory.exe
cp $T/diag/victory.exe $B/victory.exe && sha256sum $B/victory.exe
