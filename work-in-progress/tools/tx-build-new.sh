#!/bin/bash
# Engineer T7 (from T6's build9.sh, which lived in a scratchpad): diag build of the tex-told worktree into a NEW folder
# E:\crash\victory-scarlett-5080-runs\<folder> (refuses an existing one). Run ONLY through safe-build.ps1:
#   powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tx-build-new.sh textold-N"
# Log: fault-sites\tools\tx-build-logs\build-<folder>.log
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-textold || exit 1
OUT=/e/crash/victory-scarlett-5080-runs/$1
mkdir -p /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tx-build-logs
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/tx-build-logs/build-$1.log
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
