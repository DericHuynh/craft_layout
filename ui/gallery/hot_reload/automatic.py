"""Exercise ordinary Rust source edits on two mounted galleries and run every case.

Run python3 -B hot_reload/automatic.py from ui/gallery. Only the temporary
copy is modified. The gallery gets no instructions about how to apply edits.
"""

import os
from pathlib import Path
import signal
import subprocess
import tempfile

import test as baseline
from rules import change, read


def edits(original):
    count = change(original, baseline.ORIGINAL, baseline.EDIT)
    row = "let completion = rx::row().id(Ids::Progress).items_center().gap_3()"
    column = row.replace("row()", "column()").replace("gap_3", "gap_4")
    tail = ".child(caption(rx::text(move |cx| M::DoneOf(cx[done], cx[tasks].len()))))"
    extra = '.child(rx::label(Text::untranslated("Live progress")))'
    layout = change(change(original, row, column), tail + ";", f"{tail}\n        {extra};")
    mixed = change(change(layout, baseline.ORIGINAL, baseline.EDIT), baseline.TITLE, baseline.UPPERCASE)
    # Each rejected save would also undo the label, layout and Add edits if
    # any part of it leaked through. Both changes are legal Rust.
    capture = baseline.ORIGINAL.replace("task.done", "cx[filter].keeps(task)")
    yield "COUNT", count
    yield "UNDO_COUNT", original
    yield "LAYOUT", layout
    yield "UNDO_LAYOUT", original
    yield "MIXED", mixed
    yield "REJECT_CAPTURE", change(original, baseline.ORIGINAL, capture)
    yield "REJECT_LOGIC", change(original, "Filter::All => true,", "Filter::All => false,")
    yield "RESTORE", original
    yield "ACTION", change(original, baseline.TITLE, baseline.UPPERCASE)
    yield "UNDO_ACTION", original


def drive(app, dest):
    path = dest / "src/pages/tasks.rs"
    original = path.read_text()
    for stage, source in edits(original):
        request = read(app, "GALLERY_EDIT")
        if int(request["pid"]) != app.pid or request["stage"] != stage:
            raise RuntimeError(f"Unexpected edit request {request}")
        # Atomic save. The file watcher is the only way the new source
        # reaches the application.
        temp = path.with_suffix(".next")
        temp.write_text(source)
        temp.replace(path)
    result = read(app, "GALLERY_PASS")
    if int(result["pid"]) != app.pid or int(result["cases"]) < 1467:
        raise RuntimeError(f"Gallery restarted or skipped cases: {result}")


def run(dest, binary):
    with subprocess.Popen([binary], cwd=dest, stdout=subprocess.PIPE, text=True) as app:
        try:
            drive(app, dest)
            if app.wait(timeout=20):
                raise RuntimeError("Gallery failed on exit")
        finally:
            if app.poll() is None:
                app.kill()


def main():
    with tempfile.TemporaryDirectory(prefix="craft-auto-", dir=baseline.GALLERY.parent) as tmp:
        dest = Path(tmp)
        baseline.stage(dest, "automatic_driver.rs")
        env = os.environ.copy()
        env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
        target = Path(env.get("CARGO_TARGET_DIR", dest / "target")).resolve()
        subprocess.run(["cargo", "build", "--locked", "--target-dir", target,
                        "--features", "auto-reload", "--bin", "craft_ui_gallery"],
                       check=True, cwd=dest, env=env)

        def timeout(*_):
            raise TimeoutError("Timed out during automatic gallery validation")

        signal.signal(signal.SIGALRM, timeout)
        signal.alarm(2400)
        try:
            run(dest, target / "debug/craft_ui_gallery")
        finally:
            signal.alarm(0)


if __name__ == "__main__":
    main()
