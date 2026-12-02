#!/usr/bin/env python3
"""Generate the Chrome comparison workloads.

Each workload is one tree of boxes written twice from the same description:
as a Taffy-style XML fixture (the conformance translator's input, for craft)
and as an HTML page with the same properties as inline styles over Taffy's
base stylesheet (for Chrome). A scenario file names the two edits both
engines replay: a width change of the root, and a local edit.

    python3 benchmarks/chrome/workloads.py target/chrome-bench
"""
import json
import sys
from pathlib import Path


class Box:
    def __init__(self, children=(), **style):
        # Python names to CSS names: flex_grow -> flex-grow.
        self.style = {name.replace("_", "-"): str(value) for name, value in style.items()}
        self.children = list(children)

    def count(self):
        return 1 + sum(child.count() for child in self.children)

    def preorder(self):
        yield self
        for child in self.children:
            yield from child.preorder()


def pad(all_sides=None, x=None, y=None):
    x = all_sides if x is None else x
    y = all_sides if y is None else y
    return {"padding_left": f"{x}px", "padding_right": f"{x}px", "padding_top": f"{y}px", "padding_bottom": f"{y}px"}


def px(value):
    return f"{value}px"


def row_item(i):
    """One list row: icon, two text lines, tags, a meta field and a button."""
    tags = [Box(width=px(40), height=px(18)) for _ in range(i % 3 + 1)]
    return Box(
        [
            Box(width=px(24), height=px(24), flex_shrink=0),
            Box(
                [Box(height=px(18)), Box(height=px(14), width=px(120 + 10 * (i % 7)))],
                flex_direction="column", flex_grow=1, flex_basis=px(0), row_gap=px(2),
            ),
            Box(tags, column_gap=px(4)),
            Box(width=px(90), height=px(16)),
            Box(width=px(64), height=px(28)),
        ],
        align_items="center", column_gap=px(8), **pad(x=12, y=6),
    )


def list_rows(rows):
    """A long list, as a table or a feed: CSS defaults throughout."""
    root = Box([row_item(i) for i in range(rows)], position="absolute", flex_direction="column", width=px(1200))
    edit = root.children[rows // 2].children[1].children[1]
    return root, edit, ("height", ["14px", "34px"])


def panels(depth, width, height):
    """Nested splits, every pane sharing its parent's space."""
    def pane(level, horizontal):
        grow = {"flex_grow": 1, "flex_basis": px(0), "min_width": px(0), "min_height": px(0)}
        if level == 0:
            return Box(**grow)
        return Box(
            [pane(level - 1, not horizontal) for _ in range(3)],
            flex_direction="row" if horizontal else "column", column_gap=px(2), row_gap=px(2), **pad(2), **grow,
        )
    root = pane(depth, True)
    root.style.update({"position": "absolute", "width": px(width), "height": px(height)})
    for name in ("flex-grow", "flex-basis"):
        del root.style[name]
    # A pane in the middle of the tree: a splitter drag.
    edit = root
    for _ in range(depth - 1):
        edit = edit.children[1]
    return root, edit.children[1], ("flex-grow", ["1", "2"])


def chips(count):
    """Tags that wrap onto lines, between a header and a footer."""
    items = [Box(width=px(40 + (i * 37) % 90), height=px(24), flex_shrink=0) for i in range(count)]
    wrap = Box(items, flex_wrap="wrap", align_content="flex-start", column_gap=px(6), row_gap=px(6), **pad(8))
    root = Box([Box(height=px(40)), wrap, Box(height=px(40))], position="absolute", flex_direction="column", width=px(1200))
    return root, items[count // 2], ("width", ["60px", "140px"])


def card(i):
    return Box(
        [
            Box(height=px(80 + 20 * (i % 3))),
            Box(height=px(18)),
            Box(height=px(14)),
            Box([Box(width=px(50), height=px(22)), Box(width=px(50), height=px(22))], column_gap=px(6)),
        ],
        flex_direction="column", row_gap=px(6), **pad(8),
    )


def cards(count):
    """A card gallery: four equal columns, rows as tall as their tallest card."""
    grid = Box(
        [card(i) for i in range(count)],
        display="grid", grid_template_columns="repeat(4, 1fr)", column_gap=px(12), row_gap=px(12), **pad(12),
    )
    root = Box([grid], position="absolute", flex_direction="column", width=px(1200))
    return root, grid.children[count // 2].children[0], ("height", ["80px", "160px"])


def app(rows):
    """An application shell: header, sidebar, a toolbar that wraps over a list, and a property panel."""
    header = Box(
        [Box(width=px(32), height=px(32))] + [Box(width=px(72), height=px(28)) for _ in range(5)]
        + [Box(flex_grow=1, flex_basis=px(0))] + [Box(width=px(32), height=px(32)) for _ in range(3)],
        align_items="center", column_gap=px(8), height=px(48), flex_shrink=0, **pad(x=12, y=0),
    )
    nav = [
        Box([Box(width=px(20), height=px(20), flex_shrink=0), Box(height=px(16), flex_grow=1, flex_basis=px(0))],
            align_items="center", column_gap=px(8), **pad(x=12, y=6))
        for _ in range(30)
    ]
    sidebar = Box(nav, flex_direction="column", width=px(240), flex_shrink=0)
    toolbar = Box(
        [Box(width=px(60 + (i * 29) % 70), height=px(28), flex_shrink=0) for i in range(20)],
        flex_wrap="wrap", align_content="flex-start", column_gap=px(6), row_gap=px(6), flex_shrink=0, **pad(8),
    )
    listing = Box([row_item(i) for i in range(rows)], flex_direction="column", flex_shrink=0)
    main = Box([toolbar, listing], flex_direction="column", flex_grow=1, flex_basis=px(0), min_width=px(0))
    fields = [
        Box([Box(width=px(90), height=px(16), flex_shrink=0), Box(height=px(24), flex_grow=1, flex_basis=px(0))],
            align_items="center", column_gap=px(8), **pad(x=12, y=4))
        for _ in range(40)
    ]
    panel = Box(fields, flex_direction="column", width=px(300), flex_shrink=0)
    body = Box([sidebar, main, panel], flex_grow=1, flex_basis=px(0), min_height=px(0))
    root = Box([header, body], position="absolute", flex_direction="column", width=px(1400), height=px(900))
    # Collapsing the sidebar: the main column widens, its toolbar rewraps.
    return root, sidebar, ("width", ["240px", "64px"])


WORKLOADS = {
    "list_1k": lambda: list_rows(100),
    "list_10k": lambda: list_rows(1000),
    "panels_1k": lambda: panels(6, 1600, 1000),
    "panels_10k": lambda: panels(8, 6000, 4000),
    "chips_1k": lambda: chips(1000),
    "chips_10k": lambda: chips(10000),
    "cards_1k": lambda: cards(143),
    "cards_10k": lambda: cards(1430),
    "app_1k": lambda: app(80),
    "app_10k": lambda: app(950),
}

# Taffy's base stylesheet for its browser fixtures (`scripts/gentest/test_base_style.css`),
# without the test font and the colors.
BASE_STYLE = """
body { padding: 0; margin: 0; }
div, span, img { box-sizing: border-box; position: relative; border: 0 solid red; margin: 0; padding: 0; }
div { display: flex; }
body > * { position: absolute; }
"""


def xml(box, depth=2):
    indent = "  " * depth
    attributes = "".join(f' {name}="{value}"' for name, value in box.style.items())
    if not box.children:
        return f"{indent}<div{attributes}/>\n"
    return f"{indent}<div{attributes}>\n" + "".join(xml(child, depth + 1) for child in box.children) + f"{indent}</div>\n"


def html(box, root=False):
    style = "".join(f"{name}:{value};" for name, value in box.style.items())
    identity = ' id="test-root"' if root else ""
    return f'<div{identity} style="{style}">' + "".join(html(child) for child in box.children) + "</div>"


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "target/chrome-bench")
    out.mkdir(parents=True, exist_ok=True)
    index = {}
    for name, build in WORKLOADS.items():
        root, target, (prop, values) = build()
        # The edit goes back and forth from the tree as built.
        target.style[prop] = values[0]
        order = list(root.preorder())
        scenarios = {
            # The root's width: everything that follows it lays out again.
            "resize": {"node": 0, "property": "width", "values": [root.style["width"], px(int(root.style["width"][:-2]) * 3 // 4)]},
            # One box in the middle of the tree.
            "edit": {"node": order.index(target), "property": prop, "values": values},
        }
        (out / f"{name}.xml").write_text(
            f'<test name="{name}" use-rounding="false">\n  <viewport width="max-content" height="max-content"/>\n  <input>\n{xml(root)}  </input>\n</test>\n'
        )
        (out / f"{name}.html").write_text(
            f"<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><style>{BASE_STYLE}</style></head><body>{html(root, True)}</body></html>\n"
        )
        index[name] = {"nodes": root.count(), "scenarios": scenarios}
    (out / "workloads.json").write_text(json.dumps(index, indent=1))
    # The same table for the Rust driver: name, nodes, then node, property and both values of each scenario.
    lines = []
    for name, entry in index.items():
        fields = [name, str(entry["nodes"])]
        for scenario in ("resize", "edit"):
            s = entry["scenarios"][scenario]
            fields += [str(s["node"]), s["property"], *s["values"]]
        lines.append("\t".join(fields))
    (out / "workloads.tsv").write_text("\n".join(lines) + "\n")
    for name, entry in index.items():
        print(f"{name}\t{entry['nodes']} nodes")


if __name__ == "__main__":
    main()
