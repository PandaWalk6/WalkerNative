"""python copyredund.py <bench-dir> [--from-s 20] : redundancy meters of a bench log averaged over gameplay (2026-11-29).

Reads (each a 5-s or 1-s line, averaged over lines whose time is --from-s after the first >= 3000-draw frame line):
- VICTORY_REFRESH_PAGES=verify: copies, ranges, hull MB, union MB asked, MB the union took, MB the hull took after it;
- VICTORY_SEND_CHANGED: MB of taken pages compared, MB of pages that held the same, MB to go up, runs;
- clean looks (VICTORY_CLEAN_STAMP): looked, ms, found clean, stamped, answered by the stamp;
- refresh account totals (VICTORY_REFRESH_ACCOUNT=1): copies refreshed, ms, MB taken;
- copies per frame: refresh steps, checked/unchanged MB; frame line copies ms/MB and draws.
"""
import re, sys, os, datetime, argparse, statistics as st

ap = argparse.ArgumentParser(); ap.add_argument("bench"); ap.add_argument("--from-s", type=float, default=20)
args = ap.parse_args()
ANSI = re.compile(r"\x1b\[[0-9;]*m"); TS = re.compile(r"^(\S+?)Z\s+\w+\s+(\S+): (.*)$")
N = r"(-?\d+(?:\.\d+)?)"
P = {
    "pages": (re.compile(rf"refreshes by the steps' ranges \(VICTORY_REFRESH_PAGES=verify\) per frame: {N} copies in {N} ranges; asked: hull {N} MB, union {N} MB; taken by the union {N} MB; the hull took after it {N} MB"),
              "copies ranges hull_MB union_MB union_taken_MB hull_extra_MB"),
    "send": (re.compile(rf"pages taken for the card: {N} MB compared, {N} MB of them as they were, {N} MB to go up in {N} runs"), "compared_MB same_pages_MB up_MB runs"),
    "clean": (re.compile(rf"clean looks \(VICTORY_CLEAN_STAMP=\w+\): answered by the stamp {N}, looked {N} in {N} ms \({N} us each, {N} found clean\), of them stamped {N}; MUST BE 0 since the start: stamped clean but the look found otherwise {N}"),
              "answered looked look_ms us_each found_clean stamped stamp_wrong"),
    "account": (re.compile(rf"refresh account \(VICTORY_REFRESH_ACCOUNT=1\) per frame: {N} copies refreshed, {N} ms, {N} MB taken"), "copies_5s ms taken_MB"),
    "copies": (re.compile(rf"copies per frame: {N} submissions; {N} title copies {N} MB; {N} refreshes {N} MB, .*? {N} watches {N} ms, {N} MB checked, {N} MB unchanged"),
               "subs tcopies tcopy_MB rsteps rstep_MB watches watch_ms checked_MB unchanged_MB"),
    "frame": (re.compile(rf"{N} fps, {N} ms/frame \({N} preparing: copies {N} ms {N} MB.*?\), {N} draws/frame"), "fps ms prep copy_ms copy_MB draws"),
    "prep": (re.compile(rf"refreshes {N} in {N} flushes of {N}, {N} of them known to copy nothing"), "refresh_ms flushes refreshes known_clean"),
    "walks": (re.compile(rf"refresh walks per frame \(copy_stale\): {N} walks over {N} pages \({N} journal entries visited\), {N} pages taken"), "walks pages_walked entries pages_taken"),
}
vals = {k: [] for k in P}
t_play = None
for l in open(os.path.join(args.bench, "stderr.log"), encoding="utf-8", errors="replace"):
    l = ANSI.sub("", l); m = TS.match(l)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
    text = m.group(3)
    if t_play is None:
        f = P["frame"][0].search(text)
        if f and float(f.group(6)) >= 3000:
            t_play = t
        continue
    if t < t_play + args.from_s:
        continue
    for k, (rx, names) in P.items():
        mm = rx.search(text)
        if mm:
            vals[k].append(dict(zip(names.split(), (float(x) for x in mm.groups()))))
            break
for k, rows in vals.items():
    if not rows:
        print(f"{k}: none"); continue
    keys = rows[0].keys()
    print(f"{k} ({len(rows)} lines): " + ", ".join(f"{x} {st.mean(r[x] for r in rows):.2f}" for x in keys))
