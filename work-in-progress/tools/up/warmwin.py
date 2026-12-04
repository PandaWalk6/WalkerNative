# warmwin.py <label>... [--from S] [--to S] (engineer U2): per run, the 1-s frame lines between scored start + S and
# + T seconds: how many had pipelines being made ("(N being made)"), the seconds where it was, and the sum. Reads only.
import re, sys, json, datetime as dt
args = sys.argv[1:]
frm = float(args[args.index('--from') + 1]) if '--from' in args else 20
to = float(args[args.index('--to') + 1]) if '--to' in args else 213
labs = [a for i, a in enumerate(args) if not a.startswith('--') and (i == 0 or args[i - 1] not in ('--from', '--to'))]
ansi = re.compile(r'\x1b\[[0-9;]*m')
for lab in labs:
    b = f'E:/crash/victory-scarlett-5080-runs/bench-{lab}'
    res = json.load(open(f'{b}/result.json', encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    n = made = 0; total = 0; secs = []
    for line in open(f'{b}/stderr.log', encoding='utf-8', errors='replace'):
        if 'ms/frame' not in line or 'being made' not in line:
            continue
        line = ansi.sub('', line)
        t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp() - anchor
        if not (frm <= t <= to):
            continue
        m = re.search(r'\((\d+) being made\)', line)
        if not m:
            continue
        n += 1
        k = int(m.group(1))
        if k:
            made += 1; total += k; secs.append(f'{t:.0f}:{k}')
    print(f'{lab}: {n} frame lines in +{frm:.0f}..+{to:.0f} s; with pipelines being made {made} (sum {total}); at ' + (', '.join(secs[:40]) or 'none'))
