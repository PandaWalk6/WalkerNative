"""Engineer T: read the texture race lines (VICTORY_WC_TEXTURE_RACE=1, textold-8+) of a bench log.

Usage: python tx_race.py <bench folder or stderr.log> [--from-frame N]
Prints per-run sums (per frame means over the periods), the periods with any (A) over card texels or (B) change,
and the distinct named cases grouped by texture with their count and first/last time.
"""
import re
import sys
from collections import OrderedDict
from pathlib import Path

LINE = re.compile(
    r"^(\S+)\s.*texture race \(VICTORY_WC_TEXTURE_RACE=1, engineer T\), per frame: \(A\) arena uploads ([\d.]+), "
    r"OVER POSSIBLE CARD TEXELS ([\d.]+) \(a card tell ([\d.]+), a tell only in the same block ([\d.]+), first reads "
    r"([\d.]+)\); \(B\) second looks ([\d.]+), CHANGED WITH NO NEWER TELL (\d+) \(dropped (\d+)\); \[(.*)\]\s*$"
)
CASE_A = re.compile(r"^\(A\) (0x[0-9a-f]+)\+(0x[0-9a-f]+) (.*?) resource (0x[0-9a-f]+): (.*?); read as (.*?); newest tell over its blocks: (.*)$")
CASE_B = re.compile(r"^\(B\) (0x[0-9a-f]+)\+(0x[0-9a-f]+) (.*)$")


def main() -> None:
    path = Path(sys.argv[1])
    if path.is_dir():
        path = path / "stderr.log"
    rows = []
    cases: "OrderedDict[str, list]" = OrderedDict()
    with open(path, "rb") as f:
        for raw in f:
            if b"texture race (VICTORY_WC_TEXTURE_RACE=1" not in raw:
                continue
            text = raw.decode("utf-8", "replace").rstrip("\r\n")
            m = LINE.match(text)
            if not m:
                print("unparsed:", text[:200])
                continue
            t = m.group(1)
            v = [float(m.group(i)) for i in range(2, 10)]
            rows.append((t, v))
            named = m.group(10)
            for case in [c.strip() for c in named.split("; (") if c.strip()]:
                if not case.startswith("("):
                    case = "(" + case
                ma = CASE_A.match(case)
                mb = CASE_B.match(case)
                if ma:
                    key = f"(A) {ma.group(1)}+{ma.group(2)} {ma.group(3)} res {ma.group(4)}: {ma.group(5).strip()}"
                    detail = f"read as {ma.group(6)}; newest tell {ma.group(7)}"
                elif mb:
                    key = f"(B) {mb.group(1)}+{mb.group(2)}"
                    detail = mb.group(3)
                else:
                    key, detail = case[:120], ""
                e = cases.setdefault(key, [0, t, t, detail])
                e[0] += 1
                e[2] = t
                e[3] = detail
    if not rows:
        print("no texture race lines")
        return
    n = len(rows)
    names = ["uploads/f", "over card texels/f", "card tell/f", "same block only/f", "first reads/f", "second looks/f"]
    print(f"{path}: {n} periods, {rows[0][0]} .. {rows[-1][0]}")
    for i, name in enumerate(names):
        print(f"  {name:22s} mean {sum(r[1][i] for r in rows) / n:.3f}  max {max(r[1][i] for r in rows):.3f}")
    print(f"  (B) changed with no newer tell: total {int(sum(r[1][6] for r in rows))}; dropped total {int(sum(r[1][7] for r in rows))}")
    hot = [(t, v) for t, v in rows if v[1] > 0 or v[6] > 0]
    print(f"periods with (A) over card texels or (B) changes: {len(hot)} of {n}")
    for t, v in hot[:40]:
        print(f"  {t}  A over {v[1]:.3f} (card {v[2]:.3f}, block {v[3]:.3f}, first {v[4]:.3f})  B {int(v[6])}")
    print(f"distinct named cases (at most 12 named a period): {len(cases)}")
    for key, (count, first, last, detail) in cases.items():
        print(f"  x{count} {first[11:19]}..{last[11:19]} {key}\n      {detail}")
    # The named (A) sample split by what caused the re-read (the newest tell over the texture's blocks).
    split: "OrderedDict[str, int]" = OrderedDict()
    for key, (count, _f, _l, detail) in cases.items():
        if not key.startswith("(A)"):
            continue
        if "read as its first read" in detail:
            cause = "first read"
        elif "read as the safety net" in detail:
            cause = "safety net"
        elif "newest tell none" in detail:
            cause = "no tell (exact)"
        else:
            who = "card" if "the card's writes landed" in detail else ("title" if "hooked writers" in detail else "kernel/ours")
            where = "inside the texture" if "inside the texture" in detail else "neighbour in its 64 KiB block"
            cause = f"{who} tell, {where}"
        split[cause] = split.get(cause, 0) + count
    if split:
        print("named (A) uploads by cause (a sample: at most 12 named a period):")
        for cause, count in split.items():
            print(f"  {count:6d}  {cause}")
    if "--ops" in sys.argv:
        ops_dir = Path(sys.argv[sys.argv.index("--ops") + 1])
        who_writes(cases, ops_dir)


ENTRY = re.compile(r'"([^"]*)"')


def who_writes(cases, ops_dir: Path) -> None:
    """For each (A) texture, the programs in the captured frames' listings that write or read it."""
    textures = OrderedDict()
    for key in cases:
        m = re.match(r"^\(A\) (0x[0-9a-f]+)\+(0x[0-9a-f]+) (.*?) res (0x[0-9a-f]+):", key)
        if m:
            textures[(m.group(1), m.group(4))] = m.group(3)
    if not textures:
        return
    files = sorted(ops_dir.glob("frame-*-ops.txt"))
    print(f"programs over the (A) textures in {len(files)} frame listings of {ops_dir}:")
    for (addr, res), shape in textures.items():
        roles: "OrderedDict[str, set]" = OrderedDict()
        for path in files:
            text = path.read_bytes().decode("utf-8", "replace")
            # One record per operation; a record's text runs over several lines.
            records = re.split(r"\n(?=\d+ list 0x)", text)
            for line in records:
                if True:
                    line = line.replace("\n", " ")
                    if addr not in line and (res == "0x0" or res not in line):
                        continue
                    name = re.search(r"names \[([^\]]*)\]", line)
                    prog = name.group(1) if name else line.split("|")[0].strip()[:60]
                    kind = "?"
                    tm = re.search(r"targets \[([^\]]*)\]", line)
                    dm = re.search(r"depth Some\(\"([^\"]*)\"\)", line)
                    if tm and (addr in tm.group(1) or res in tm.group(1)):
                        kind = "render target"
                    elif dm and (addr in dm.group(1) or res in dm.group(1)):
                        kind = "depth target"
                    else:
                        for e in ENTRY.findall(line):
                            if addr in e or res in e:
                                kind = "writes (UAV)" if (" Uav " in e or "uav=true" in e) else "reads"
                                break
                        if kind == "?" and " copy" in line.split("|")[0]:
                            kind = "copy"
                    roles.setdefault(kind, set()).add(prog)
        print(f"  {addr} {shape} resource {res}:")
        if not roles:
            print("    (not in the listings)")
        for kind, progs in roles.items():
            print(f"    {kind}: {', '.join(sorted(progs))[:400]}")


if __name__ == "__main__":
    main()
