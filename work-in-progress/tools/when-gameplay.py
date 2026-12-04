"""python when-gameplay.py <bench-dir> <after-s> <seconds> <out.json> [prof.py options...]
Waits for the bench's game.pid and for a frame-rate line with >= 3000 draws/frame in its stderr.log,
then <after-s> more seconds, then runs prof.py on the game for <seconds>. Gives up if the game exits."""
import sys, os, time, re, subprocess, ctypes

bench, after, secs, out = sys.argv[1], float(sys.argv[2]), sys.argv[3], sys.argv[4]
extra = sys.argv[5:]
pidf, log = os.path.join(bench, "game.pid"), os.path.join(bench, "stderr.log")
rx = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame")
k = ctypes.WinDLL("kernel32")
k.OpenProcess.restype = ctypes.c_void_p


def alive(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return False
    code = ctypes.c_ulong()
    k.GetExitCodeProcess(ctypes.c_void_p(h), ctypes.byref(code)); k.CloseHandle(ctypes.c_void_p(h))
    return code.value == 259


deadline = time.time() + 3600
while not os.path.exists(pidf) and time.time() < deadline:
    time.sleep(2)
time.sleep(1)
pid = int(open(pidf).read().strip())
print(f"game pid {pid}", flush=True)
pos = 0
while alive(pid):
    if os.path.exists(log):
        with open(log, "rb") as f:
            f.seek(pos); data = f.read(); pos += len(data)
        hit = [m for m in rx.finditer(data.decode(errors="replace")) if int(m.group(3)) >= 3000]
        if hit:
            print(f"gameplay: {hit[-1].group(0)}", flush=True)
            break
    time.sleep(2)
else:
    sys.exit("the game exited before gameplay")
time.sleep(after)
if not alive(pid):
    sys.exit("the game exited")
here = os.path.dirname(os.path.abspath(__file__))
tool = os.environ.get("WHEN_TOOL", "prof.py")  # sibling-ab.py takes <pid> <phase-s> <phases> <log>: pass secs=phase-s, out=log, extra=[phases]
if tool == "sibling-ab.py":
    sys.exit(subprocess.call([sys.executable, os.path.join(here, tool), str(pid), secs, extra[0], out]))
sys.exit(subprocess.call([sys.executable, os.path.join(here, tool), str(pid), secs, out] + extra))
