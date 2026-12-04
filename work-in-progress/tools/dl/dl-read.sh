#!/bin/bash
# dl-read.sh (engineer DL1): what a dl- run's log says about DLSS. Reads only.
#   bash dl-read.sh <label>
L=${1:?label}
B=/e/crash/victory-scarlett-5080-runs/bench-$L
[ -d "$B" ] || { echo "no $B"; exit 1; }
echo "== result"; grep -E '"(scene_at|complete|fps|frame_ms|min_fps|draws|dropped_draws|game_exit_code|forced_shutdown)"' "$B/result.json"
cat "$B/pipelines-at-play.txt" 2>/dev/null
echo "== stdout: dlss / bound / build"; grep -E "^(dlss|build|console|bound) " "$B/stdout.log" | head -20
echo "== presented"; grep -m3 -E "presenting to a window|display mode reported|window fitted" "$B/stderr.log" | cut -c1-220
echo "== DLSS lines (first 60, timestamps cut)"; grep -E "dlss|DLSS|fidelityfx" "$B/stderr.log" | grep -v "told FFX" | sed -E 's/^[0-9T:.-]+Z +//' | cut -c1-400 | head -60
echo "== NGX's own lines (first 80)"; grep -E "NGX: " "$B/stderr.log" | sed -E 's/^[0-9T:.-]+Z +//' | cut -c1-300 | head -80
echo "== NGX's own lines about the updater, OTA, models, snippets, paths"; grep -E "NGX: " "$B/stderr.log" | grep -i -E "updat|ota|model|snippet|path|load|dll|download|cms" | sed -E 's/^[0-9T:.-]+Z +//' | cut -c1-300 | head -40
echo "== the last DLSS counters"; grep "DLSS since the start" "$B/stderr.log" | tail -2 | sed -E 's/^[0-9T:.-]+Z +//' | cut -c1-300
echo "== errors and panics"; grep -E " ERROR |panicked|device removed|DEVICE_REMOVED" "$B/stderr.log" | head -10 | cut -c1-300
echo "== captures"; ls "/e/crash/victory-scarlett-5080-runs/captures-$L" 2>/dev/null | grep -v ops | tr '\n' ' '; echo
