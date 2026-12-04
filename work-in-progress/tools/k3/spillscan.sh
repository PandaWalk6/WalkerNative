#!/bin/bash
# K3: programs of the title that keep a value in a VGPR lane (v_writelane with a constant lane) and read it back
# (v_readlane with a constant lane) from the same VGPR: the spill idiom the water's tiled light programs use.
OUT=/e/crash/victory-scarlett-5080-runs/k3-water/spill-scan.txt
cd /e/crash/victory-scarlett-5080-runs
./planes-10/victory.exe shader-info --disasm /e/crash/game/shaders.rpf 2>/dev/null | awk '
function flush() { if (name != "") { hit = ""; for (v in w) if (v in r) hit = hit " " v; if (hit != "") { n++; print name " |" hit } total++ } }
/^E:\/crash\/game\/shaders.rpf@/ { flush(); name = $0; delete w; delete r; next }
/v_writelane_b32 v[0-9]+, s[0-9]+, [0-9]+[[:space:]]*$/ { split($0, a, "v_writelane_b32 "); split(a[2], b, ","); w[b[1]] = 1 }
/v_readlane_b32 s[0-9]+, v[0-9]+, [0-9]+[[:space:]]*$/ { split($0, a, "v_readlane_b32 "); split(a[2], b, ", "); r[b[2]] = 1 }
END { flush(); print "containers " total ", with the spill idiom " n }' > $OUT
tail -1 $OUT
