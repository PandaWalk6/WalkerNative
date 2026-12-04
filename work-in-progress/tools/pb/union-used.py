"""(Engineer PB2, 2026-12-01) union-used.py <trial pipelines dir> <bench pipelines dir> <log>

For the owner's trial cache 2 (the lead's option 1): the used list becomes HIS used list (his order, first) followed by
the bench's used keys he does not have; the book (known-pipelines.bin / known-shaders.bin, copies) gets the bench's
records of those used keys it lacks, and the shader containers they name that it lacks, APPENDED (the files are only
ever appended to; a run does the same). The bench folder is only read (its book is live: only whole records are read).
Then everything is read back with the same walk as the program (pipeline/known.rs walk_pipelines / walk_shaders) and
checked: old records unchanged in place, every used key in the book, every shader a record names present.
"""
import hashlib
import struct
import sys

trial, bench, log = sys.argv[1], sys.argv[2], sys.argv[3]
out = open(log, 'a', encoding='utf-8')


def say(t):
    print(t)
    out.write(t + '\n')
    out.flush()


def walk_pipelines(path):
    b = open(path, 'rb').read()
    at, recs = 0, []
    while at + 4 <= len(b):
        n = struct.unpack_from('<I', b, at)[0]
        if at + 4 + n > len(b):
            break
        recs.append(b[at + 4:at + 4 + n])
        at += 4 + n
    return recs, at, len(b)


def walk_shaders(path):
    b = open(path, 'rb').read()
    at, recs = 0, {}
    while at + 37 <= len(b):
        size = struct.unpack_from('<I', b, at + 33)[0]
        if at + 37 + size > len(b):
            break
        recs[b[at + 1:at + 33]] = b[at:at + 37 + size]
        at += 37 + size
    return recs, at, len(b)


def shader_hashes(entry):
    # entry: key(16) count(1) then count x (stage 1 + hash 32), then graphics flag and state
    count = entry[16]
    return [entry[17 + i * 33 + 1:17 + i * 33 + 33] for i in range(count)]


def used(path):
    return [l.strip() for l in open(path, encoding='utf-8', errors='replace') if l.strip()]


his_used = used(trial + '/early-pipelines.txt')
bench_used = used(bench + '/early-pipelines.txt')
open(trial + '/bench-early-snapshot.txt', 'w', encoding='utf-8').write('\n'.join(bench_used) + '\n')
hs = set(his_used)
extra = [k for k in dict.fromkeys(bench_used) if k not in hs]
say(f'used: his {len(his_used)}, bench {len(bench_used)} (snapshot kept as bench-early-snapshot.txt), bench not in his {len(extra)}')

t_recs, t_end, t_len = walk_pipelines(trial + '/known-pipelines.bin')
t_sh, ts_end, ts_len = walk_shaders(trial + '/known-shaders.bin')
assert t_end == t_len and ts_end == ts_len, 'trial book has a torn end'
t_keys = {r[:16].hex() for r in t_recs}
b_recs, _, _ = walk_pipelines(bench + '/known-pipelines.bin')
b_by_key = {}
for r in b_recs:
    b_by_key.setdefault(r[:16].hex(), r)
b_sh, _, _ = walk_shaders(bench + '/known-shaders.bin')
need = [k for k in extra if k not in t_keys]
add_p, add_s, missing = [], {}, []
for k in need:
    r = b_by_key.get(k)
    if r is None:
        missing.append(k)
        continue
    ok = True
    for h in shader_hashes(r):
        if h in t_sh or h in add_s:
            continue
        if h in b_sh:
            add_s[h] = b_sh[h]
        else:
            ok = False
    if ok:
        add_p.append(r)
    else:
        missing.append(k)
say(f'book: his {len(t_recs)} pipelines, {len(t_sh)} shaders; bench used keys not in his book {len(need)}: '
    f'{len(add_p)} added with {len(add_s)} new shaders, {len(missing)} not addable (not whole in the bench book)')

before = {p: hashlib.sha256(open(trial + '/' + p, 'rb').read()).hexdigest() for p in ('known-pipelines.bin', 'known-shaders.bin')}
with open(trial + '/known-shaders.bin', 'ab') as f:
    for rec in add_s.values():
        f.write(rec)
with open(trial + '/known-pipelines.bin', 'ab') as f:
    for r in add_p:
        f.write(struct.pack('<I', len(r)) + r)
addable = set(r[:16].hex() for r in add_p)
union = his_used + [k for k in extra if k in t_keys or k in addable]
with open(trial + '/early-pipelines.txt', 'w', encoding='utf-8', newline='\n') as f:
    f.write('\n'.join(union) + '\n')

# Read back.
n_recs, n_end, n_len = walk_pipelines(trial + '/known-pipelines.bin')
n_sh, ns_end, ns_len = walk_shaders(trial + '/known-shaders.bin')
assert n_end == n_len and ns_end == ns_len, 'torn end after append'
assert n_recs[:len(t_recs)] == t_recs, 'old pipeline records changed'
assert all(n_sh[h] == t_sh[h] for h in t_sh), 'old shader records changed'
keys = {r[:16].hex() for r in n_recs}
u = used(trial + '/early-pipelines.txt')
uset = set(u)
assert len(uset) == len(u), 'a key listed twice'
assert all(k in keys for k in u), 'a used key is not in the book'
assert all(h in n_sh for r in n_recs if r[:16].hex() in uset for h in shader_hashes(r)), 'a used record names a missing shader'
say(f'after: book {len(n_recs)} pipelines (+{len(n_recs) - len(t_recs)}), {len(n_sh)} shaders (+{len(n_sh) - len(t_sh)}); '
    f'used list {len(u)} (his {len(his_used)} + {len(u) - len(his_used)}); read back: old records unchanged, every used key '
    f'in the book, every shader they name present')
