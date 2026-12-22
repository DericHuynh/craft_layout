"""Real save-to-frame benchmark for two live, full native galleries on Linux.

Run python3 -B hot_reload/rules.py from ui/gallery in a trusted local checkout.
The only edited file is a temporary copy. The running gallery compiles it
and loads the resulting machine code. Neither a restart nor a mocked rule
dispatcher participates in the measurements.
"""
import argparse
import csv
import math
import os
from pathlib import Path
import signal
import statistics
import subprocess
import tempfile
import time

import test as baseline


def change(source, old, new):
    if source.count(old) != 1:
        raise RuntimeError(f"Update the rule edit for {old!r}")
    return source.replace(old, new)


def edits(original, repeats):
    count = change(original, "selected(done, present)", "selected(!done, present)")
    helper = change(original, "done & present", "!done & present")
    action = change(count, "\n    0\n", "\n    1\n")
    for _ in range(repeats):
        for stage, code in (("COUNT", count), ("HELPER", helper), ("BOTH", action)):
            yield stage, code, 4, 5
            yield "UNDO", original, 1, 5
    yield "NOOP", original + "// Same computation.\n", 1, 5
    # Reject an identical scalar ABI with reversed names, followed by a
    # valid signature that fails type checking. The host stays usable.
    yield "REJECT", change(original, "count(done: u64, present: u64)",
                           "count(present: u64, done: u64)"), 1, 5
    yield "REJECT", change(original, "selected(done, present)", "unknown(done, present)"), 1, 5
    yield "ACTION", action, 4, 5
    yield "RESTORE", original, 1, 6


def read(app, marker):
    for line in app.stdout:
        print(line, end="", flush=True)
        if line.startswith(marker + " "):
            return dict(field.split("=", 1) for field in line.split()[1:])
    raise RuntimeError(f"Gallery exited before {marker}, status {app.wait()}")


def summarize(samples):
    for name in ("COUNT", "HELPER", "BOTH", "UNDO", "CHANGED"):
        stages = {"COUNT", "HELPER", "BOTH", "UNDO"} if name == "CHANGED" else {name}
        subset = [s for s in samples if s["stage"] in stages]
        for field in ("build_us", "load_us", "frame_us", "verify_us", "save_to_frame_us", "elapsed_us"):
            values = sorted(int(s[field]) for s in subset)
            p95 = values[math.ceil(0.95 * len(values)) - 1]
            print(f"{name} {field} n={len(values)} median={statistics.median(values)} "
                  f"p95={p95} max={values[-1]}", flush=True)


def drive(app, dest, repeats, output):
    path = dest / "src/pages/task_rules.rs"
    original = path.read_text()
    ready = read(app, "GALLERY_READY")
    if int(ready["pid"]) != app.pid:
        raise RuntimeError("Wrong host PID")
    samples = []
    for stage, source, expected, total in edits(original, repeats):
        start = time.perf_counter_ns()
        # Atomically save, as in an editor. No file was staged before start.
        temp = path.with_suffix(".next")
        temp.write_text(source)
        temp.replace(path)
        app.stdin.write(f"{stage} {expected} {total}\n")
        app.stdin.flush()
        frame = read(app, "GALLERY_FRAME")
        first_frame = (time.perf_counter_ns() - start) // 1000
        if frame["pid"] != ready["pid"] or frame["stage"] != stage:
            raise RuntimeError(f"Wrong host or out-of-order frame {frame}")
        sample = read(app, "GALLERY_SAMPLE")
        sample["save_to_frame_us"] = first_frame
        sample["elapsed_us"] = (time.perf_counter_ns() - start) // 1000
        if sample["pid"] != ready["pid"] or sample["stage"] != stage:
            raise RuntimeError(f"Wrong host or out-of-order sample {sample}")
        print(f"GALLERY_ELAPSED stage={stage} save_to_frame_us={first_frame} elapsed_us={sample['elapsed_us']}", flush=True)
        samples.append(sample)
    app.stdin.write("QUIT\n")
    app.stdin.flush()
    if output:
        with output.open("w", newline="") as out:
            writer = csv.DictWriter(out, fieldnames=samples[0].keys())
            writer.writeheader()
            writer.writerows(samples)
    summarize(samples)
    final = read(app, "GALLERY_PASS")
    if final["pid"] != ready["pid"] or final["cases"] != ready["cases"]:
        raise RuntimeError("Gallery restarted or skipped cases")


def run(dest, binary, repeats, output, live):
    env = dict(os.environ, CRAFT_LIVE_FRAMES="1" if live else "0")
    with subprocess.Popen([binary], cwd=dest, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as app:
        try:
            drive(app, dest, repeats, output)
            if app.wait(timeout=20):
                raise RuntimeError("Gallery failed on exit")
        finally:
            if app.poll() is None:
                app.kill()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--repeats", type=int, default=6, help="Six edits and undos per cycle")
    cli.add_argument("--output", type=Path, help="Write raw samples to this CSV file")
    cli.add_argument("--live-frames", action="store_true",
                     help="Skip the extra debug paint oracle on the primary window only")
    args = cli.parse_args()
    if args.repeats < 1:
        cli.error("At least one cycle is required")
    with tempfile.TemporaryDirectory(prefix="craft-rules-", dir=baseline.GALLERY.parent) as tmp:
        dest = Path(tmp)
        baseline.stage(dest, "rules_driver.rs")
        env = os.environ.copy()
        env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
        target = Path(env.get("CARGO_TARGET_DIR", dest / "target")).resolve()
        start = time.monotonic()
        subprocess.run(["cargo", "build", "--locked", "--target-dir", target,
                        "--features", "rule-reload", "--bin", "craft_ui_gallery"],
                       check=True, cwd=dest, env=env)
        print(f"GALLERY_HOST_BUILD seconds={time.monotonic() - start:.3f}", flush=True)

        def timeout(*_):
            raise TimeoutError("Timed out waiting for full-gallery validation")
        signal.signal(signal.SIGALRM, timeout)
        signal.alarm(2400)
        try:
            run(dest, target / "debug/craft_ui_gallery", args.repeats, args.output, args.live_frames)
        finally:
            signal.alarm(0)


if __name__ == "__main__":
    main()
