#!/bin/bash
# chainscan7-build.sh (lead): branch chainscan with split-big and tex-par merged in and the test clock; diag build
# into chainscan-7, then the unit tests of what was merged by hand. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
# One target folder per branch: see BUILD-FOLDERS.txt (a shared folder mixes branches' crates). Copying this
# script for another branch? Change the folder name to target-<your branch>.
T=E:/crash/victory-scarlett-5080-runs/target-chainscan
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-chainscan || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/chainscan7-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" ../fault-sites/tools/chainscan7-build.log | head -90; tail -1 ../fault-sites/tools/chainscan7-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/chainscan-7; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- stepclock:: tex_par:: textold:: texture::ahead:: list::thin:: > ../fault-sites/tools/chainscan7-test.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" ../fault-sites/tools/chainscan7-test.log | head -20