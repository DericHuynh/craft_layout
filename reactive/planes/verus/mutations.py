"""Require the proofs to catch specific *compilable* runtime regressions.

Run with the same VERUS directory and toolchain as check.sh. Mutations
are applied to temporary copies only. A compiler error, a missing anchor,
a timeout or an already failing baseline is never a successful test.
"""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

PLANES = Path(__file__).resolve().parents[1]
CASES = (
    ("hot_epoch", "hot/automatic/epoch", "self.data = candidate;", "self.data = None;",
     "accepted build discards its exact payload"),
    ("hot_epoch", "hot/automatic/epoch", " || parent != current", "",
     "superseded base publishes a new revision"),
    ("hot_epoch", "hot/automatic/epoch", " && flushing == 0 && !building && !running\n}", " && flushing == 0 && !running\n}",
     "a graph changes revision during a builder"),
    ("hot_epoch", "hot/automatic/epoch", "*data = next;", "*data = None;",
     "local generation advances without its payload"),
    ("hot_compatibility", "hot/automatic/compatibility", "same_bytes(old, new) && ", "",
     "unsupported edits outside a lifted site are accepted"),
    ("hot_compatibility", "hot/automatic/compatibility", " && same_bytes(before, after)", "",
     "an edit silently changes site identity"),
    ("hot_compatibility", "hot/automatic/compatibility", "push_word(out, index);", "push_word(out, 0);",
     "different site indices share a key"),
    ("hot_routing", "hot/automatic/routing", "out.push(slots[indices[i]]);", "out.push(slots[i]);",
     "an unrelated instance is refreshed"),
    ("hot_routing", "hot/automatic/adoption", "        route\n", "        Vec::new()\n",
     "a graph adopts the table and drops its work list"),
    ("hot_formula", "hot/automatic/formula", "value != invert", "value == invert",
     "the edited predicate uses the wrong polarity"),
    ("hot_formula", "hot/automatic/formula", "if swap { (y, x) } else { (x, y) }", "(x, y)",
     "an edit reverses the host operands"),
    ("hot_suffix", "../../macros/src/auto_suffix", "children.reverse();", "",
     "static children move into the application in reverse order"),
    ("holds", "hold_groups", "label.push(i);", "label.push(0);",
     "unrelated answers wait on the same hold"),
    ("holds", "hold_groups", "if hit { pairs.push((i, j)); }",
     "if hit && i != 0 { pairs.push((i, j)); }", "first resource loses its readers"),
    ("shipped", "effect_bits", "b[PENDING] |= bits;", "b[PENDING] = bits;",
     "second write loses previously pending slots"),
    ("map_folds", "map_fold_pending", "let rest = self.marked[w as usize] & !snapshot;",
     "let rest = 0u64;", "draining a snapshot erases new notifications"),
)


def check(folder, root, mutation=None):
    binary = Path(os.environ["VERUS"]).resolve() / "verus" if "VERUS" in os.environ else "verus"
    result = subprocess.run(
        [binary, "--edition", "2024", "--no-cheating", "--triggers-mode", "silent",
         "--num-threads", "1", "--crate-type", "lib", f"verus/{root}.rs"],
        env={"RUSTUP_TOOLCHAIN": "1.100.1", **os.environ}, cwd=folder,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=300,
    )
    report = result.stdout
    if mutation is None:
        if result.returncode or not re.search(r"[1-9][0-9]* verified, 0 errors", report):
            raise SystemExit(f"Baseline {root} failed\n{report}")
        return
    source, reason = mutation
    location = "src/" + source.rsplit("src/", 1)[-1] + ".rs:"
    if not (result.returncode != 0
            and re.search(r"verified, [1-9][0-9]* errors?", report)
            and re.search(r"error: (assertion failed|postcondition not satisfied|invariant not satisfied)", report)
            and location in report):
        raise SystemExit(f"Expected a proof violation in {source} for '{reason}'\n{report}")
    print(f"{root} rejected '{reason}'", flush=True)


# These mutations are reachable from normal source saves. Each one must
# break a specific integration test as well as the corresponding proof.
LIVE = {
    "self.data = candidate;", "*data = next;", "same_bytes(old, new) && ",
    "out.push(slots[indices[i]]);", "        route\n", "value != invert",
    "if swap { (y, x) } else { (x, y) }", "children.reverse();",
}


def live(folder, reason=None):
    result = subprocess.run(
        ["cargo", "test", "--locked", "--features", "auto-reload", "--test", "automatic"],
        env={**os.environ, "TMPDIR": str(folder.parent)}, cwd=folder,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=600,
    )
    report = result.stdout
    if reason is None:
        if result.returncode or "updates_are_complete_per_graph_and_bound_to_live_instances ... ok" not in report:
            raise SystemExit(f"Live watcher baseline failed\n{report}")
        return
    if (not result.returncode or "tests/automatic.rs:" not in report
            or "updates_are_complete_per_graph_and_bound_to_live_instances ... FAILED" not in report
            or "assertion" not in report):
        raise SystemExit(f"Expected the live watcher to detect '{reason}'\n{report}")
    print(f"Cargo rejected '{reason}'", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", action="store_true",
                        help="also test reachable mutations on a live Linux debug graph")
    runtime = parser.parse_args().runtime
    anchors = [case[2] for case in CASES]
    if runtime and any(anchors.count(anchor) != 1 for anchor in LIVE):
        raise SystemExit("Each live mutation must have exactly one proof check")
    with tempfile.TemporaryDirectory(prefix="craft-planes-verus-") as tmp:
        folder = Path(tmp) / "planes"
        shutil.copytree(PLANES.parent / "macros/src", folder.parent / "macros/src")
        for name in ("verus", "src"):
            shutil.copytree(PLANES / name, folder / name)
        if runtime:
            shutil.copy2(PLANES.parent / "macros/Cargo.toml", folder.parent / "macros")
            for name in ("Cargo.toml", "Cargo.lock"):
                shutil.copy2(PLANES / name, folder)
            for name in ("tests", "examples"):
                shutil.copytree(PLANES / name, folder / name)
            live(folder)
        for root in dict.fromkeys(case[0] for case in CASES):
            check(folder, root)
            for target, source, before, after, reason in CASES:
                if target != root:
                    continue
                path = folder / "src" / f"{source}.rs"
                original = path.read_text()
                if original.count(before) != 1:
                    raise SystemExit(f"Update the mutation anchor in {source}: {before!r}")
                path.write_text(original.replace(before, after))
                check(folder, root, (source, reason))
                if runtime and before in LIVE:
                    live(folder, reason)
                path.write_text(original)


if __name__ == "__main__":
    main()
