#!/bin/bash
# (Engineer D1) build.sh <N>: diag build of the tex-ahead worktree (branch `tex-ahead`) into a NEW folder texahead-<N>
# (refuses an existing one). Start ONLY through ..\safe-build.ps1. Pattern: tools\sl\build.sh (S1).
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/texahead
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/ta
D=/e/crash/victory-scarlett-5080-runs/texahead-$1
[ -e "$D" ] && { echo "$D exists: not overwritten"; exit 7; }
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-texahead || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD), $(git status --short | wc -l) changed files"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/build-$1.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/build-$1.log | head -60
grep -E "generated [0-9]+ warning" $O/build-$1.log
grep -B2 -A8 "tex_ahead" $O/build-$1.log | head -40
tail -1 $O/build-$1.log
[ $rc -ne 0 ] && exit $rc
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && cp $T/diag/victory.pdb $D/victory.pdb 2>/dev/null; sha256sum $D/victory.exe && echo "installed $D"
exit 0
