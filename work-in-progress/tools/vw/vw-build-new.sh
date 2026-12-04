#!/bin/bash
# Engineer U3 (copy of T7's tx-build-new.sh): diag build of the views-writer worktree into a NEW folder
# (Shares T7's target dir target/textold: the registry crates are reused; this worktree's own crates build apart by path.)
# E:\crash\victory-scarlett-5080-runs\<folder> (refuses an existing one). Run ONLY through safe-build.ps1:
#   powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/vw/vw-build-new.sh views-writer-N"
# Log: fault-sites\tools\vw\build-<folder>.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-views-writer || exit 1
OUT=/e/crash/victory-scarlett-5080-runs/$1
mkdir -p /e/crash/victory-scarlett-5080-runs/fault-sites/tools/vw
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/vw/build-$1.log
{
date
git log --oneline -1
git status --short
if [ -z "$1" ]; then echo "REFUSED: no folder name"; exit 2; fi
if [ -e "$OUT" ]; then echo "REFUSED: $OUT exists"; exit 2; fi
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/textold 2>&1 | grep -E "^(error|warning: unused)|^\s+-->|Finished|error\[|^\s*\|" | head -120
code=${PIPESTATUS[0]}
echo "diag exit $code"
if [ "$code" = "0" ]; then
  mkdir "$OUT" && cp E:/crash/victory-scarlett-5080/target/textold/diag/victory.exe E:/crash/victory-scarlett-5080/target/textold/diag/victory.pdb "$OUT"/ && ls -la "$OUT" && sha256sum "$OUT/victory.exe"
fi
date
} > $LOG 2>&1
