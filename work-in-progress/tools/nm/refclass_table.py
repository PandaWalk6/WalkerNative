"""refclass_table.py (engineer NM1): the VICTORY_REFCLASS=1 five-second lines of a run as one table per stage: per class
of title memory, MEANS over the scored windows (means add up; medians do not): parts, parts that took nothing,
thread-ms (all threads / the submitting thread's own), MiB asked (looked at), MiB taken (copied), told MiB read /
changed, clean looks and their ms; and the card stage's sends by class. Reads only.

    python refclass_table.py <label> [--arm on|off --switch NAME]
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import medline as ml  # noqa: E402

FIELDS = re.compile(
    r"\[(?P<cls>[^\]]+)\] parts (?P<parts>[\d.]+) \(took nothing (?P<zero>[\d.]+)\), (?P<ms>[\d.]+) thread-ms \((?P<sub>[\d.]+) on the submitting thread\), "
    r"asked (?P<asked>[\d.]+) MiB, taken (?P<taken>[\d.]+) MiB \(into copies in the card's memory (?P<carded>[\d.]+)\), told read (?P<tread>[\d.]+) MiB changed (?P<tchg>[\d.]+), "
    r"whole (?P<whole>[\d.]+) MiB, clean looks (?P<clean>[\d.]+) in (?P<cleanms>[\d.]+) ms, sampled same (?P<same>[\d.]+ %|-)")
SENDS = re.compile(r"\[(?P<cls>[^\]]+)\] copies (?P<copies>[\d.]+), runs (?P<runs>[\d.]+) \((?P<mib>[\d.]+) MiB\), word pairs (?P<pairs>[\d.]+) \((?P<pmib>[\d.]+) MiB\)")
CARD = re.compile(r"what changed ([\d.]+) ms, taken ([\d.]+), recorded ([\d.]+), compare ([\d.]+), the rest of the stage ([\d.]+)")
STAGES = ["in front of the steps", "between the steps", "the last refreshes", "elsewhere"]
COLS = ["parts", "zero", "ms", "sub", "asked", "taken", "carded", "tread", "tchg", "clean", "cleanms"]


def main():
    a = sys.argv[1:]
    label = a[0]
    arm = a[a.index('--arm') + 1] if '--arm' in a else None
    switch = a[a.index('--switch') + 1] if '--switch' in a else None
    with open(os.path.join(ml.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
        lines = fh.readlines()
    t0 = ml.scored_start(label, lines)
    ph = ml.phases(lines, switch) if arm else []

    def keep(l):
        t = ml.stamp(l)
        if t is None or t < t0:
            return False
        if arm:
            inside = [on for (b, e, on) in ph if b + 2 <= t <= e]
            return bool(inside) and inside[0] == (arm == 'on')
        return True

    for stage in STAGES:
        key = f"refresh classes (VICTORY_REFCLASS=1), {stage}, per frame"
        rows = [l for l in lines if key in l and keep(l)]
        if not rows:
            continue
        sums, n = {}, len(rows)
        for l in rows:
            for m in FIELDS.finditer(l):
                c = m.group('cls')
                s = sums.setdefault(c, [0.0] * len(COLS))
                for i, f in enumerate(COLS):
                    s[i] += float(m.group(f))
        print(f"== {stage} ({n} windows; means a frame)")
        print(f"{'class':38}{'parts':>8}{'nothing':>8}{'thr-ms':>8}{'sub-ms':>8}{'askedMiB':>10}{'takenMiB':>9}{'carded':>8}{'toldRd':>8}{'toldChg':>8}{'clean':>7}{'clean-ms':>9}")
        tot = [0.0] * len(COLS)
        for c, s in sorted(sums.items(), key=lambda kv: -kv[1][2]):
            v = [x / n for x in s]
            tot = [t + x for t, x in zip(tot, v)]
            print(f"{c[:37]:38}{v[0]:8.0f}{v[1]:8.0f}{v[2]:8.2f}{v[3]:8.2f}{v[4]:10.1f}{v[5]:9.2f}{v[6]:8.2f}{v[7]:8.2f}{v[8]:8.2f}{v[9]:7.0f}{v[10]:9.2f}")
        print(f"{'ALL':38}{tot[0]:8.0f}{tot[1]:8.0f}{tot[2]:8.2f}{tot[3]:8.2f}{tot[4]:10.1f}{tot[5]:9.2f}{tot[6]:8.2f}{tot[7]:8.2f}{tot[8]:8.2f}{tot[9]:7.0f}{tot[10]:9.2f}")
    key = "refresh classes (VICTORY_REFCLASS=1), copies in the card's memory, per frame"
    rows = [l for l in lines if key in l and keep(l)]
    if rows:
        n = len(rows)
        card = [0.0] * 5
        sends = {}
        for l in rows:
            m = CARD.search(l)
            if m:
                card = [c + float(x) for c, x in zip(card, m.groups())]
            for m in SENDS.finditer(l):
                s = sends.setdefault(m.group('cls'), [0.0] * 5)
                for i, f in enumerate(['copies', 'runs', 'mib', 'pairs', 'pmib']):
                    s[i] += float(m.group(f))
        card = [c / n for c in card]
        print(f"== copies in the card's memory ({n} windows; means a frame): what changed {card[0]:.2f} ms, taken {card[1]:.2f}, recorded {card[2]:.2f}, compare {card[3]:.2f}, the rest {card[4]:.2f}")
        print(f"{'class':38}{'copies':>8}{'runs':>8}{'MiB':>8}{'pairs':>8}{'pairMiB':>9}")
        for c, s in sorted(sends.items(), key=lambda kv: -kv[1][2]):
            v = [x / n for x in s]
            print(f"{c[:37]:38}{v[0]:8.1f}{v[1]:8.0f}{v[2]:8.2f}{v[3]:8.0f}{v[4]:9.3f}")


if __name__ == '__main__':
    main()
