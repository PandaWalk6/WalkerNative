#!/bin/bash
# (Engineer Q1) the line attribution of both affinity arms from the same second (pair.py cut).
cd /e/crash/victory-scarlett-5080-runs/fault-sites/tools/q1
python -I lineattr_q1.py q-t-aff-off-s-city --warm-epoch 1796230379.04 > attr-q-t-aff-off-s-city.txt 2>&1 || exit 1
python -I lineattr_q1.py q-t-aff-on-s-city --warm-epoch 1796234054.38 > attr-q-t-aff-on-s-city.txt 2>&1
