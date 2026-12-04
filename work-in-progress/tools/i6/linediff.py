"""linediff.py <labelA> <labelB> [--skip 60] [--min 0.3] [--grep text] (engineer I6): every INFO meter line kind of two runs,
its numbers by position, median over the lines from scene_at + skip s to the end; prints the positions where the two
medians differ by more than 10 % and more than --min (absolute), with the words before the number. Reads only.
"""
import datetime as dt
import json
import re
import statistics as st
import sys
from collections import defaultdict

R = 'E:/crash/victory-scarlett-5080-runs'
ansi = re.compile(r'\x1b\[[0-9;]*m')
num = re.compile(r'-?\d+(?:\.\d+)?')


def scene(label):
    s = json.load(open(f'{R}/bench-{label}/result.json'))['scene_at']
    return dt.datetime.strptime(s, '%m/%d/%Y %H:%M:%S %z').timestamp()


def read(label, skip, grep):
    t0 = scene(label) + skip
    kinds = defaultdict(lambda: defaultdict(list))
    words = {}
    for raw in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        if ' INFO ' not in raw:
            continue
        line = ansi.sub('', raw)
        try:
            t = dt.datetime.fromisoformat(line[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
        except ValueError:
            continue
        if t < t0:
            continue
        body = line[line.index(' INFO ') + 6:].strip()
        if grep and grep not in body:
            continue
        key = re.sub(r'\d', '', body[:70])
        for i, m in enumerate(num.finditer(body)):
            kinds[key][i].append(float(m.group()))
            if (key, i) not in words:
                words[(key, i)] = body[max(0, m.start() - 60):m.start()].split(':')[-1][-60:]
    return kinds, words


def main():
    a = sys.argv[1:]
    opt = {'--skip': 60.0, '--min': 0.3, '--grep': ''}
    for k in list(opt):
        if k in a:
            i = a.index(k); opt[k] = type(opt[k])(a[i + 1]); del a[i:i + 2]
    A, wa = read(a[0], opt['--skip'], opt['--grep'])
    B, _ = read(a[1], opt['--skip'], opt['--grep'])
    print(f'{a[0]} -> {a[1]}: medians, differing by > 10 % and > {opt["--min"]}')
    for key in A:
        if key not in B:
            continue
        out = []
        for i in A[key]:
            if i not in B[key] or len(A[key][i]) < 5 or len(B[key][i]) < 5:
                continue
            x, y = st.median(A[key][i]), st.median(B[key][i])
            if abs(y - x) > opt['--min'] and abs(y - x) > 0.1 * max(abs(x), abs(y)):
                out.append(f'    [{i}] ...{wa[(key, i)]!r}: {x:g} -> {y:g}')
        if out:
            print(f'  {key[:70]}')
            print('\n'.join(out[:12]))


main()
