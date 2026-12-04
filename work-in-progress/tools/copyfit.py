"""python copyfit.py <bench-dir> [<bench-dir> ...] [--from-s S] [--min-draws 3000] [--csv out.csv]

Copy-cost meters of a bench log, per 5-s meter window (2026-11-29, copy-cost anatomy):
- the frame line (1 s): ms/frame, "preparing", "copies X ms Y MB", draws;
- `copies per frame` (copystat, 5 s): title copies/MB, refresh steps/MB, moves ms (all threads), watches/ms, checked/unchanged MB;
- `preparing per frame, the submitting thread` (host split): refreshes ms in N flushes of R refreshes, K known clean, wide;
  copies and fills ms; card copies ms; asking ms;
- `flushes per frame` (copystep FlushSplit): parts in ms;
- `refresh walks per frame` (copy_stale): walks, pages walked, pages taken;
- `refresh time split` (VICTORY_REFRESH_SPLIT=1): asks/walks/takes, reads of title memory (count, ms, MB), kernel/guards/notes;
- `wide refreshes per frame`: submitting thread's wait vs workers' sum.
Each 5-s window gets the mean of the 1-s frame lines inside it. Then least-squares fits of the frame line's "copies ms"
against counts and bytes (and per-kind fits), printed with their residual.
"""
import re, sys, os, datetime, argparse, collections
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("benches", nargs="+")
ap.add_argument("--from-s", type=float, default=0.0, help="seconds after the first >=min-draws frame line")
ap.add_argument("--to-s", type=float, default=1e9)
ap.add_argument("--min-draws", type=float, default=3000)
ap.add_argument("--no-fits", action="store_true")
ap.add_argument("--csv")
ap.add_argument("--phases", action="store_true", help="also tag windows by VICTORY_AB phase bits")
args = ap.parse_args()

ANSI = re.compile(r"\x1b\[[0-9;]*m")
TS = re.compile(r"^(\S+?)Z\s+\w+\s+(\S+): (.*)$")
NUM = r"(-?\d+(?:\.\d+)?)"
PAT = {
    "frame": re.compile(rf"{NUM} fps, {NUM} ms/frame \({NUM} preparing: copies {NUM} ms {NUM} MB, textures {NUM} ms {NUM} MB; {NUM} on the GPU; {NUM} copying back {NUM} MB\), {NUM} draws/frame"),
    "copies": re.compile(rf"copies per frame: {NUM} submissions; {NUM} title copies {NUM} MB; {NUM} refreshes {NUM} MB, {NUM} skipped {NUM} MB; {NUM} runs {NUM} ms; {NUM} queries {NUM} ms, moves {NUM} ms, {NUM} MB unmapped; {NUM} page faults; {NUM} watches {NUM} ms, {NUM} MB checked, {NUM} MB unchanged; {NUM} fallbacks; {NUM} guard faults; textures {NUM} MB watched and changed, {NUM} MB hashed, {NUM} MB of them changed"),
    "prep": re.compile(rf"preparing per frame, the submitting thread: {NUM} ms asking the write watch \({NUM} of them finding what to ask\), {NUM} putting the title's bytes under flights' writes, {NUM} in the lists' steps \(refreshes {NUM} in {NUM} flushes of {NUM}, {NUM} of them known to copy nothing, {NUM} on several threads, {NUM} one at a time in {NUM} before shader writes; copies and fills {NUM}, the refreshes before copies among them\), {NUM} snapshots, {NUM} for copies in the card's memory, {NUM} sending the lists.*?ahead of these {NUM} waiting for the submission lock, {NUM} planning steps done on the card, {NUM} waiting for flights, {NUM} the heaps' records and what is swept; at the end {NUM} waiting for the heaps' records"),
    "flush": re.compile(rf"flushes per frame \(submitting thread\): {NUM} flushes of {NUM} refreshes, {NUM} left after the known-clean look, {NUM} went to the workers; ms: refresh-once notes {NUM}, final chunks {NUM}, known clean \(few\) {NUM}, ask ahead {NUM}, on the workers {NUM}, one by one here {NUM}, asking's end {NUM}"),
    "walks": re.compile(rf"refresh walks per frame \(copy_stale\): {NUM} walks over {NUM} pages \({NUM} journal entries visited\), {NUM} pages taken"),
    "split": re.compile(rf"refresh time split per frame .*?stale path {NUM} in {NUM} ms \(its takes {NUM} in {NUM} ms, {NUM} MB\); today's path: asks {NUM} in {NUM} ms, walks {NUM} in {NUM} ms \(their takes {NUM} in {NUM} ms, {NUM} MB\); texture refreshes in front {NUM} in {NUM} ms; all reads of title memory \(guarded copy\) {NUM} in {NUM} ms \({NUM} MB\); asks inside: kernel {NUM} in {NUM} ms over {NUM} pages, guards {NUM} in {NUM} ms finding {NUM} blocks written, notes {NUM} in {NUM} ms of {NUM} pages"),
    "wide": re.compile(rf"wide refreshes per frame: {NUM} flushes, the submitting thread waited {NUM} ms for workers that ran {NUM} ms in all"),
    "phase": re.compile(rf"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: {NUM} frames, mean {NUM} ms, median {NUM}, p90 {NUM}, {NUM} draws a frame"),
}
NAMES = {
    "frame": "fps ms prep copy_ms copy_mb tex_ms tex_mb gpu back_ms back_mb draws",
    "copies": "subs tcopies tcopy_mb rsteps rstep_mb skipped skipped_mb runs run_ms queries query_ms moves_ms unmapped faults watches watch_ms checked_mb unchanged_mb fallbacks guard_faults tex_watched tex_hashed tex_changed",
    "prep": "ask_ms find_ms under_ms steps_ms refresh_ms flushes refreshes known_clean wide_refreshes one_ms one_n fills_ms snap_ms card_ms send_ms lock_ms plan_ms flights_ms records_ms end_records_ms",
    "flush": "fl_flushes fl_refreshes fl_left fl_wide fl_once fl_chunks fl_clean fl_ask fl_workers fl_here fl_end",
    "walks": "walks pages_walked journal_entries pages_taken",
    "split": "st_n st_ms st_take_n st_take_ms st_mb ask_n ask_ms2 walk_n walk_ms take_n take_ms take_mb texf_n texf_ms read_n read_ms read_mb kern_n kern_ms kern_pages guard_n guard_ms guard_blocks note_n note_ms note_pages",
    "wide": "wide_flushes wide_wait_ms wide_sum_ms",
}

rows = []
for bench in args.benches:
    path = os.path.join(bench, "stderr.log")
    frames = []   # (t, dict)
    meters = collections.defaultdict(list)  # kind -> [(t, dict)]
    phases = []
    for l in open(path, encoding="utf-8", errors="replace"):
        l = ANSI.sub("", l)
        m = TS.match(l)
        if not m:
            continue
        t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
        text = m.group(3)
        for kind, rx in PAT.items():
            mm = rx.search(text)
            if not mm:
                continue
            if kind == "phase":
                phases.append((t, int(mm.group(2)), mm.group(3)))
                break
            vals = dict(zip(NAMES[kind].split(), (float(x) for x in mm.groups())))
            if kind == "frame":
                frames.append((t, vals))
            else:
                meters[kind].append((t, vals))
            break
    if not frames:
        print(f"{bench}: no frame lines"); continue
    t_play = next((t for t, v in frames if v["draws"] >= args.min_draws), None)
    if t_play is None:
        print(f"{bench}: no gameplay"); continue
    # windows = the `copies per frame` lines (5 s apart): each pairs with the other 5-s lines nearest in time
    cl = [(t, v) for t, v in meters["copies"] if t_play + args.from_s <= t <= t_play + args.to_s]
    prev = None
    for t, v in cl:
        if prev is None:
            prev = t; continue
        row = {"bench": os.path.basename(bench.rstrip("/\\")), "t": t - t_play}
        row.update(v)
        inside = [fv for ft, fv in frames if prev < ft <= t]
        if not inside:
            prev = t; continue
        # frame line: harmonic mean of ms (= frames-weighted), plain means of the rest
        n = len(inside)
        row["frame_ms"] = 1000 * n / sum(f["fps"] for f in inside)
        for k in ("prep", "copy_ms", "copy_mb", "tex_ms", "tex_mb", "back_ms", "draws"):
            row[k] = sum(f[k] for f in inside) / n
        for kind in ("prep", "flush", "walks", "split", "wide"):
            near = [(abs(mt - t), mv) for mt, mv in meters[kind] if abs(mt - t) < 3.0]
            if near:
                row.update(min(near, key=lambda x: x[0])[1])
        if args.phases and phases:
            ph = [p_ for p_ in phases if p_[0] > t]
            row["bits"] = ph[0][1] if ph else -1
        prev = t
        if row["draws"] >= args.min_draws:
            rows.append(row)
print(f"{len(rows)} windows of 5 s (draws >= {args.min_draws:.0f})")
if not rows:
    sys.exit()
keys = sorted(set().union(*rows), key=lambda k: (k not in ("bench", "t"), k))
def col(k):
    return np.array([r.get(k, np.nan) for r in rows], dtype=float)
show = ["frame_ms", "draws", "prep", "copy_ms", "copy_mb", "tcopies", "tcopy_mb", "rsteps", "refreshes", "known_clean", "fl_left",
        "refresh_ms", "fills_ms", "card_ms", "ask_ms", "walks", "pages_walked", "pages_taken", "take_ms", "take_mb", "read_n", "read_ms", "read_mb",
        "ask_n", "ask_ms2", "guard_n", "guard_ms", "kern_n", "kern_ms", "note_ms", "moves_ms", "watches", "watch_ms", "checked_mb", "unchanged_mb",
        "fl_clean", "fl_ask", "fl_workers", "fl_here", "fl_end", "fl_once", "wide_wait_ms", "wide_sum_ms", "guard_faults"]
print("means over windows:")
for k in show:
    c = col(k)
    if np.all(np.isnan(c)):
        continue
    print(f"  {k:14s} mean {np.nanmean(c):10.2f}  sd {np.nanstd(c):9.2f}  min {np.nanmin(c):10.2f}  max {np.nanmax(c):10.2f}")
if args.csv:
    with open(args.csv, "w") as f:
        f.write(",".join(keys) + "\n")
        for r in rows:
            f.write(",".join(str(r.get(k, "")) for k in keys) + "\n")


def fit(y, xs, label):
    Y = col(y)
    X = [np.ones(len(rows))] + [col(x) for x in xs]
    X = np.vstack(X).T
    ok = ~np.isnan(Y) & ~np.any(np.isnan(X), axis=1)
    if ok.sum() < len(xs) + 3:
        print(f"  {label}: too few windows ({ok.sum()})"); return
    c, *_ = np.linalg.lstsq(X[ok], Y[ok], rcond=None)
    res = Y[ok] - X[ok] @ c
    r2 = 1 - np.var(res) / np.var(Y[ok]) if np.var(Y[ok]) > 0 else float("nan")
    terms = " ".join(f"{c[i + 1]:+.4g}*{x}" for i, x in enumerate(xs))
    print(f"  {label}: {y} = {c[0]:.3f} {terms}   sd {np.std(res):.2f}  R2 {r2:.2f}  n {ok.sum()}")


if args.no_fits:
    sys.exit()
print("fits (each window one point):")
fit("copy_ms", ["copy_mb"], "copies vs MB")
fit("copy_ms", ["refreshes"], "copies vs refreshes (flushed)")
fit("copy_ms", ["fl_left", "copy_mb"], "copies vs refreshes left after clean look + MB")
fit("copy_ms", ["refreshes", "tcopies", "copy_mb"], "copies vs refreshes + title copies + MB")
fit("copy_ms", ["walks", "pages_walked", "take_mb", "tcopies"], "copies vs walks + pages walked + MB taken + title copies")
fit("take_ms", ["take_n", "take_mb"], "takes (all threads) vs takes + MB")
fit("read_ms", ["read_n", "read_mb"], "reads of title memory (all threads) vs reads + MB")
fit("ask_ms2", ["ask_n", "guard_n"], "asks (all threads) vs asks + guard askings")
fit("walk_ms", ["walk_n", "pages_walked", "take_mb"], "walks vs walks + pages walked + MB taken")
fit("frame_ms", ["copy_ms", "draws"], "frame vs copies + draws")
