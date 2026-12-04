"""WH1: the writer census table from a run's stderr.log (the last cumulative block of `writer census` lines).

    python -I census.py <label|path to stderr.log> [--all]

Prints per class the sampling line, then the writer sites (untold first). --all: every site line of the last block.
Reads the log as data only.
"""
import os
import re
import sys

RUNS = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))


def log_path(arg):
    if os.path.exists(arg):
        return arg
    return os.path.join(RUNS, f"bench-{arg}", "stderr.log")


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    every = "--all" in sys.argv
    if not args:
        print(__doc__)
        return 2
    path = log_path(args[0])
    head, classes, sites = None, [], []
    block = None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if "writer census (VICTORY_WRITER_CENSUS, WH1), since the start" in line:
                block = {"head": line.strip(), "classes": [], "sites": []}
                head, classes, sites = block["head"], block["classes"], block["sites"]
            elif block is not None and "writer census [" in line and "): sampled" in line:
                classes.append(line.strip())
            elif block is not None and "writer census site [" in line:
                sites.append(line.strip())
    if block is None:
        print("no writer census lines in", path)
        return 1
    strip = lambda s: re.sub(r"^.*?INFO [^ ]+: ", "", s)
    print(strip(head))
    print()
    for c in classes:
        key = re.search(r"writer census \[(\w+)\]", c).group(1)
        print(strip(c))
        mine = [s for s in sites if f"site [{key}]" in s]
        shown = mine if every else [s for s in mine if not re.search(r"UNTOLD 0 \(", s)][:20]
        for s in shown:
            print("   ", strip(s).replace(f"writer census site [{key}] ", ""))
        if not every and len(mine) > len(shown):
            print(f"    ... {len(mine) - len(shown)} more sites with no untold write (--all)")
        print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
