#!/usr/bin/env python3
"""The table of scripts/perf.sh: `perf_table.py <base numbers> <head numbers>`.

Each file has lines `<case> <what> <number>`; of several for the same thing the smallest counts.
Prints a Markdown table and exits with 1 when a number grew past its limit.
"""

import sys

# What is compared: its unit, how much it may grow, and the growth that is never too much (a small
# number moves by many percent for nothing).
LIMITS = {
    "instructions": ("M", 1e6, 0.10, 100_000),
    "peak": ("KB", 1024, 0.15, 64 * 1024),
    "kept": ("KB", 1024, 0.15, 256 * 1024),
    "held": ("KB", 1024, 0.15, 256 * 1024),
    "size": ("KB", 1024, 0.05, 64 * 1024),
    # Never too much; shown where it changed, to explain the others.
    "allocations": ("", 1, None, 0),
}
NAMES = {
    "instructions": "instructions",
    "peak": "peak memory",
    "kept": "memory kept after",
    "held": "memory held in all",
    "size": "size",
    "allocations": "allocations",
}


def read(path):
    numbers = {}
    with open(path, encoding="utf-8") as lines:
        for line in lines:
            case, what, number = line.split()
            key = (what, case)
            numbers[key] = min(int(number), numbers.get(key, int(number)))
    return numbers


def shown(number, unit, scale):
    return f"{number / scale:,.{0 if scale == 1 else 1}f} {unit}".strip()


def rows(base, head):
    """`(line of the table, too much)` for everything either side has."""
    for what, (unit, scale, most, floor) in LIMITS.items():
        for key in [key for key in {**base, **head} if key[0] == what]:
            old, new = base.get(key), head.get(key)
            if old == new and (not old or most is None):
                continue
            change, note, over = "", "", False
            if old is None or new is None:
                note = "new" if old is None else "gone"
            else:
                change = f"{(new - old) / old:+.1%}" if old else "from 0"
                over = most is not None and new > old * (1 + most) and new - old > floor
                note = "**over the limit**" if over else ""
            limit = "" if most is None else f"+{most:.0%}"
            cells = [
                key[1],
                NAMES[what],
                "" if old is None else shown(old, unit, scale),
                "" if new is None else shown(new, unit, scale),
                change,
                limit,
                note,
            ]
            yield "| " + " | ".join(cells) + " |", over


def main():
    base, head = (read(path) for path in sys.argv[1:3])
    if not head:
        sys.exit("no numbers")
    table = list(rows(base, head))
    print("| Case | What | Base | This change | Difference | Limit | |")
    print("|:---|:---|---:|---:|---:|---:|:---|")
    for line, _ in table:
        print(line)
    over = sum(over for _, over in table)
    print(f"\n{over} over the limit." if over else "\nNothing over the limit.")
    sys.exit(1 if over else 0)


if __name__ == "__main__":
    main()
