#!/bin/bash
# engineer CC: diag build of candidate-5080-cardcopy; "build.sh <N>" installs into cardcopy-<N>; "check" as a 2nd arg
# also runs cargo check --release. Always started through fault-sites\tools\safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-cardcopy || exit 2
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/cc/build.log
echo "build start $(date +%H:%M:%S) at $(git log --oneline -1) ($(git status --short | wc -l) changed files)" | tee $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/cardcopy >> $L 2>&1
code=$?
grep -E "^(error|warning)|Finished|-->" $L | head -60
echo "build end $(date +%H:%M:%S) (exit $code)"
if [ "$code" = 0 ] && [ -n "$1" ] && [ "$1" != check ]; then
  d=/e/crash/victory-scarlett-5080-runs/cardcopy-$1
  mkdir -p $d && cp /e/crash/victory-scarlett-5080/target/cardcopy/diag/victory.exe /e/crash/victory-scarlett-5080/target/cardcopy/diag/victory.pdb $d/ && echo "installed $d: $(sha256sum $d/victory.exe | cut -c1-16)"
fi
if [ "$code" = 0 ] && { [ "$1" = check ] || [ "$2" = check ]; }; then
  cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/cardcopy-check > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/cc/check.log 2>&1
  code=$?
  grep -E "^error|Finished|-->" /e/crash/victory-scarlett-5080-runs/fault-sites/tools/cc/check.log | head -40
  echo "check end $(date +%H:%M:%S) (exit $code)"
fi
exit $code
