#!/bin/bash
# (Engineer D2) check.sh: `cargo check` of the tex-par worktree (diag profile, diagnostics), errors and warnings in
# tex_par / tex_ahead / texture / resource / draw. Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/tp
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-texpar || exit 9
start=$(date +%s)
cargo +1.98.1 check --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/texpar > $O/check.log 2>&1
rc=$?
echo "check rc=$rc took $(( $(date +%s) - start )) s"
grep -E -A12 "^(error|warning)" $O/check.log | grep -B3 -A12 "tex_par|tex_ahead|texture\.rs|resource\.rs|draw\.rs|ahead\.rs|^error" | head -150
grep -E "generated [0-9]+ warning|could not compile" $O/check.log
exit $rc
