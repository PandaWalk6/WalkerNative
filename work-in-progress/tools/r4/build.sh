#!/bin/bash
# build.sh <N> [test] [check] (engineer R4): diag build of the sections worktree installed to sections-N; with "test" the
# non-hardware unit tests of sections.rs (diag profile); with "check" the release check. Start ONLY through
# ..\safe-build.ps1. Logs in the session scratchpad's r4 folder.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/sections
S=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/r4
mkdir -p $S
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sections
N=$1; shift
if [ -n "$N" ] && [ "$N" != "none" ]; then
  start=$(date +%s)
  cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $S/build.log 2>&1
  rc=$?
  echo "build rc=$rc took $(( $(date +%s) - start )) s"
  grep -A14 "^error" $S/build.log | head -120
  grep -A8 "^warning" $S/build.log | grep -B2 -A6 "sections.rs" | head -40
  tail -1 $S/build.log
  if [ $rc -ne 0 ]; then exit $rc; fi
  D=/e/crash/victory-scarlett-5080-runs/sections-$N
  mkdir -p $D && cp /e/crash/victory-scarlett-5080/target/sections/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
fi
for what in "$@"; do
  start=$(date +%s)
  if [ "$what" = test ]; then
    cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --target-dir $T -- sections::tests > $S/test.log 2>&1
    rc=$?
    echo "test rc=$rc took $(( $(date +%s) - start )) s"
    grep -A14 "^error" $S/test.log | head -60
    grep -E "^test |test result|panicked" $S/test.log | head -20
  elif [ "$what" = check ]; then
    cargo +1.98.1 check --offline --locked --release -p victory --target-dir $T > $S/check.log 2>&1
    rc=$?
    echo "check rc=$rc took $(( $(date +%s) - start )) s"
    grep -A14 "^error" $S/check.log | head -60
    tail -1 $S/check.log
  fi
  if [ $rc -ne 0 ]; then exit $rc; fi
done
