"""python pairfit.py <label>=<0|1> ...  : frame ms vs kdraws + switch + phase over the A/B phase lines of several bench runs."""
import re,sys,numpy as np
rx=re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
rows=[]
for a in sys.argv[1:]:
    lab,v=a.rsplit('=',1)
    P=[tuple(float(x) for x in m.groups()) for m in map(rx.search,open(f'E:/crash/victory-scarlett-5080-runs/bench-{lab}/stderr.log',encoding='utf-8',errors='replace')) if m]
    P=[p for p in P if p[6]>=3000 and p[4]<150 and p[2]>=100]
    print(f'{lab}: {len(P)} phases, median {np.median([p[4] for p in P]):.1f} ms at {np.median([p[6] for p in P]):.0f} draws')
    for i,p in enumerate(P): rows.append((1,p[6]/1000,float(v),i,p[4],p[3],p[5]))
R=np.array(rows); X=R[:,:4]
for col,n in ((4,'median'),(5,'mean'),(6,'p90')):
    c=np.linalg.lstsq(X,R[:,col],rcond=None)[0]; print(f'{n:6} = {c[0]:.1f} + {c[1]:.2f}*kdraws {c[2]:+.2f}*switch {c[3]:+.2f}*phase   sd {np.std(R[:,col]-X@c):.2f} n {len(R)}')
