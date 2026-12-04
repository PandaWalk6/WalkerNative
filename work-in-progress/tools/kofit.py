"""python kofit.py <label> [<label> ...]  : knockout ceilings from the A/B phase lines of round-28K runs.

Each run: VICTORY_AB=<s>,<KO_A>,<KO_B>.. with VICTORY_AB_ORDER=single (phase 2i+1 has one switch on, even phases none).
Per switch: (a) paired: each on-phase median minus the mean of its neighbouring off-phases (n, mean, sd, se);
(b) regression over all good phases: median ~ 1 + ktitle_draws(off phases' scene) + switches + phase index.
Phases kept: >= 100 frames, median < 150 ms, title draws >= 3000 (scene draws, dropped ones included).
Also the phase meters (present wait, submit ms, translating thread-ms) on vs off.
"""
import re, sys
import numpy as np

THREADS = 4  # VICTORY_THIN_THREADS of the runs (base)

RX = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws a frame;'
                r' knock: title draws (\d+) \(dropped (\d+)\), present wait ([\d.]+) ms, submit ([\d.]+) ms in ([\d.]+) submissions, translating ([\d.]+) thread-ms')


def phases(label):
    out = []
    for line in open(f'E:/crash/victory-scarlett-5080-runs/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        m = RX.search(line)
        if not m:
            continue
        g = m.groups()
        out.append(dict(n=int(g[0]), bits=int(g[1]), on=g[2].split(), frames=int(g[3]), mean=float(g[4]), median=float(g[5]),
                        p90=float(g[6]), draws=int(g[7]), title=int(g[8]), dropped=int(g[9]), wait=float(g[10]), submit=float(g[11]),
                        subs=float(g[12]), thin=float(g[13])))
    return out


def main(labels):
    for label in labels:
        P = phases(label)
        good = [p for p in P if p['frames'] >= 100 and p['median'] < 150 and p['title'] >= 3000]
        names = sorted({s for p in good for s in p['on']})
        print(f'== {label}: {len(P)} phases, {len(good)} good; switches {names}')
        off = [p for p in good if not p['on']]
        if not off:
            continue
        print(f'   off: n {len(off)}, median {np.median([p["median"] for p in off]):.1f} ms (sd {np.std([p["median"] for p in off]):.2f}),'
              f' title draws {np.median([p["title"] for p in off]):.0f}, present wait {np.mean([p["wait"] for p in off]):.1f},'
              f' submit {np.mean([p["submit"] for p in off]):.1f} ms in {np.mean([p["subs"] for p in off]):.1f}, translating {np.mean([p["thin"] for p in off]):.0f}')
        byn = {p['n']: p for p in good}
        # Regression: draws regressor = title draws (scene); for draw-dropping switches the scene's draws are the title's.
        X, y = [], []
        for i, p in enumerate(good):
            X.append([1, p['title'] / 1000, p['n'] / 100] + [1.0 if s in p['on'] else 0.0 for s in names])
            y.append(p['median'])
        X, y = np.array(X), np.array(y)
        c, *_ = np.linalg.lstsq(X, y, rcond=None)
        r = y - X @ c
        dof = max(1, len(y) - X.shape[1])
        s2 = (r @ r) / dof
        cov = s2 * np.linalg.pinv(X.T @ X)
        print(f'   fit: {c[0]:.1f} + {c[1]:.2f}*ktitle_draws {c[2]:+.2f}*phase/100, resid sd {np.sqrt(s2):.2f}, n {len(y)}')
        for k, s in enumerate(names):
            ons = [p for p in good if s in p['on']]
            diffs = []
            for p in ons:
                nb = [byn[q]['median'] for q in (p['n'] - 1, p['n'] + 1) if q in byn and not byn[q]['on']]
                if nb:
                    diffs.append(p['median'] - np.mean(nb))
            d = np.array(diffs)
            se_pair = d.std(ddof=1) / np.sqrt(len(d)) if len(d) > 1 else float('nan')
            co, se = c[3 + k], np.sqrt(cov[3 + k, 3 + k])
            m = lambda key: np.mean([p[key] for p in ons])
            print(f'   {s:26} on n {len(ons)}: median {np.median([p["median"] for p in ons]):5.1f} ms;'
                  f' paired {d.mean() if len(d) else float("nan"):+6.2f} (sd {d.std(ddof=1) if len(d) > 1 else float("nan"):.2f}, se {se_pair:.2f}, n {len(d)});'
                  f' fit {co:+6.2f} +- {se:.2f};  wait {m("wait"):.1f} submit {m("submit"):.1f}/{m("subs"):.1f} thin {m("thin"):.0f} dropped {m("dropped"):.0f}')
        print('   phases (name=median@title draws, THIN busy = translating/threads/median, submit ms): ' + ' '.join(
            f'{p["n"]}:{"+".join(x.replace("VICTORY_KO_", "") for x in p["on"]) or "-"}={p["median"]:.1f}@{p["title"]}/T{p["thin"] / THREADS / p["median"]:.0%}/S{p["submit"]:.0f}' for p in good))


if __name__ == '__main__':
    main(sys.argv[1:])
