import json, sys, collections
import numpy as np
for lab in sys.argv[1:]:
    d = json.load(open(f'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/sl/attr-{lab}.json'))
    rows = d['rows']
    print(f'=== {lab}: {len(rows)} warm rows')
    tops = []
    for r in rows:
        t = r.get('top')
        if not t: continue
        t = dict(t); t['dur'] = r['dur']; t['frame'] = r['frame']
        tops.append(t)
    def big(t):
        sp = sum(t['spans'].values()) if t.get('spans') else 0
        lp = max(p[1] for p in t['pieces_t']) if t.get('pieces_t') else 0
        return t['calls'] >= 3000 and lp < 20 and t['queue'] == 'Q0'
    B = [t for t in tops if big(t)]
    print('tops', len(tops), 'big Q0 (>=3000 calls, no piece >=20 ms):', len(B), ' in frames >50:', sum(t['dur']>50 for t in B), ' >100:', sum(t['dur']>100 for t in B))
    def q(xs, name):
        xs = np.array(xs, float)
        print(f'  {name:42s} p10 {np.percentile(xs,10):8.2f}  median {np.median(xs):8.2f}  p90 {np.percentile(xs,90):8.2f}  mean {xs.mean():8.2f}')
    for cls, sel in (('all big', B), ('big, frame 50-100', [t for t in B if 50 < t['dur'] <= 100]), ('big, frame 35-50', [t for t in B if 35 < t['dur'] <= 50])):
        if not sel: continue
        print(f' -- {cls}: {len(sel)}')
        q([t['calls'] for t in sel], 'calls')
        q([t['pieces'] for t in sel], 'pieces')
        q([t['recorded'] for t in sel], 'recorded (title begin->close) ms')
        q([t['hands'][0] for t in sel], 'first piece handed (after begin) ms')
        q([t['hands'][-1]-t['hands'][0] for t in sel], 'first hand -> last hand ms')
        q([t['pieces_t'][0][0]-t['hands'][0] for t in sel], 'first hand -> first piece starts ms')
        q([t['queued'] for t in sel], 'queued (all pieces) ms')
        q([t['wall'] for t in sel], 'translation wall (sum pieces) ms')
        q([t['cpu'] for t in sel], 'translation on a processor ms')
        q([t['wall'] - t['backlog_at_close'] for t in sel], 'translated before the close ms')
        q([t['backlog_at_close'] for t in sel], 'translation left at close ms')
        q([t['tail'] for t in sel], 'close -> done ms')
        q([t['held'] for t in sel], 'the line held by it ms')
        q([t['threads'] for t in sel], 'threads')
        q([1000*t['cpu']/max(1,t['calls']) for t in sel], 'us per call (cpu)')
        c = np.array([t['counts'] for t in sel if t['counts']], float)
        if len(c):
            names = ['draws','dispatches','indirect','pipelines','tables/root','copies','barriers','other']
            print('   counts mean: ' + ', '.join(f'{n} {v:.0f}' for n, v in zip(names, c.mean(0))))
            ex = c[:,0]+c[:,1]+c[:,2]
            q([1000*t['cpu']/max(1,e) for t, e in zip([t for t in sel if t['counts']], ex)], 'us per execution (draw+disp+indirect)')
        print('   by recording thread:', collections.Counter(t['rec_thread'] for t in sel).most_common())
        print('   list kind:', collections.Counter(t['list_kind'] for t in sel).most_common(), ' sub_lists median', np.median([t['sub_lists'] for t in sel]))
        sp = collections.Counter()
        for t in sel:
            for k, v in (t['spans'] or {}).items(): sp[k] += v
        print('   long spans inside (ms per list):', ', '.join(f'{k} {v/len(sel):.2f}' for k, v in sp.most_common(5)))
        named = collections.Counter()
        for t in sel:
            for n in t.get('named') or []: named[str(n)[:160]] += 1
        print('   named slow pieces:', named.most_common(4))
