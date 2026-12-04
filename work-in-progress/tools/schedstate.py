"""Scheduler-state census of the game's threads, from outside, without elevation (critical-thread investigation).

python schedstate.py run <bench-dir> <after-s> <seconds> <out-prefix> [--hz 1000]
    Waits for the bench's game.pid and a frame-rate line with >= 3000 draws, then <after-s>; then samples
    NtQuerySystemInformation(SystemProcessInformation) as fast as --hz allows for <seconds>. Each sample gives every
    thread's scheduler state (Running / Ready / Waiting + wait reason) and context-switch count. Writes
    <out-prefix>.npz: t (s, perf counter mapped to unix time), tids, names, states [samples x threads] as
    state*64+reason (uint16), sys_running (threads Running system-wide), our_running, other_top (pid running counts),
    plus per-thread cswitch/kernel/user/cycles at start and end, process page faults.
python schedstate.py report <out-prefix>.npz [--from unix --to unix]
    Per thread group: % Running, % Ready (by why it left the CPU), % Waiting by reason; context switches a second;
    when the submitting thread is Ready: how many threads run system-wide and whose.
"""
import sys, os, time, re, struct, ctypes, ctypes.wintypes as W, argparse, collections, json
import numpy as np

nt = ctypes.WinDLL("ntdll")
k = ctypes.WinDLL("kernel32", use_last_error=True)
k.OpenProcess.restype = ctypes.c_void_p
k.OpenThread.restype = ctypes.c_void_p
nt.NtQuerySystemInformation.argtypes = [ctypes.c_ulong, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
nt.NtQuerySystemInformation.restype = ctypes.c_long
k.QueryThreadCycleTime.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulonglong)]
kb = ctypes.WinDLL("kernelbase")
kb.GetThreadDescription.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
kb.GetThreadDescription.restype = ctypes.c_long

STATES = ["Init", "Ready", "Running", "Standby", "Term", "Wait", "Transition", "DeferredReady", "Gate", "SwapWait"]
REASONS = ("Executive FreePage PageIn PoolAlloc DelayExec Suspended UserRequest WrExecutive WrFreePage WrPageIn "
           "WrPoolAlloc WrDelayExec WrSuspended WrUserRequest WrEventPair WrQueue WrLpcReceive WrLpcReply "
           "WrVirtualMemory WrPageOut WrRendezvous WrKeyedEvent WrTerminated WrProcessInSwap WrCpuRateControl "
           "WrCalloutStack WrKernel WrResource WrPushLock WrMutex WrQuantumEnd WrDispatchInt WrPreempted "
           "WrYieldExecution WrFastMutex WrGuardedMutex WrRundown WrAlertByThreadId WrDeferredPreempt "
           "WrPhysicalFault WrIoRing WrMdlCache").split()
THR = np.dtype([("kt", "<i8"), ("ut", "<i8"), ("ct", "<i8"), ("wt", "<u4"), ("p0", "<u4"), ("start", "<u8"),
                ("pid", "<u8"), ("tid", "<u8"), ("prio", "<i4"), ("bprio", "<i4"), ("cs", "<u4"), ("state", "<u4"),
                ("reason", "<u4"), ("p1", "<u4")])
assert THR.itemsize == 0x50


class Snap:
    def __init__(self):
        self.size = 8 << 20
        self.buf = ctypes.create_string_buffer(self.size)

    def take(self):
        need = ctypes.c_ulong()
        while True:
            st = nt.NtQuerySystemInformation(5, self.buf, self.size, ctypes.byref(need))
            if st == 0:
                return memoryview(self.buf)[: need.value]
            if st & 0xFFFFFFFF == 0xC0000004:
                self.size = max(self.size * 2, need.value + (1 << 20))
                self.buf = ctypes.create_string_buffer(self.size)
                continue
            raise OSError(f"NtQuerySystemInformation {st & 0xFFFFFFFF:#x}")


def procs(mv):
    """Yields (pid, threads ndarray, pagefaults, name)."""
    b = mv
    off = 0
    while True:
        nxt, n = struct.unpack_from("<II", b, off)
        pid, = struct.unpack_from("<Q", b, off + 80)
        pf, = struct.unpack_from("<I", b, off + 128)
        th = np.frombuffer(b, dtype=THR, count=n, offset=off + 256) if n else np.zeros(0, THR)
        yield pid, th, pf
        if nxt == 0:
            break
        off += nxt


PPI = ctypes.create_string_buffer(48 * 64)


def cpu_idle():
    """Per logical processor idle time so far (100 ns units), from SystemProcessorPerformanceInformation."""
    need = ctypes.c_ulong()
    nt.NtQuerySystemInformation(8, PPI, len(PPI), ctypes.byref(need))
    n = need.value // 48
    return np.frombuffer(PPI.raw[: n * 48], dtype="<i8").reshape(n, 6)[:, 0].copy()


def thread_name(tid):
    h = k.OpenThread(0x0800, False, tid)  # THREAD_QUERY_LIMITED_INFORMATION
    if not h:
        return "", None
    p = ctypes.c_void_p()
    name = ""
    if kb.GetThreadDescription(ctypes.c_void_p(h), ctypes.byref(p)) >= 0 and p.value:
        name = ctypes.wstring_at(p.value)
        k.LocalFree(p)
    return name, h


def cycles(h):
    c = ctypes.c_ulonglong()
    if h and k.QueryThreadCycleTime(ctypes.c_void_p(h), ctypes.byref(c)):
        return c.value
    return 0


def alive(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return False
    code = ctypes.c_ulong()
    k.GetExitCodeProcess(ctypes.c_void_p(h), ctypes.byref(code)); k.CloseHandle(ctypes.c_void_p(h))
    return code.value == 259


def wait_gameplay(bench):
    pidf, log = os.path.join(bench, "game.pid"), os.path.join(bench, "stderr.log")
    rx = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame")
    while not os.path.exists(pidf):
        time.sleep(2)
    time.sleep(1)
    pid = int(open(pidf).read().strip())
    pos = 0
    while alive(pid):
        if os.path.exists(log):
            with open(log, "rb") as f:
                f.seek(pos); data = f.read(); pos += len(data)
            for l in data.decode(errors="replace").splitlines():
                m = rx.search(l)
                if m and int(m.group(3)) >= 3000:
                    print("gameplay:", m.group(0), flush=True)
                    return pid
        time.sleep(1)
    return None


def run(a):
    pid = wait_gameplay(a.bench) if not a.pid else a.pid
    if not pid:
        print("game gone"); return
    time.sleep(a.after)
    snap = Snap()
    names, handles = {}, {}
    tids_order = []

    def refresh(th):
        for tid in th["tid"].tolist():
            if tid not in names:
                n, h = thread_name(tid)
                names[tid], handles[tid] = n, h
                tids_order.append(tid)

    mv = snap.take()
    for p, th, pf in procs(mv):
        if p == pid:
            refresh(th); pf0 = pf; th0 = th.copy()
    cyc0 = {t: cycles(h) for t, h in handles.items()}
    t0w, t0 = time.time(), time.perf_counter()
    T, S, SR, OR, TOP, IDLE = [], [], [], [], [], []
    period = 1.0 / a.hz
    nxt = time.perf_counter()
    last_refresh = t0
    while time.perf_counter() - t0 < a.seconds:
        now = time.perf_counter()
        if now < nxt:
            continue
        nxt += period
        if nxt < now:
            nxt = now + period
        mv = snap.take()
        tt = time.perf_counter()
        sysrun = 0
        idle = 0
        top = []
        ours = None
        for p, th, pf in procs(mv):
            if len(th) == 0:
                continue
            r = int(np.count_nonzero(th["state"] == 2))
            if p == 0:
                idle = r
                continue
            sysrun += r
            if p == pid:
                ours = th
            elif r and p != 0:
                top.append((p, r))
        if ours is None:
            break
        if tt - last_refresh > 2.0:
            refresh(ours); last_refresh = tt
        idx = {t: i for i, t in enumerate(tids_order)}
        row = np.full(len(tids_order) + 64, 65535, np.uint16)
        code = (ours["state"].astype(np.uint16) * 64 + np.minimum(ours["reason"], 63).astype(np.uint16))
        for t, c in zip(ours["tid"].tolist(), code.tolist()):
            i = idx.get(t)
            if i is not None:
                row[i] = c
        T.append(t0w + (tt - t0)); S.append(row); SR.append(sysrun); IDLE.append(cpu_idle().sum())
        OR.append(int(np.count_nonzero(ours["state"] == 2)))
        TOP.append(top[:12])
    mv = snap.take()
    for p, th, pf in procs(mv):
        if p == pid:
            th1 = th.copy(); pf1 = pf
    cyc1 = {t: cycles(h) for t, h in handles.items()}
    width = len(tids_order)
    M = np.full((len(S), width), 65535, np.uint16)
    for i, r in enumerate(S):
        M[i, :min(width, len(r))] = r[:width]
    per = {}
    d0 = {int(r["tid"]): r for r in th0}
    for r in th1:
        t = int(r["tid"])
        if t in d0:
            per[t] = dict(cs=int(r["cs"]) - int(d0[t]["cs"]), kt=(int(r["kt"]) - int(d0[t]["kt"])) / 1e4,
                          ut=(int(r["ut"]) - int(d0[t]["ut"])) / 1e4, cyc=cyc1.get(t, 0) - cyc0.get(t, 0),
                          prio=int(r["prio"]), bprio=int(r["bprio"]))
    toppid = collections.Counter()
    for top in TOP:
        for p, r in top:
            toppid[p] += r
    np.savez_compressed(a.out + ".npz", t=np.array(T), states=M, tids=np.array(tids_order, np.int64),
                        names=np.array([names[t] for t in tids_order]), sys_running=np.array(SR, np.int16), idle_cpus=np.array(IDLE, np.int64),
                        our_running=np.array(OR, np.int16),
                        meta=json.dumps(dict(pid=pid, wall=time.time() - t0w, per={str(k_): v for k_, v in per.items()},
                                             pf=pf1 - pf0, toppid=toppid.most_common(15))))
    print(f"{len(S)} samples in {time.time() - t0w:.1f} s -> {a.out}.npz", flush=True)


def group(name):
    for g in ("victory-submit", "victory-list", "victory-wide", "victory-relay", "victory-land", "victory-heap-sync",
              "victory-under", "victory-records", "victory-aside", "victory-views"):
        if name.startswith(g):
            return g
    return "victory-other" if name.startswith("victory") else ("title:" + name if name else "title(unnamed)")


def report(a):
    z = np.load(a.npz, allow_pickle=False)
    t, M, tids, names = z["t"], z["states"], z["tids"], z["names"]
    meta = json.loads(str(z["meta"]))
    sel = np.ones(len(t), bool)
    if a.frm:
        sel &= t >= a.frm
    if a.to:
        sel &= t <= a.to
    M = M[sel]; t = t[sel]; SR = z["sys_running"][sel]
    n = len(t)
    dur = t[-1] - t[0] if n > 1 else 1
    print(f"{n} samples over {dur:.1f} s ({n / dur:.0f} Hz); process page faults {meta['pf'] / meta['wall']:.0f}/s")
    groups = collections.defaultdict(list)
    for i, nm in enumerate(names):
        col = M[:, i]
        if np.all(col == 65535):
            continue
        groups[group(str(nm))].append(i)
    per = meta["per"]
    rows = []
    for g, cols in groups.items():
        C = M[:, cols].ravel()
        C = C[C != 65535]
        if len(C) == 0:
            continue
        st, rs = C // 64, C % 64
        tot = len(C) / len(cols)
        run = np.count_nonzero(st == 2) / len(C)
        rdy = np.count_nonzero((st == 1) | (st == 3) | (st == 7)) / len(C)
        wt = np.count_nonzero(st == 5) / len(C)
        cs = sum(per.get(str(int(tids[c])), {}).get("cs", 0) for c in cols) / meta["wall"]
        cyc = sum(per.get(str(int(tids[c])), {}).get("cyc", 0) for c in cols) / meta["wall"] / 3.4e9
        rows.append((g, len(cols), run * len(cols), rdy * len(cols), wt * len(cols), cs, cyc, st, rs, cols))
    rows.sort(key=lambda r: -(r[2] + r[3]))
    print(f"{'group':28} {'thr':>3} {'running':>8} {'ready':>7} {'waiting':>8} {'cswitch/s':>9}  (threads' worth)")
    for g, nc, run, rdy, wt, cs, cyc, st, rs, cols in rows[:40]:
        print(f"{g[:28]:28} {nc:3d} {run:8.2f} {rdy:7.2f} {wt:8.2f} {cs:9.0f}")
    print()
    for g, nc, run, rdy, wt, cs, cyc, st, rs, cols in rows[:14]:
        tot = len(st)
        why_r = collections.Counter(REASONS[r] if r < len(REASONS) else str(r) for s, r in zip(st, rs) if s in (1, 3, 7))
        why_w = collections.Counter(REASONS[r] if r < len(REASONS) else str(r) for s, r in zip(st, rs) if s == 5)
        f = lambda c: ", ".join(f"{k_} {100 * v / tot:.1f}%" for k_, v in c.most_common(6))
        print(f"{g}: ready by last reason: {f(why_r)}")
        print(f"{' ' * len(g)}  waiting by reason: {f(why_w)}")
        prio = sorted({(per.get(str(int(tids[c])), {}).get('prio'), per.get(str(int(tids[c])), {}).get('bprio')) for c in cols} - {(None, None)})
        print(f"{' ' * len(g)}  priorities (dyn, base): {prio[:6]}")
    # When the submitting thread is ready: who runs?
    sub = [i for i, nm in enumerate(names) if str(nm) == "victory-submit"]
    if sub:
        s = M[:, sub[0]] // 64
        ready = (s == 1) | (s == 3) | (s == 7)
        print(f"\nvictory-submit: running {np.mean(s == 2) * 100:.1f}%, ready {np.mean(ready) * 100:.1f}%, waiting {np.mean(s == 5) * 100:.1f}%")
        if ready.any():
            print(f"  while it is ready: threads running system-wide mean {SR[ready].mean():.1f} (overall {SR.mean():.1f}); "
                  f"16 or more running in {np.mean(SR[ready] >= 16) * 100:.0f}% of those samples")
            ours_run = collections.Counter()
            for i in np.nonzero(ready)[0]:
                for c in np.nonzero(M[i] // 64 == 2)[0]:
                    ours_run[group(str(names[c]))] += 1
            print("  ours running meanwhile (threads, mean):", ", ".join(f"{g} {v / ready.sum():.2f}" for g, v in ours_run.most_common(10)))
    if "idle_cpus" in z.files and z["idle_cpus"].dtype == np.int64:
        ID = z["idle_cpus"][sel].astype(float)
        if len(ID) > 2:
            busy = 16 - (ID[-1] - ID[0]) / 1e7 / (t[-1] - t[0])
            print(f"logical processors busy (all processes, from idle time): {busy:.2f} of 16 over the window")
    hist = np.bincount(np.minimum(SR, 24), minlength=25)
    print("threads running system-wide, % of samples:", " ".join(f"{i}:{100 * h / n:.0f}" for i, h in enumerate(hist) if h))
    print("other processes running (pid, thread-samples):", meta["toppid"][:8])


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    sp = ap.add_subparsers(dest="cmd")
    r = sp.add_parser("run"); r.add_argument("bench"); r.add_argument("after", type=float); r.add_argument("seconds", type=float)
    r.add_argument("out"); r.add_argument("--hz", type=float, default=1000); r.add_argument("--pid", type=int, default=0)
    q = sp.add_parser("report"); q.add_argument("npz"); q.add_argument("--frm", type=float, default=0); q.add_argument("--to", type=float, default=0)
    a = ap.parse_args()
    run(a) if a.cmd == "run" else report(a)
