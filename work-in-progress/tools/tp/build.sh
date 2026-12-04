#!/bin/bash
# (Engineer D2) build.sh <N>: diag build of the tex-par worktree (branch `tex-par`) into a NEW folder texpar-<N>
# (refuses an existing one). Start ONLY through ..\safe-build.ps1. Pattern: tools\ta\build.sh (D1).
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/texpar
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/tp
D=/e/crash/victory-scarlett-5080-runs/texpar-$1
[ -e "$D" ] && { echo "$D exists: not overwritten"; exit 7; }
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-texpar || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD), $(git status --short | wc -l) changed files"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/build-$1.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/build-$1.log | head -80
grep -E "generated [0-9]+ warning" $O/build-$1.log
grep -B2 -A8 "tex_par\|tex_ahead" $O/build-$1.log | head -60
tail -1 $O/build-$1.log
[ $rc -ne 0 ] && exit $rc
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && cp $T/diag/victory.pdb $D/victory.pdb 2>/dev/null; sha256sum $D/victory.exe && echo "installed $D"
exit 0
