"""(Engineer I3) python heaps.py <label> [<from s after scene_at>=60] : when the run made card-memory heaps, from the
5-s housekeeping lines: page-pool heaps (pool line "heaps N (..)"), texture blocks ("memory in blocks: X MB of
textures"), staging blocks ("staging blocks: N alive"), windows made, send buffers alive, host copies the host renders
to. Prints each increase with its window's end time (UTC and seconds after scene_at). Reads only."""
import re, sys, json, datetime as dt
R = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
since = float(sys.argv[2]) if len(sys.argv) > 2 else 60.0
r = json.load(open(f'{R}/bench-{lab}/result.json', encoding='utf-8-sig'))
s0 = dt.datetime.strptime(r['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
pats = {
    'page heaps': re.compile(r'texture pages \(VICTORY_PAGE_POOL=1\):.*? heaps (\d+) \('),
    'texture blocks MB': re.compile(r'memory in blocks \(VICTORY_TEXTURE_POOL=0 turns them off\): (\d+) MB of textures'),
    'staging blocks': re.compile(r'staging blocks: (\d+) alive'),
    'windows made': re.compile(r'windows made: \d+ in the last 5 s \d+ MB, \d+ let go in the last 5 s; (\d+) made since'),
    'send buffers': re.compile(r'holders: send buffers (\d+) alive'),
    'render copies': re.compile(r'host copies the host renders to or writes: (\d+) alive'),
}
last = {}
for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
    if not ln.startswith('20'):
        continue
    for k, p in pats.items():
        m = p.search(ln)
        if not m:
            continue
        v = int(m.group(1))
        t = dt.datetime.fromisoformat(ln[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
        if k in last and v > last[k] and t - s0 >= since:
            print(f'{lab}: +{t - s0:5.0f} s {ln[11:23]} {k} {last[k]} -> {v}')
        last[k] = v
