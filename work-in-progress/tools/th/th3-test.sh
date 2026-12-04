#!/bin/bash
# TH3: unit tests of victory-shader (filter $1, e.g. "emit::") on candidate-5080-thin/native, debug profile, target/thin.
# Run through safe-build. Log: tools/th/test-<tag>.log where tag is $2.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
LOG=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/th/test-$2.log
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-thin/native || exit 9
{
date
git log --oneline -1
cargo +1.98.1 test --offline --locked -p victory-shader --lib --target-dir E:/crash/victory-scarlett-5080/target/thin -- "$1" 2>&1 | grep -E "^(error|warning: unused)|error\[|test result|FAILED|panicked|^failures|^    [a-z_:]+$" | head -60
st=${PIPESTATUS[0]}
echo "test exit $st"
date
} > $LOG 2>&1
exit $st
