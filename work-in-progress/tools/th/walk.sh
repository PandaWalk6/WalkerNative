#!/bin/bash
# Engineer TH: walk a crit trace (crittrace.py + critlag.py) into serial-traces/<label>.walk.txt. Heavy: via safe-build.
# usage: walk.sh <label> [skip seconds] [extra crittrace args...]
label=$1; skip=${2:-60}; shift 2 2>/dev/null
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
out=/e/crash/victory-scarlett-5080-runs/serial-traces/$label.walk.txt
{
  echo "== crittrace.py $label --skip $skip $*"
  python $T/crittrace.py $label --skip $skip "$@"
  echo
  echo "== critlag.py $label --skip $skip"
  python $T/th/critlag.py $label --skip $skip
} > $out 2>&1
echo "walk.sh: wrote $out"
