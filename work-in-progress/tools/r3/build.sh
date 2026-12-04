#!/bin/bash
# build.sh <N> : diag build of the sections worktree, installed to sections-N (run inside quiet.ps1)
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=/e/crash/victory-scarlett-5080/target/sections
L=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/r3/build.log
if [ ! -d $T/diag ]; then mkdir -p $T && cp -r /e/crash/victory-scarlett-5080/target/integrate/diag $T/diag && echo "seeded diag from integrate"; fi
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sections
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/sections > $L 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $L | head -200
grep -B2 -A8 "^warning" $L | grep -A8 "sections.rs" | head -60
tail -2 $L
if [ $rc -eq 0 ] && [ -n "$1" ]; then
  D=/e/crash/victory-scarlett-5080-runs/sections-$1
  mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
fi
