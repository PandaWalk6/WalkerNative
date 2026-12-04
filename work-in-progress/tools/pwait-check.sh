#!/bin/bash
# pwait-check.sh (PW1): cargo check --release of branch pwait WITHOUT the diagnostics feature (as the owner's build is
# made), so that the code behind #[cfg(feature = "diagnostics")] is known to compile out cleanly. The worktree as it is.
# Start ONLY through safe-build.ps1:
#   safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/pwait-check.sh" -Who PW1
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080-runs/target-pwait
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-pwait || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 check --offline --locked --release -p victory --target-dir $T > ../fault-sites/tools/pwait-check.log 2>&1
rc=$?; echo "check rc=$rc"
grep -E "^(error|warning)" ../fault-sites/tools/pwait-check.log | sort | uniq -c | head -20
grep -B2 -A12 "^error" ../fault-sites/tools/pwait-check.log | head -80
grep -A8 "^warning" ../fault-sites/tools/pwait-check.log | grep -B3 -A5 "make.rs\|pipeline.rs\|capture.rs\|library.rs\|pipeline/host.rs\|gameinput.rs\|queue.rs\|warm.rs" | head -60
tail -1 ../fault-sites/tools/pwait-check.log
exit $rc
