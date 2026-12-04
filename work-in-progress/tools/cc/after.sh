#!/bin/bash
# engineer CC: the light readings of a finished same-run A/B (log and present trace only; no trace walk), on its WARM
# phases (after the last phase with more than 5 pipelines being made): after.sh <label> -> tools/cc/after-<label>.txt
# (ffx gate, warmfit, critfit for reference, per-arm stability, per-arm meters incl. processor side, card spans,
# captures by phase when the run has captures).
L=$1
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
R=/e/crash/victory-scarlett-5080-runs
O=$T/cc/after-$L.txt
cd $T || exit 2
W=$(python cc/warmfit.py $L --made-max 5 2>&1)
P=$(echo "$W" | grep -o 'warm_from_phase=[-0-9]*' | cut -d= -f2)
E=$(echo "$W" | grep -o 'warm_from_epoch=[0-9.]*' | cut -d= -f2)
[ -z "$P" ] || [ "$P" -lt 3 ] && P=3
{
  echo "== $L at $(date +%H:%M:%S); warm from phase $P (epoch $E)"
  echo "== result"; grep -a -E '"complete"|"exit|scene_at' $R/bench-$L/result.json 2>&1 | head -5
  echo "== ffx"; python i2/ffx.py $L 2>&1
  echo "== warmfit"; echo "$W"
  echo "== critfit (all phases from 3, for reference only)"; python critfit.py $L 2>&1 | tail -2
  echo "== abstab (warm)"; python cc/abstab.py $L --skip-phases $P 2>&1
  echo "== abmeters (warm)"; python cc/abmeters.py $L --skip-s 0 --from-epoch ${E:-0} 2>&1
  echo "== spans (warm)"; python -W ignore cc/spans.py $L --skip-s 0 --from-epoch ${E:-0} 2>&1
  if [ -d $R/captures-$L ]; then
    echo "== captures by phase"; (cd $R && python "$TEMP/cc/warm.py" $L captures-$L 2>&1)
  fi
} > $O 2>&1
echo "wrote $O"
