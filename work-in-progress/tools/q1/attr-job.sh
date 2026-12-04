#!/bin/bash
# (Engineer Q1) the line attribution of q-sched-s-city with the stretch dump, then the run-state join and the freeze read.
cd /e/crash/victory-scarlett-5080-runs/fault-sites/tools/q1
while [ ! -f /e/crash/victory-scarlett-5080-runs/bench-q-sched-s-city/result.json ]; do sleep 10; done
python -I lineattr_q1.py q-sched-s-city --json attr-q-sched-s-city.json --dump-title stretches-q-sched-s-city.json > attr-q-sched-s-city.txt 2>&1
code=$?
python -I joinstate.py q-sched-s-city > join-q-sched-s-city.txt 2>&1
python -I freezestate.py q-sched-s-city --min-ms 400 > freeze-q-sched-s-city.txt 2>&1
exit $code
