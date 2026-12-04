#!/bin/bash
# upfix-build.sh (U6): branch upfix (chainscan + who marks a texture's staging buffer when its upload ahead finishes);
# diag build into upfix-1, then the unit tests of texture::ahead (and the page move that asks its state).
# Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-upfix || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/upfix-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" ../fault-sites/tools/upfix-build.log | head -90; grep -A8 "^warning" ../fault-sites/tools/upfix-build.log | grep -B3 -A5 "ahead.rs\|migrate.rs" | head -40; tail -1 ../fault-sites/tools/upfix-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/upfix-1; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- texture::ahead:: pool::pages::migrate:: > ../fault-sites/tools/upfix-test.log 2>&1
echo "tests rc=$?"; grep -E "^test |^test result|FAILED|panicked|^error" ../fault-sites/tools/upfix-test.log | head -40
