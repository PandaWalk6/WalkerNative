#!/bin/bash
# tprof-build.sh (engineer TP1, 2026-12-03, from chainscan7-build.sh): branch tprof (chainscan + VICTORY_TPROF, the
# translating threads' time by kind of list call; default off); diag build into tprof-<N>, then the unit tests of
# list::thin (whose translate loop the meter wraps). Start ONLY through safe-build.ps1:
#   powershell -File fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tprof-build.sh <N>" -Who TP1
N=${1:?build number}
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080-runs/target-tprof   # own target folder (BUILD-FOLDERS.txt, 2026-12-04)
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tprof || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/tprof-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/tprof-build.log | head -120; grep -A8 "^warning" $L/tprof-build.log | grep -B3 -A5 "tprof.rs\|thin.rs" | head -60; tail -1 $L/tprof-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tprof-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
# The symbols beside it, for the sampler's names (thinprof.py / thinan.py).
cp $T/diag/victory.pdb $D/victory.pdb && ls -l $D
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- list::thin:: tprof:: draw::root_memo:: > $L/tprof-test.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/tprof-test.log | head -20
