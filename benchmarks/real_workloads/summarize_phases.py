#!/usr/bin/env python3
"""Summarize paired runs from the real_workloads --phase-timings report."""

import argparse
import csv
from pathlib import Path
from statistics import median


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--phases", action="store_true", help="include individual edit phases")
    options = parser.parse_args()

    groups = {}
    with options.report.open() as report:
        for row in csv.DictReader(report, delimiter="\t"):
            phase = row["phase"]
            mode = row["mode"]
            if phase != "all" and not options.phases:
                continue
            modes = groups.setdefault((row["workload"], phase), {}).setdefault(row["run"], {})
            if mode in modes:
                raise ValueError(f"duplicate sample for {row['workload']} run {row['run']} phase {phase}")
            modes[mode] = (float(row["p50_us"]), float(row["p95_us"]))

    print("workload\tphase\truns\tbatch_p50_us\tbatch_p95_us\tfull_p50_us"
          "\tbatch_p95/batch_p50\tfull_p50/batch_p50")
    for (workload, phase), runs in groups.items():
        if any(modes.keys() != {"batch", "full"} for modes in runs.values()):
            raise ValueError(f"incomplete pair for {workload} phase {phase}")
        pairs = [(*modes["batch"], modes["full"][0]) for modes in runs.values()]
        batch_p50, batch_p95, full_p50 = map(median, zip(*pairs))
        tail = median(p95 / p50 for p50, p95, _ in pairs)
        speedup = median(full / p50 for p50, _, full in pairs)
        print(f"{workload}\t{phase}\t{len(runs)}\t{batch_p50:.3f}\t{batch_p95:.3f}\t{full_p50:.3f}"
              f"\t{tail:.3f}\t{speedup:.3f}")


if __name__ == "__main__":
    main()
