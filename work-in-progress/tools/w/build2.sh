#!/bin/bash
# engineer W: build2.sh <N>: (1) the library-save unit test on the fix, (2) the same test on the old store (expected to
# FAIL), (3) diag build of candidate-5080-waits installed into waits-<N>. Start ONLY through safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-waits || exit 2
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/waits
W=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/w
F=crates/victory-gpu/src/pipeline/library.rs
TEST=pipeline::library::tests::a_store_during_a_save_does_not_wait_for_it
echo "start $(date +%H:%M:%S) at $(git log --oneline -1) ($(git status --short | wc -l) changed files)"
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --target-dir $T -- $TEST > $W/test-fix.log 2>&1
echo "test on the fix: exit $? | $(grep -E '^test .*a_store|test result' $W/test-fix.log | tr '\n' ' ')"
grep -A12 "^error" $W/test-fix.log | head -40
cp $F $W/library.rs.fix
python - "$F" <<'PY'
import sys
p = sys.argv[1]
s = open(p, encoding='utf-8').read()
a = s.index('    let shared = match saving.try_read() {')
b = s.index('/// Does the stores that met a save')
s = s[:a] + '    // (old: waits for the save)\n    let _shared = saving.read().unwrap_or_else(|e| e.into_inner());\n    let _ = deferred;\n    store(item);\n}\n\n' + s[b:]
open(p, 'w', encoding='utf-8', newline='').write(s)
PY
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --target-dir $T -- $TEST > $W/test-old.log 2>&1
echo "test on the old store: exit $? | $(grep -E '^test .*a_store|test result|waited for the save' $W/test-old.log | tr '\n' ' ' | cut -c1-300)"
cp $W/library.rs.fix $F && rm $W/library.rs.fix
echo "restored: $(git status --short | wc -l) changed files"
bash $W/build.sh $1
