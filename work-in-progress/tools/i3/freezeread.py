"""(Engineer I3) python freezeread.py <label> : reads an int-freeze run. The present gaps over 300 ms after 100 s
(freeze.py), then for each: the hang watch's reports (with the driver calls in flight), the slow driver calls
(VICTORY_DRIVER_SLOW_MS) within 2 s of it, the card's own stamps (VICTORY_CARD_SPANS) and the card idle clock / relay
lines of the blocks around it, the frame log's long-frame lines, and the stack dump's per-thread summary lines
("= in ...") plus the first non-ours frames of each thread. Also checks for "left out hook". Reads only."""
import csv, glob, os, re, sys, datetime as dt
R = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
bench = f'{R}/bench-{lab}'
pid = open(f'{bench}/game.pid', encoding='utf-8-sig').read().strip()
made = os.path.getctime(bench)
st, path = min((int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9, p)
               for p in glob.glob(f'{R}/frame-meter/native-present-{pid}-*.csv')
               if int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9 >= made - 30)
rows = []; q0 = None
for r in csv.reader(open(path, newline='')):
    if r[0] == 'ProcessID' or len(r) < 6:
        continue
    q, f = int(r[4]), float(r[5]); q0 = q if q0 is None else q0
    rows.append((int(r[3]), st + (q - q0) / f))
gaps = [(fa, ta, tb) for (fa, ta), (fb, tb) in zip(rows, rows[1:]) if tb - ta >= 0.3 and ta - st >= 100]
u = lambda t: dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]
lines = open(f'{bench}/stderr.log', encoding='utf-8', errors='replace').read().splitlines()
print(f'{lab}: {len(rows)} presents; "left out hook" lines: {sum("left out hook" in l for l in lines)}')
def stamp(l):
    try:
        return dt.datetime.fromisoformat(l[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
    except ValueError:
        return None
for fa, ta, tb in gaps:
    print(f'\n== gap {1000 * (tb - ta):.0f} ms after guest frame {fa}: {u(ta)} -> {u(tb)} UTC ({ta - st:.1f} s)')
    for i, l in enumerate(lines):
        t = stamp(l)
        if t is None or not (ta - 2 <= t <= tb + 2):
            continue
        if ('hang watch' in l or 'driver call took long' in l or "card's own stamps" in l or "the card's clock per frame" in l
                or 'the relay per frame' in l or 'framelog' in l and ('long' in l or 'ms' in l)):
            print('  ' + l[11:23] + ' ' + l[60:900])
    # stack dumps go to stderr without stamps: print the summary lines after each "stacks follow" in the window
    for i, l in enumerate(lines):
        if 'hang watch: stacks follow' in l:
            # find the stamp of the report before it
            j = i - 1
            while j > 0 and stamp(lines[j]) is None:
                j -= 1
            t = stamp(lines[j])
            if t is None or not (ta - 2 <= t <= tb + 2):
                continue
            k = i + 1
            while k < len(lines) and 'stacks end' not in lines[k] and k < i + 20000:
                s = lines[k]
                if s.startswith('  thread ') or s.strip().startswith('= in') or re.search(r'#\s?[0-3] ', s):
                    print('   ' + s[:220])
                k += 1
