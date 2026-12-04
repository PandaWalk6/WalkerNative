# analyse-run1.ps1 (engineer TP1): the heavy readings of tp-prof1-x-city (the sampler's symbols, a trace pass).
# Start ONLY through safe-build.ps1 -Shell powershell. (tprof_read.py, a log parse, is run on its own.)
$tp = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tp'
$label = 'tp-prof1-x-city'
$bench = "E:\crash\victory-scarlett-5080-runs\bench-$label"
$src = 'E:/crash/victory-scarlett-5080-runs/candidate-5080-tprof/crates/victory-gpu/src'
if (Test-Path "$tp\prof-tp1.json") {
    python "$tp\thinan_tp.py" "$tp\prof-tp1.json" --bench $bench --src $src --out "$tp\thinan-tp1.txt" --top 80 --focus-fn "State::tables" --callers-of "NtGdiDdDDI" --callers-of "NtAllocateVirtualMemory" --callers-of "NtFreeVirtualMemory" *> "$tp\thinan-tp1.log"
}
python "$tp\pieces.py" $label *> "$tp\pieces-$label.txt"
exit 0
