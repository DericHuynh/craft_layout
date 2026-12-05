#!/usr/bin/env python3
"""Compare the verified fixtures' layout times, Chrome against craft
(benchmarks/chrome/README.md), on the cases whose rectangles agree.

A case counts only when every box's rectangle in craft is within 0.05 px of
Chrome's, measured on the very trees each driver timed: chrome.json and
craft.json, from fixtures.mjs and the chrome_fixtures bench.

    python3 benchmarks/chrome/fixtures_compare.py target/chrome-fixtures [--markdown]
"""
import json
import math
import pathlib
import statistics
import sys

TOLERANCE = 0.05


def same(a, b):
    return len(a) == len(b) and all(abs(x - y) <= TOLERANCE for ra, rb in zip(a, b) for x, y in zip(ra, rb))


def geomean(values):
    return math.exp(sum(math.log(v) for v in values) / len(values)) if values else float('nan')


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    markdown = '--markdown' in sys.argv
    out = pathlib.Path(args[0] if args else 'target/chrome-fixtures')
    rows = {int(line.split('\t')[0]): line.split('\t') for line in (out / 'cases.tsv').read_text().splitlines() if line}
    chrome = {c['index']: c for c in json.loads((out / 'chrome.json').read_text())['cases']}
    craft = {c['index']: c for c in json.loads((out / 'craft.json').read_text())['cases']}
    suites = {}
    for index, row in rows.items():
        suite, boxes = row[1], int(row[3])
        entry = suites.setdefault(suite, {'cases': 0, 'equal': 0, 'chrome': [], 'style': [], 'craft': [], 'boxes': []})
        entry['cases'] += 1
        a, b = chrome.get(index), craft.get(index)
        if not a or not b or b['error'] or b['us'] is None or not same(a['rects'], b['rects']):
            continue
        if a['layout_us'] <= 0:
            continue
        entry['equal'] += 1
        entry['chrome'].append(a['layout_us'])
        entry['style'].append(a['style_us'])
        entry['craft'].append(max(b['us'], 0.01))
        entry['boxes'].append(boxes)
    header = ['suite', 'cases', 'equal', 'boxes (median)', 'Chrome layout µs (median)', 'with style', 'craft µs (median)', 'Chrome layout / craft (geomean)', 'with style / craft']
    lines = []
    total = {'equal': 0, 'chrome': [], 'style': [], 'craft': [], 'boxes': [], 'cases': 0}
    for name, e in list(suites.items()) + [('all', None)]:
        if e is None:
            e = total
        else:
            for k in ('chrome', 'style', 'craft', 'boxes'):
                total[k] += e[k]
            total['equal'] += e['equal']
            total['cases'] += e['cases']
        ratio = geomean([c / k for c, k in zip(e['chrome'], e['craft'])])
        styled = geomean([(c + s) / k for c, s, k in zip(e['chrome'], e['style'], e['craft'])])
        lines.append([name, e['cases'], e['equal'], statistics.median(e['boxes']) if e['boxes'] else '-',
                      f"{statistics.median(e['chrome']):.1f}", f"{statistics.median([c + s for c, s in zip(e['chrome'], e['style'])]):.1f}",
                      f"{statistics.median(e['craft']):.2f}", f'{ratio:.1f}×', f'{styled:.1f}×'])
    # The same by tree size, all suites together.
    buckets = [(1, 3), (4, 7), (8, 15), (16, 10**9)]
    for lo, hi in buckets:
        picked = [(c, s, k, n) for c, s, k, n in zip(total['chrome'], total['style'], total['craft'], total['boxes']) if lo <= n <= hi]
        if not picked:
            continue
        c, s, k, n = zip(*picked)
        label = f'{lo}–{hi} boxes' if hi < 10**9 else f'{lo}+ boxes'
        lines.append([label, '', len(picked), statistics.median(n), f'{statistics.median(c):.1f}', f'{statistics.median([a + b for a, b in zip(c, s)]):.1f}',
                      f'{statistics.median(k):.2f}', f'{geomean([a / b for a, b in zip(c, k)]):.1f}×', f'{geomean([(a + b) / d for a, b, d in zip(c, s, k)]):.1f}×'])
    if markdown:
        print('| ' + ' | '.join(header) + ' |')
        print('| ' + ' | '.join(['---'] + ['---:'] * (len(header) - 1)) + ' |')
        for line in lines:
            print('| ' + ' | '.join(str(v) for v in line) + ' |')
    else:
        print('\t'.join(header))
        for line in lines:
            print('\t'.join(str(v) for v in line))


if __name__ == '__main__':
    main()
