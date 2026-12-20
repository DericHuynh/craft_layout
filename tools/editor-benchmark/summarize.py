#!/usr/bin/env python3
"""Summarize replay output. Each argument is LABEL=filename[,filename...]."""

from collections import Counter, defaultdict
from math import ceil
from pathlib import Path
from statistics import median
import sys

OPERATIONS = {
    "startup": "Start app",
    "open_project": "Open UI project",
    "open_file": "Open editor source",
    "wheel_frame": "Scroll one wheel step",
    "edit_key": "Commit one character",
    "switch_file": "Switch file",
    "reopen_file": "Reopen edited file",
    "switch_project": "Switch project",
    "open_large_file": "Open large source file",
}


def read(paths):
    timings = defaultdict(list)
    frame_counts = defaultdict(Counter)
    for path in paths:
        runs = defaultdict(Counter)
        elapsed = Counter()
        for line in Path(path).read_text().splitlines():
            if not line.startswith("SAMPLE "):
                continue
            _, operation, run, ns, frames = line.split()
            assert operation in OPERATIONS and int(ns) > 0 and int(frames) > 0, line
            timings[operation].append(int(ns) / 1e6)
            frame_counts[operation][int(frames)] += 1
            runs[run][operation] += 1
            elapsed[run] += int(ns)
        assert runs and all(counts == expected_counts() for counts in runs.values()), path
        timings["total"].extend(ns / 1e6 for ns in elapsed.values())
    return timings, frame_counts


def expected_counts():
    return Counter({**dict.fromkeys(OPERATIONS, 1), "wheel_frame": 6, "edit_key": 17})


def percent95(values):
    return sorted(values)[ceil(0.95 * len(values)) - 1]


if not sys.argv[1:]:
    sys.exit("Usage: summarize.py LABEL=filename[,filename...] ...")
columns = []
for arg in sys.argv[1:]:
    label, paths = arg.split("=", 1)
    columns.append((label, *read(paths.split(","))))

print("| Operation | " + " | ".join(label for label, *_ in columns) + " |")
print("|---|" + "---:|" * len(columns))
for op, name in (*OPERATIONS.items(), ("total", "Total timed replay")):
    cells = [f"{median(data[op]):.3f} / {percent95(data[op]):.3f}" for _, data, _ in columns]
    print(f"| {name} | " + " | ".join(cells) + " |")

print("\nScenes per operation (min–max)\n")
for label, _, frames in columns:
    print(label, ", ".join(f"{op}={min(count)}–{max(count)}" for op, count in frames.items()))
