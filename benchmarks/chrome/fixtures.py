#!/usr/bin/env python3
"""The verified fixtures as a benchmark against Chrome (benchmarks/chrome/README.md).

Collects every case a suite has verified craft lays out as the browser does:
- the Taffy fixtures in tests/conformance/passing.txt;
- the web-platform-tests cases in tests/wpt/passing.txt;
- the traversal fixtures (tests/traversal/xml).

Each case is written twice from one description:
- as a Taffy-style XML test for craft (cases/<n>.xml);
- as HTML in a <template> of one page for Chrome (page.html), its element
  attributes as inline CSS over Taffy's base stylesheet.

Both drivers time each case's first layout and record its rectangles.
fixtures_compare.py checks the rectangles again on the timed trees before
reporting any time.

    python3 benchmarks/chrome/fixtures.py target/chrome-fixtures
"""
import html
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parents[2]
TAFFY = ROOT / 'target/taffy-fixtures'
WPT_CASES = ROOT / 'target/wpt-cases'
# Attributes that are no CSS property: measured or Taffy's own.
NOT_CSS = {'scrollbar-width', 'breaks', 'flex-line-count'}
# Lengths a border attribute gives: the width of a solid border.
BORDERS = {'border-top', 'border-right', 'border-bottom', 'border-left'}


def css(element):
    out = []
    for name, value in element.attrib.items():
        if name in NOT_CSS:
            continue
        if name in BORDERS:
            out.append(f'{name}-width:{value};{name}-style:solid')
        elif name in ('font-size', 'line-height'):
            out.append(f'{name}:{value}px')
        else:
            out.append(f'{name}:{value}')
    if element.tag == 'text':
        out.append('font-family:ahem')
    return ';'.join(out)


def to_html(element):
    style = html.escape(css(element), quote=True)
    if element.tag == 'text':
        return f'<div style="{style}">{html.escape((element.text or "").strip())}</div>'
    return f'<div style="{style}">' + ''.join(to_html(child) for child in element) + '</div>'


def count(element):
    return 1 + sum(count(child) for child in element)


def taffy_cases():
    passing = set(l.strip() for l in (ROOT / 'tests/conformance/passing.txt').read_text().splitlines() if l and not l.startswith('#'))
    for path in sorted((TAFFY / 'tests/xml').rglob('*.xml')):
        name = f'{path.parent.name}/{path.stem}'
        if name in passing:
            yield 'conformance', name, path.read_text()


def wpt_cases():
    passing = set(l.rstrip('\n') for l in (ROOT / 'tests/wpt/passing.txt').read_text().splitlines() if l and not l.startswith('#'))
    for path in sorted(WPT_CASES.rglob('*.xml')):
        document = ET.parse(path).getroot()
        for case in document.findall('case'):
            name = f'{document.get("path")} {case.get("selector")} {case.get("ordinal")}'
            if name not in passing:
                continue
            wrapper = case.find('input')[0]
            test = ET.Element('test', {'name': name, 'use-rounding': 'true'})
            ET.SubElement(test, 'viewport', {'width': 'max-content', 'height': 'max-content'})
            ET.SubElement(test, 'input').append(wrapper)
            yield 'wpt', name, ET.tostring(test, encoding='unicode')


def traversal_cases():
    for path in sorted((ROOT / 'tests/traversal/xml').glob('*.xml')):
        yield 'traversal', path.stem, path.read_text()


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else 'target/chrome-fixtures')
    if not (TAFFY / 'tests/xml').is_dir():
        sys.exit('no Taffy fixtures: run benchmarks/conformance/fetch.sh')
    (out / 'cases').mkdir(parents=True, exist_ok=True)
    for old in (out / 'cases').glob('*.xml'):
        old.unlink()
    base = (TAFFY / 'scripts/gentest/test_base_style.css').read_text()
    rows, templates = [], []
    for suite, name, raw in [*taffy_cases(), *wpt_cases(), *traversal_cases()]:
        test = ET.fromstring(raw)
        viewport = test.find('viewport')
        root = test.find('input')[0]
        index = len(rows)
        (out / 'cases' / f'{index}.xml').write_text(raw)
        # The viewport: a definite size, or room enough for max-content.
        size = lambda axis, fallback: viewport.get(axis) if viewport.get(axis, '').endswith('px') else fallback
        wrapper = f'position:absolute;left:0;top:0;width:{size("width", "1000000px")};height:{size("height", "auto")}'
        templates.append(f'<template id="c{index}"><div class="case" style="{wrapper}">{to_html(root)}</div></template>')
        rows.append(f'{index}\t{suite}\t{name}\t{count(root)}')
    # The fixtures' base style, the Ahem face and its scrollbars; text is
    # Ahem, 10 px glyphs and lines unless a case says otherwise.
    # The templates live in the head: the body holds only the case being
    # laid out, so attaching it restyles nothing else.
    page = ('<!DOCTYPE html><html><head><meta charset="utf-8"><style>' + base +
            '\n.case { font-family: ahem; font-size: 10px; line-height: 1; }</style>' + '\n'.join(templates) +
            '</head><body class="border-box ltr"></body></html>')
    (out / 'page.html').write_text(page)
    (out / 'cases.tsv').write_text('\n'.join(rows) + '\n')
    suites = {}
    for row in rows:
        suites[row.split('\t')[1]] = suites.get(row.split('\t')[1], 0) + 1
    print(f'{len(rows)} cases ({", ".join(f"{k} {v}" for k, v in suites.items())}) in {out}')


if __name__ == '__main__':
    main()
