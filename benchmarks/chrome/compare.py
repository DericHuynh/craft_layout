#!/usr/bin/env python3
"""Check that both engines laid the workloads out alike, and compare their times.

    python3 benchmarks/chrome/compare.py target/chrome-bench [--markdown]

Reads `<name>.chrome.json` (`chrome.mjs`) and `<name>.craft.json` (the
`chrome_compare` bench). A workload whose rectangles differ by more than
`TOLERANCE` in any state is reported and left out of the timings.
"""
import json
import statistics
import sys
from pathlib import Path

# Blink lays out in 1/64 px units; craft in f32. Half a unit per edge, and
# the units a row of flexed items can each lose.
TOLERANCE = 0.05


def percentile(values, q):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, max(0, round(q * len(ordered) + 0.5) - 1))]


def deviation(a, b):
    if len(a) != len(b):
        return float("inf")
    return max((abs(x - y) for ra, rb in zip(a, b) for x, y in zip(ra, rb)), default=0.0)


def main():
    arguments = [a for a in sys.argv[1:] if not a.startswith("--")]
    markdown = "--markdown" in sys.argv
    out = Path(arguments[0] if arguments else "target/chrome-bench")
    index = json.loads((out / "workloads.json").read_text())
    rows, bad, version = [], [], None
    for name, entry in index.items():
        chrome_file, craft_file = out / f"{name}.chrome.json", out / f"{name}.craft.json"
        if not chrome_file.exists() or not craft_file.exists():
            continue
        chrome, craft = json.loads(chrome_file.read_text()), json.loads(craft_file.read_text())
        version = chrome["chrome"]
        worst = max(deviation(chrome[state], craft[state]) for state in ("initial", "resize", "edit"))
        if not worst <= TOLERANCE:
            bad.append((name, worst))
            continue
        for scenario in ("cold", "resize", "edit"):
            layout = chrome["us"][scenario]["layout"]
            both = [a + b for a, b in zip(layout, chrome["us"][scenario]["style"])]
            ours = [ns / 1000 for ns in craft["ns"][scenario]]
            rows.append({
                "workload": name, "nodes": entry["nodes"], "scenario": scenario, "deviation": worst,
                "chrome_layout": statistics.median(layout), "chrome_layout_p95": percentile(layout, 0.95),
                "chrome_both": statistics.median(both), "chrome_wall": chrome["us"][scenario].get("untraced_wall", float("nan")),
                "craft": statistics.median(ours), "craft_p95": percentile(ours, 0.95),
            })
    for name, worst in bad:
        print(f"MISMATCH {name}: rectangles differ by up to {worst:.4f} px", file=sys.stderr)
    if markdown:
        print(f"| Workload | Boxes | Scenario | {version} layout | with style | craft | Chrome layout / craft |")
        print("| --- | ---: | --- | ---: | ---: | ---: | ---: |")
        for r in rows:
            print(f"| `{r['workload']}` | {r['nodes']:,} | {r['scenario']} | {r['chrome_layout']:,.0f} | {r['chrome_both']:,.0f} | {r['craft']:,.1f} | {r['chrome_layout'] / r['craft']:.1f}× |")
    else:
        print("workload\tnodes\tscenario\tchrome_layout_us\tchrome_layout_p95_us\tchrome_style_layout_us\tchrome_untraced_wall_us\tcraft_us\tcraft_p95_us\tchrome_layout/craft\tmax_px_diff")
        for r in rows:
            print(f"{r['workload']}\t{r['nodes']}\t{r['scenario']}\t{r['chrome_layout']:.1f}\t{r['chrome_layout_p95']:.1f}\t{r['chrome_both']:.1f}\t{r['chrome_wall']:.1f}\t{r['craft']:.1f}\t{r['craft_p95']:.1f}\t{r['chrome_layout'] / r['craft']:.2f}\t{r['deviation']:.4f}")
    if rows:
        for scenario in ("cold", "resize", "edit"):
            ratios = [r["chrome_layout"] / r["craft"] for r in rows if r["scenario"] == scenario]
            print(f"{'' if markdown else '# '}geometric mean, {scenario}: {statistics.geometric_mean(ratios):.2f}x over {len(ratios)} workloads", file=sys.stderr if markdown else sys.stdout)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
