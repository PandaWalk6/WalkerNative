"""Phase-aware sampling for VICTORY_AB runs.

python abprof.py run <bench-dir> <phase-s> <out-prefix> [--sample-s S] [--max-phases N] [--skip-phases a,b,..]
    Waits for the bench's game.pid and its first frame-rate line with >= 3000 draws/frame, then, at every
    "A/B phase N ..." line (phase N ended, N+1 begins), waits 1 s and runs prof.py on the game for S seconds
    (default phase-s - 8: prof.py's 2 s pre-pass and module walks fit in the phase). Writes
    <out-prefix>.p<NN>.json per phase and <out-prefix>.phases.json (phase number, bits, start time, file).
    A phase line read more than 3 s late is skipped (the sample would straddle two phases).

python abprof.py merge <out-prefix> <bits> <out.json> [--phases a,b,..]
    Sums the phase samples of one side (bits) into one prof.py-shaped file for analyze.py: stacks added,
    each thread's CPU fractions weighted by the phases' walls.
"""
import sys, os, re, time, json, subprocess, ctypes, datetime, argparse

here = os.path.dirname(os.path.abspath(__file__))
PH = re.compile(r"^(\S+?)Z\s+\w+\s+\S+: A/B phase (\d+) bits (\d+) on \[(.*?)\]: (\d+) frames, mean ([\d.]+) ms.*?(\d+) draws a frame")
ANSI = re.compile(r"\[[0-9;]*m")
FPS = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame")
k = ctypes.WinDLL("kernel32")
k.OpenProcess.restype = ctypes.c_void_p


def alive(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return False
    code = ctypes.c_ulong()
    k.GetExitCodeProcess(ctypes.c_void_p(h), ctypes.byref(code)); k.CloseHandle(ctypes.c_void_p(h))
    return code.value == 259


def run(a):
    pidf, log = os.path.join(a.bench, "game.pid"), os.path.join(a.bench, "stderr.log")
    deadline = time.time() + 3 * 3600
    while not os.path.exists(pidf) and time.time() < deadline:
        time.sleep(3)
    time.sleep(1)
    pid = int(open(pidf).read().strip())
    print(f"game pid {pid}", flush=True)
    pos, buf, gameplay = 0, "", False
    sample_s = a.sample_s or max(4.0, a.phase_s - 8.0)
    skip = {int(x) for x in a.skip_phases.split(",") if x.strip()}
    meta, done = [], 0
    while alive(pid) and done < a.max_phases:
        if not os.path.exists(log):
            time.sleep(1); continue
        with open(log, "rb") as f:
            f.seek(pos); data = f.read(); pos += len(data)
        buf += ANSI.sub("", data.decode(errors="replace"))
        lines = buf.split("\n"); buf = lines.pop()
        for l in lines:
            if not gameplay:
                m = FPS.search(l)
                if m and int(m.group(3)) >= 3000:
                    gameplay = True
                    print(f"gameplay: {m.group(0)}", flush=True)
                continue
            m = PH.match(l)
            if not m:
                continue
            t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
            n, bits = int(m.group(2)), int(m.group(3))
            nxt = n + 1
            late = time.time() - t
            if late > 3.0:
                print(f"phase {nxt}: line read {late:.1f} s late, skipped", flush=True)
                continue
            if nxt in skip:
                print(f"phase {nxt}: skipped as asked", flush=True)
                continue
            time.sleep(1.0)
            out = f"{a.prefix}.p{nxt:02d}.json"
            began = time.time()
            rc = subprocess.call([sys.executable, os.path.join(here, "prof.py"), str(pid), str(sample_s), out, "--min-cpu", "0.03"],
                                 stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
            meta.append({"phase": nxt, "after_bits_of_ended": bits, "started": began, "file": out, "rc": rc, "took": time.time() - began})
            json.dump(meta, open(f"{a.prefix}.phases.json", "w"), indent=1)
            print(f"phase {nxt}: sampled {sample_s:.0f} s rc={rc} took {time.time() - began:.1f} s -> {out}", flush=True)
            done += 1
            # What arrived meanwhile is read again below; phase lines that are now late are skipped by the check.
            break
        time.sleep(0.5)
    print("done", flush=True)


def merge(a):
    meta = json.load(open(f"{a.prefix}.phases.json"))
    want = {int(x) for x in a.phases.split(",") if x.strip()} if a.phases else None
    # The bits of a phase: read from the log's phase line of that phase (ended later), via the bench's log if given.
    files = []
    for m in meta:
        if m["rc"] != 0 or not os.path.exists(m["file"]):
            continue
        if want is not None and m["phase"] not in want:
            continue
        files.append(m)
    out = None
    stacks = {}
    walls = 0.0
    th = {}
    for m in files:
        P = json.load(open(m["file"]))
        if m["phase"] % (1 << a.nswitch) != a.bits:
            continue
        if out is None:
            out = {k: P[k] for k in ("pid", "cycle_rate", "modules")}
            out["rounds"] = 0; out["suspended_s"] = 0.0
        out["rounds"] += P["rounds"]; out["suspended_s"] += P["suspended_s"]
        w = P["wall_s"]; walls += w
        for t, info in P["threads"].items():
            e = th.setdefault(t, {"name": info["name"], "kernel_s": 0.0, "user_s": 0.0, "cpu_s": 0.0, "cyc_s": 0.0, "samples": 0,
                                  "sampled": False, "focus": False, "wall": 0.0, "cyc_ok": True})
            e["kernel_s"] += info["kernel_s"]; e["user_s"] += info["user_s"]; e["cpu_s"] += info["cpu_frac"] * w
            if info.get("cycle_frac") is None:
                e["cyc_ok"] = False
            else:
                e["cyc_s"] += info["cycle_frac"] * w
            e["samples"] += info["samples"]; e["sampled"] |= info["sampled"]; e["focus"] |= info["focus"]; e["wall"] += w
        for t, fr, c in P["stacks"]:
            key = (t, tuple(fr))
            stacks[key] = stacks.get(key, 0) + c
    if out is None:
        sys.exit("nothing to merge")
    out["wall_s"] = walls
    out["time_end"] = time.time()
    # Threads seen in only some phases: their CPU over the whole merged wall (0 where absent).
    out["threads"] = {t: {"name": e["name"], "kernel_s": e["kernel_s"], "user_s": e["user_s"], "cpu_frac": e["cpu_s"] / walls,
                          "samples": e["samples"], "sampled": e["sampled"], "focus": e["focus"],
                          "cycle_frac": e["cyc_s"] / walls if e["cyc_ok"] else None} for t, e in th.items()}
    out["stacks"] = [[t, list(fr), c] for (t, fr), c in stacks.items()]
    out["phases"] = [m["phase"] for m in files if m["phase"] % (1 << a.nswitch) == a.bits]
    json.dump(out, open(a.out, "w"))
    print(f"merged {len(files)} phase files ({walls:.0f} s) -> {a.out}")


ap = argparse.ArgumentParser()
sub = ap.add_subparsers(dest="cmd", required=True)
r = sub.add_parser("run"); r.add_argument("bench"); r.add_argument("phase_s", type=float); r.add_argument("prefix")
r.add_argument("--sample-s", type=float, default=0); r.add_argument("--max-phases", type=int, default=1000)
r.add_argument("--skip-phases", default="")
g = sub.add_parser("merge"); g.add_argument("prefix"); g.add_argument("bits", type=int); g.add_argument("out")
g.add_argument("--phases", default=""); g.add_argument("--nswitch", type=int, default=1)
a = ap.parse_args()
if a.cmd == "run":
    run(a)
else:
    merge(a)
