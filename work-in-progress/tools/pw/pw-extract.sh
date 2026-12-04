#!/bin/bash
# pw-extract.sh (PW1): the lines pairsum.py and pwreport.py --log read, from a finished run's log, into pw/x/<name>.log.
# One pass over the log: start it through safe-build.ps1.   bash pw-extract.sh <label> <name>
R=/e/crash/victory-scarlett-5080-runs
L=$R/bench-$1/stderr.log; O=$R/fault-sites/tools/pw/x/$2.log
[ -f "$L" ] || { echo "no $L"; exit 2; }
grep -E "pipeline gate|the world is on screen|pipeline store \(PW1\)|loaded from the store in play|made in play without|is made \(PW1\)|memory housekeeping|memory of textures|DEVICE|device removed|DeviceRemoved|887[Aa]000[5-7]|has been suspended| ERROR |pad route|held by the start-up gate|took long \(PW1\)|frame saved|begin to be dropped|wait is spent|not asked for again|pipelines \(PW1\)|does not translate|host pipeline failed|pipelines pending:" "$L" > "$O"
echo "$O: $(wc -l < "$O") lines"
