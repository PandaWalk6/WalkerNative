"""(Engineer F) Creates in play by site, from a run with VICTORY_CREATE_SITES=1 (+ VICTORY_DRIVER_SLOW_MS).
  python sites.py selftest <build-folder>            load the build's pdb and resolve one known function back
  python sites.py read <label> [--build B] [--skip S] [--frames N]
Reads bench-<label>\\stderr.log line by line (never whole), from result.json's scene_at (+ S seconds, default 0):
  1. per site: creates, total ms, per second, longest, heap type, buffer bytes, threads, and the site's chain
     resolved offline against <B>\\victory.pdb (dbghelp; inline frames included; our drvmeter frames dropped);
  2. every slow call (VICTORY_DRIVER_SLOW_MS) in that span, in clusters of calls ending within 3 ms of each other,
     each cluster ordered by when its calls BEGAN (end - ms), with the create site where there is one.
Reads only."""
import sys, os, re, json, ctypes, datetime, collections
import ctypes.wintypes as wt

RUNS = r'E:\crash\victory-scarlett-5080-runs'


class SYMBOL_INFOW(ctypes.Structure):
    _fields_ = [('SizeOfStruct', wt.ULONG), ('TypeIndex', wt.ULONG), ('Reserved', ctypes.c_uint64 * 2),
                ('Index', wt.ULONG), ('Size', wt.ULONG), ('ModBase', ctypes.c_uint64), ('Flags', wt.ULONG),
                ('Value', ctypes.c_uint64), ('Address', ctypes.c_uint64), ('Register', wt.ULONG), ('Scope', wt.ULONG),
                ('Tag', wt.ULONG), ('NameLen', wt.ULONG), ('MaxNameLen', wt.ULONG), ('Name', ctypes.c_wchar * 1024)]


class LINEW64(ctypes.Structure):
    _fields_ = [('SizeOfStruct', wt.DWORD), ('Key', ctypes.c_void_p), ('LineNumber', wt.DWORD),
                ('FileName', ctypes.c_wchar_p), ('Address', ctypes.c_uint64)]


class Dbg:
    BASE = 0x140000000

    def __init__(self, exe):
        d = self.d = ctypes.WinDLL(r'C:\Windows\System32\dbghelp.dll')
        self.h = wt.HANDLE(0x5F17E5)
        u64, p = ctypes.c_uint64, ctypes.POINTER
        d.SymSetOptions.argtypes = [wt.DWORD]
        d.SymInitializeW.argtypes = [wt.HANDLE, wt.LPCWSTR, wt.BOOL]
        d.SymLoadModuleExW.argtypes = [wt.HANDLE, wt.HANDLE, wt.LPCWSTR, wt.LPCWSTR, u64, wt.DWORD, ctypes.c_void_p, wt.DWORD]
        d.SymLoadModuleExW.restype = u64
        d.SymFromAddrW.argtypes = [wt.HANDLE, u64, p(u64), p(SYMBOL_INFOW)]
        d.SymFromNameW.argtypes = [wt.HANDLE, wt.LPCWSTR, p(SYMBOL_INFOW)]
        d.SymGetLineFromAddrW64.argtypes = [wt.HANDLE, u64, p(wt.DWORD), p(LINEW64)]
        d.SymAddrIncludeInlineTrace.argtypes = [wt.HANDLE, u64]
        d.SymAddrIncludeInlineTrace.restype = wt.DWORD
        d.SymQueryInlineTrace.argtypes = [wt.HANDLE, u64, wt.DWORD, u64, u64, p(wt.DWORD), p(wt.DWORD)]
        d.SymFromInlineContextW.argtypes = [wt.HANDLE, u64, wt.ULONG, p(u64), p(SYMBOL_INFOW)]
        d.SymGetLineFromInlineContextW.argtypes = [wt.HANDLE, u64, wt.ULONG, u64, p(wt.DWORD), p(LINEW64)]
        d.SymSetOptions(0x2 | 0x10 | 0x200)  # undecorated names, lines, no dialogs
        if not d.SymInitializeW(self.h, os.path.dirname(exe), False):
            raise SystemExit('SymInitializeW failed')
        if not d.SymLoadModuleExW(self.h, None, exe, None, self.BASE, 0, None, 0):
            raise SystemExit('SymLoadModuleExW failed: %d' % ctypes.GetLastError())
        self.memo = {}

    @staticmethod
    def _sym():
        s = SYMBOL_INFOW()
        s.SizeOfStruct, s.MaxNameLen = 88, 1024
        return s

    @staticmethod
    def _short(path):
        path = path.replace('/', '\\')
        for key in ('\\crates\\', '\\src\\', '\\registry\\src\\'):
            if key in path:
                return path[path.index(key) + len(key):]
        return path.rsplit('\\', 1)[-1]

    def _line(self, addr, ctx):
        ln, disp = LINEW64(), wt.DWORD()
        ln.SizeOfStruct = ctypes.sizeof(LINEW64)
        ok = (self.d.SymGetLineFromInlineContextW(self.h, addr, ctx, 0, ctypes.byref(disp), ctypes.byref(ln)) if ctx
              else self.d.SymGetLineFromAddrW64(self.h, addr, ctypes.byref(disp), ctypes.byref(ln)))
        return '%s:%d' % (self._short(ln.FileName), ln.LineNumber) if ok and ln.FileName else '?'

    def frames(self, off):
        """The functions at program offset `off` (a return address), innermost inline frame first."""
        if off in self.memo:
            return self.memo[off]
        a = self.BASE + off - 1
        out, disp = [], ctypes.c_uint64()
        n = self.d.SymAddrIncludeInlineTrace(self.h, a)
        ctx, idx = wt.DWORD(), wt.DWORD()
        if n and self.d.SymQueryInlineTrace(self.h, a, 0, a, a, ctypes.byref(ctx), ctypes.byref(idx)):
            for i in range(n):
                s = self._sym()
                if self.d.SymFromInlineContextW(self.h, a, ctx.value + i, ctypes.byref(disp), ctypes.byref(s)):
                    out.append((s.Name, self._line(a, ctx.value + i), True))
        s = self._sym()
        if self.d.SymFromAddrW(self.h, a, ctypes.byref(disp), ctypes.byref(s)):
            out.append((s.Name, self._line(a, 0), False))
        else:
            out.append(('+%#x' % off, '?', False))
        self.memo[off] = out
        return out


def ours(name):
    """Frames that say nothing about the caller: the meter itself, the windows crate's wrappers, core plumbing."""
    return not (name.startswith('victory_gpu::drvmeter') or name.startswith('windows::') or name.startswith('core::')
                or name.startswith('windows_core::') or name.startswith('std::'))


def resolve_chain(dbg, chain, keep):
    shown = []
    for part in chain.split(' < '):
        if not part.startswith('+'):
            shown.append(part)
            continue
        for name, line, inl in dbg.frames(int(part[1:], 16)):
            if ours(name):
                shown.append('%s%s (%s)' % ('[inl] ' if inl else '', re.sub(r'<.*', '<..>', name), line))
    return shown[:keep]


ANSI = re.compile(r'\[[0-9;]*m')
FPS = re.compile(r', (\d+) draws/frame')
TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
NEW = re.compile(r'create site s(\d+) \(VICTORY_CREATE_SITES\): (\w+), heap type (-?\d+), (\d+) bytes, first on thread "([^"]*)" at frame (\d+): chain (.*)$')
ALSO = re.compile(r'create site s(\d+) \(VICTORY_CREATE_SITES\): also on thread "([^"]*)" at frame (\d+)')
FIVE = re.compile(r'creates by site in the last 5 s \(VICTORY_CREATE_SITES\) at frame (\d+): (\d+) in ([\d.]+) ms: (.*)$')
ITEM = re.compile(r's(\d+) (\w+) heap (-?\d+) (\d+) in ([\d.]+) ms \(longest ([\d.]+), bytes (\d+)\.\.(\d+), run total (\d+)\)')
SLOW = re.compile(r'driver call took long \(VICTORY_DRIVER_SLOW_MS\): (\w+(?: Reset)?) ([\d.]+) ms on thread (\d+) "([^"]*)" \(frame (\d+)\): (.*?); in flight on other threads at its end: (.*?); (card [^;]*|-)(?:; create site s(\d+))?\s*$')


def when(line):
    m = TS.match(line)
    return datetime.datetime.strptime(m.group(1)[:26], '%Y-%m-%dT%H:%M:%S.%f') if m else None


def read(label, build, skip, keep):
    bench = os.path.join(RUNS, 'bench-' + label)
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    if res.get('scene_at'):
        start = datetime.datetime.strptime(res['scene_at'][:19], '%m/%d/%Y %H:%M:%S')
    else:  # the harness's own rule: the first report of 1000+ draws a frame, plus 60 s
        start = None
        for line in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
            m = 'draws/frame' in line and FPS.search(ANSI.sub('', line))
            if m and int(m.group(1)) >= 1000:
                start = when(ANSI.sub('', line)) + datetime.timedelta(seconds=60)
                break
        print('no scene_at in result.json: scored start from the log, %s UTC' % start)
    start += datetime.timedelta(seconds=skip)
    sites, threads = {}, collections.defaultdict(list)
    tot = collections.defaultdict(lambda: [0, 0.0, 0.0, 10**18, 0])  # n, ms, longest, lo, hi
    slow, first5, last5, n5 = [], None, None, 0
    with open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace') as f:
        for line in f:
            if 'VICTORY_CREATE_SITES' not in line and 'VICTORY_DRIVER_SLOW_MS): ' not in line:
                continue
            line = ANSI.sub('', line)
            t = when(line)
            m = NEW.search(line)
            if m:
                sites[int(m.group(1))] = dict(kind=m.group(2), heap=int(m.group(3)), bytes=int(m.group(4)),
                                              frame=int(m.group(6)), at=t, chain=m.group(7))
                threads[int(m.group(1))].append(m.group(5))
                continue
            m = ALSO.search(line)
            if m:
                threads[int(m.group(1))].append(m.group(2))
                continue
            if t is None or t < start:
                continue
            m = FIVE.search(line)
            if m:
                if first5 is None:
                    first5 = t  # its counts began before the span: left out
                    continue
                last5, n5 = t, n5 + 1
                for it in ITEM.finditer(m.group(4)):
                    r = tot[int(it.group(1))]
                    r[0] += int(it.group(4)); r[1] += float(it.group(5)); r[2] = max(r[2], float(it.group(6)))
                    r[3] = min(r[3], int(it.group(7))); r[4] = max(r[4], int(it.group(8)))
                continue
            m = SLOW.search(line)
            if m:
                ms = float(m.group(2))
                slow.append(dict(end=t, begin=t - datetime.timedelta(milliseconds=ms), call=m.group(1), ms=ms,
                                 tid=m.group(3), thread=m.group(4), frame=int(m.group(5)), what=m.group(6),
                                 flight=m.group(7), site=m.group(9)))
    span = (last5 - first5).total_seconds() if first5 and last5 else 0
    dbg = Dbg(os.path.join(RUNS, build, 'victory.exe'))
    allc = sum(r[0] for r in tot.values())
    allms = sum(r[1] for r in tot.values())
    print('steady span: %s .. %s UTC (%.0f s, %d five-second lines); creates %d (%.1f/s), %.0f ms in them (%.1f ms/s)'
          % (first5, last5, span, n5, allc, allc / max(span, 1), allms, allms / max(span, 1)))
    print('sites seen in the whole run: %d' % len(sites))
    print('\n== per site, steady span (most time first) ==')
    for sid, r in sorted(tot.items(), key=lambda kv: -kv[1][1]):
        s = sites.get(sid, {})
        print('s%d %s heap %s: %d (%.2f/s), %.1f ms, longest %.2f, bytes %d..%d; threads %s; first at frame %s'
              % (sid, s.get('kind'), s.get('heap'), r[0], r[0] / max(span, 1), r[1], r[2], r[3], r[4],
                 ','.join(sorted(set(threads[sid]))), s.get('frame')))
        for fr in resolve_chain(dbg, s.get('chain', ''), keep):
            print('      ' + fr)
    print('\n== slow calls in the span, in clusters (ends within 3 ms), ordered by begin ==')
    slow.sort(key=lambda x: x['end'])
    clusters, cur = [], []
    for x in slow:
        if cur and (x['end'] - cur[-1]['end']).total_seconds() > 0.003:
            clusters.append(cur); cur = []
        cur.append(x)
    if cur:
        clusters.append(cur)
    for c in clusters:
        print('-- cluster ending %s, frame %d, %d calls' % (c[0]['end'].time(), c[0]['frame'], len(c)))
        for x in sorted(c, key=lambda x: x['begin']):
            site = x['site']
            name = ''
            if site is not None:
                fr = resolve_chain(dbg, sites.get(int(site), {}).get('chain', ''), 1)
                name = ' site s%s = %s' % (site, fr[0] if fr else '?')
            print('  begin %s  %-24s %7.1f ms  %-16s %s%s' % (x['begin'].time(), x['call'], x['ms'], x['thread'],
                                                             x['what'][:70], name))
        print('  in flight at the first end: %s' % c[0]['flight'][:300])


def selftest(build):
    exe = os.path.join(RUNS, build, 'victory.exe')
    dbg = Dbg(exe)
    for name in ('victory_gpu::drvmeter::install', 'victory_gpu::host::Host::shared_buffer'):
        s = Dbg._sym()
        if dbg.d.SymFromNameW(dbg.h, name, ctypes.byref(s)):
            off = s.Address - Dbg.BASE
            print('%s at +%#x (%d bytes); +%#x resolves to %s' % (name, off, s.Size, off + 9, dbg.frames(off + 9)))
        else:
            print('%s: not found (%d)' % (name, ctypes.GetLastError()))


if __name__ == '__main__':
    a = sys.argv[1:]
    if a and a[0] == 'selftest':
        selftest(a[1])
    elif a and a[0] == 'read':
        opt = dict(zip(a[2::2], a[3::2]))
        read(a[1], opt.get('--build', 'freeze-1'), float(opt.get('--skip', 0)), int(opt.get('--frames', 5)))
    else:
        print(__doc__)
