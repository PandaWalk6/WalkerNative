#!/bin/bash
# Engineer U2 (upload hooks): diag build of the upload-hooks worktree (candidate-5080-uploads) into a NEW folder
# E:\crash\victory-scarlett-5080-runs\<folder> (refuses an existing one). Run ONLY through safe-build.ps1:
#   powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Who U2 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/up/build.sh uploads-N"
# Log: fault-sites\tools\up\build-<folder>.log. Target dir target\uploads (U2's own).
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-uploads || exit 1
OUT=/e/crash/victory-scarlett-5080-runs/$1
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/up/build-$1.log
{
date
git log --oneline -1
git status --short
if [ -z "$1" ]; then echo "REFUSED: no folder name"; exit 2; fi
if [ -e "$OUT" ]; then echo "REFUSED: $OUT exists"; exit 2; fi
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/uploads 2>&1 | grep -E "^(error|warning)|^\s+-->|Finished|error\[|^\s*\|" | head -150
code=${PIPESTATUS[0]}
echo "diag exit $code"
if [ "$code" = "0" ]; then
  mkdir "$OUT" && cp E:/crash/victory-scarlett-5080/target/uploads/diag/victory.exe E:/crash/victory-scarlett-5080/target/uploads/diag/victory.pdb "$OUT"/ && ls -la "$OUT" && sha256sum "$OUT/victory.exe"
fi
date
} > $LOG 2>&1
exit $code
