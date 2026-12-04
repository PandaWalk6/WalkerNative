# rt/merge-early.py <dst cache> <src cache folder> (engineer RT4): adds to rays-caches\<dst>\pipelines\early-pipelines.txt
# the pipeline keys another cache's runs used (its early-pipelines.txt) that dst lacks, so `victory warm --used` makes
# them with dst's own switches (a city run on a rays cache that only saw the prison). Reads the source only.
import sys
R = 'E:/crash/victory-scarlett-5080-runs/'
dst = R + 'rays-caches/' + sys.argv[1] + '/pipelines/early-pipelines.txt'
src = R + sys.argv[2] + '/pipelines/early-pipelines.txt'
have = open(dst, encoding='ascii').read().split()
seen = set(have)
add = [k for k in open(src, encoding='ascii').read().split() if k not in seen]
# The file may not end with a line break: one first, so the first key added is not glued to the last one there.
last = open(dst, 'rb').read()[-1:]
with open(dst, 'a', encoding='ascii', newline='\n') as f:
    if last not in (b'', b'\n'):
        f.write('\n')
    for k in add:
        f.write(k + '\n')
print(f'merge-early: {len(have)} keys in {dst}, {len(add)} added from {src}')
