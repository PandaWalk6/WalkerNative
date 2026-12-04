#!/bin/bash
# tn/tstride-setup.sh (engineer TN1, 2026-12-04): the worktree of branch tstride from chainscan 5833344 (lever (a):
# stride tables in card memory). Start ONLY through safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-chainscan || exit 9
git worktree add -b tstride ../candidate-5080-tstride 5833344
echo "rc=$?"
cd ../candidate-5080-tstride && git log --oneline -1 && git status --short | head
