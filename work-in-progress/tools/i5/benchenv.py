"""(I5) benchenv.py: what a bench run's settings really are, against play-3070.ps1's plain path.

  benchenv.py more <set file> <plain-settings.json>      -> the -More string a launcher needs so that its settings
                                                             equal run.ps1's for that Set (minus the lines below)
  benchenv.py diff <launcher show-settings.json> <bench env.txt>   -> every key whose value differs, classed

run.ps1 (read only): base env.txt lines minus VICTORY_AB/CAPTURE/DATA_DIR/GAME_DIR and minus the Set's names, then
VICTORY_GRAPHICS_NO_BACK=1, VICTORY_STORE_BESIDE=1 and the Set, all through play-3070's -More; play-3070 writes its
$set + VICTORY_AUTO_INPUT to env.txt. Lines a launcher must NOT carry: paths, capture and scripted input.
"""
import json
import sys

BASE = r'E:\crash\victory-scarlett-5080-runs\bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt'
PATHS = {'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR', 'VICTORY_PRESENT_TRACE_DIR'}
CAPTURE = {'VICTORY_CAPTURE', 'VICTORY_CAPTURE_FRAMES'}
INPUT = {'VICTORY_KEYS', 'VICTORY_KEYS_ONLY', 'VICTORY_KEYS_FRAME', 'VICTORY_AUTO_INPUT'}
CHECKS = {'VICTORY_TOLD_CHECK', 'VICTORY_CARD_CHECK', 'VICTORY_LEDGER_ALLOC_SITES', 'VICTORY_REFCLASS', 'VICTORY_AB'}


def pairs(lines):
    out = {}
    for l in lines:
        l = l.strip().lstrip('\ufeff')
        if l and '=' in l:
            k, v = l.split('=', 1)
            out[k.strip()] = v
    return out


def bench_more(set_text):
    extra = ['VICTORY_GRAPHICS_NO_BACK=1', 'VICTORY_STORE_BESIDE=1'] + [p for p in set_text.strip().split(';') if p]
    names = {p.split('=')[0] for p in extra}
    base = [l for l in open(BASE, encoding='utf-8-sig').read().splitlines()
            if l and l.split('=')[0] not in ('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR')
            and l.split('=')[0] not in names]
    return pairs(base + extra)


def cls(k):
    return 'path' if k in PATHS else 'capture' if k in CAPTURE else 'input' if k in INPUT else 'check' if k in CHECKS else 'SETTING'


if sys.argv[1] == 'more':
    want = bench_more(open(sys.argv[2], encoding='utf-8-sig').read())
    plain = json.load(open(sys.argv[3], encoding='utf-8-sig'))['settings']
    more = []
    for k, v in want.items():
        if cls(k) != 'SETTING':
            continue
        if plain.get(k) != v:
            more.append(f'{k}={v}')
    print(';'.join(more))
    print(f'# {len(more)} settings differ from the plain path; left out: '
          + ', '.join(f'{k}({cls(k)})' for k in want if cls(k) != 'SETTING'), file=sys.stderr)
else:
    show = json.load(open(sys.argv[2], encoding='utf-8-sig'))['settings']
    env = pairs(open(sys.argv[3], encoding='utf-8-sig').read().splitlines())
    n = 0
    for k in sorted(set(show) | set(env)):
        a, b = show.get(k), env.get(k)
        if a != b:
            n += 1
            print(f'{cls(k):8} {k}: launcher={a!r} bench={b!r}')
    print(f'{n} keys differ; SETTING lines among them: {sum(1 for k in set(show) | set(env) if show.get(k) != env.get(k) and cls(k) == "SETTING")}')
