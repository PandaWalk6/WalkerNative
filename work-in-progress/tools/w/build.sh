#!/bin/bash
# engineer W (value waits): diag build of candidate-5080-waits; "build.sh <N>" installs into waits-<N>.
# Start ONLY through fault-sites\tools\safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-waits || exit 2
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/waits
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/w/build.log
echo "build start $(date +%H:%M:%S) at $(git log --oneline -1) ($(git status --short | wc -l) changed files)" | tee $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T >> $L 2>&1
code=$?
grep -E "^(error|warning)" -A12 $L | head -120
grep -E "Finished" $L
echo "build end $(date +%H:%M:%S) (exit $code)"
if [ "$code" = 0 ] && [ -n "$1" ]; then
  d=/e/crash/victory-scarlett-5080-runs/waits-$1
  mkdir -p $d && cp $T/diag/victory.exe $T/diag/victory.pdb $d/ && echo "installed $d: $(sha256sum $d/victory.exe | cut -c1-16)"
fi
exit $code
