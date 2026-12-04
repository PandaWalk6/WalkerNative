"""(Engineer T5) Tally translated shaders in the bind cache: table root CBVs / SRVs and root-signature cost (engineer T5).
usage: cachescan.py <cache\\shaders dir> ['YYYY-MM-DD HH:MM' only files written since]"""
import os, struct, sys, collections, time

root = sys.argv[1]
since = time.mktime(time.strptime(sys.argv[2], '%Y-%m-%d %H:%M')) if len(sys.argv) > 2 else 0
STAGES = None


def decode(b):
    o = [4]
    def w():
        v = struct.unpack_from('<I', b, o[0])[0]; o[0] += 4; return v
    def take(n):
        s = b[o[0]:o[0] + n]; o[0] += n; return s
    stage = w(); take(w())
    ud = [tuple(w() for _ in range(4)) for _ in range(w())]
    for _ in range(w()):
        take(16)
    take(w() * 40)
    rc, rs, ru = take(w()), take(w()), take(w())
    take(w() * 20)
    take(w() * 8)
    n = w()
    reads = None if n == 0xffffffff else [(w(), w()) for _ in range(n)]
    tc = [(w(), w()) for _ in range(w())]
    ts = [(w(), w()) for _ in range(w())]
    return stage, ud, len(rc), len(rs), len(ru), reads, tc, ts


rows = []
for d, _, files in os.walk(root):
    for f in files:
        p = os.path.join(d, f)
        if os.path.getmtime(p) < since:
            continue
        b = open(p, 'rb').read()
        if b[:4] != b'VSH1':
            continue
        try:
            rows.append(decode(b))
        except Exception:
            pass
print(len(rows), 'entries')
names = {0: 'Ls', 1: 'Hs', 2: 'Es', 3: 'Gs', 4: 'Vs', 5: 'Ps', 6: 'Ms', 7: 'Cs'}
by = collections.defaultdict(collections.Counter)
for stage, ud, rc, rs, ru, reads, tc, ts in rows:
    user = (max((u[0] + 1 for u in ud), default=0) + 3) // 4 * 4
    cost = user + 2 * (rc + rs + ru + len(tc) + len(ts))
    budget = 60 if stage == 7 else 30
    c = by[names.get(stage, stage)]
    c['n'] += 1
    if tc:
        c['with table CBVs'] += 1
        c['... and table SRVs' if ts else '... no table SRV'] += 1
        c['... table SRVs (sum)'] += len(ts)
        c['... cost >= budget-2'] += cost >= budget - 2
        c['... user dwords (sum)'] += user
        c['... table CBVs (sum)'] += len(tc)
    else:
        c['no table CBV, table SRVs' if ts else 'no table CBV, none'] += 1
for s, c in by.items():
    print(s, dict(c))
