# analyse-rootviews.ps1 (engineer TP1): the sampler's subtrees of the root-view functions in tp-prof1-x-city
# (prof-tp1.json): where a root view bind's time goes. Start ONLY through safe-build.ps1 -Shell powershell.
$tp = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tp'
$bench = 'E:\crash\victory-scarlett-5080-runs\bench-tp-prof1-x-city'
$src = 'E:/crash/victory-scarlett-5080-runs/candidate-5080-tprof/crates/victory-gpu/src'
python "$tp\thinan_tp.py" "$tp\prof-tp1.json" --bench $bench --src $src --out "$tp\thinan-tp1-rootviews.txt" --top 40 --tree-min 0.05 --focus-fn "State::root_srv_table" --focus-fn "State::root_view_memo" --focus-fn "State::root_uav" --focus-fn "draw::root_view" --callers-of "shadow::lookup" *> "$tp\thinan-tp1-rootviews.log"
exit 0
