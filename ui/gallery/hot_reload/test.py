"""Patch a mounted rule alone, then with a button, undo each and replay all cases.

Run `python3 hot_reload/test.py` from ui/gallery on Linux with dx 0.7.10.
Use a trusted local development machine. This loads code into a live process.
"""

import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
GALLERY = HERE.parent
ORIGINAL = "let done = cx.derive(move |cx| cx[tasks].iter().filter(|task| task.done).count());"
EDIT = ORIGINAL.replace("|task| task.done", "|task| !task.done")
TITLE = "let title = String::from(cx[draft].trim());"
UPPERCASE = "let title = cx[draft].trim().to_uppercase();"


def instrument(dest):
    # Both probes observe real siblings of the edited computation. Capture
    # the original counters at mount so replacement code cannot count into
    # another copy of a static in the newly loaded library.
    path = dest / "src/pages/tasks.rs"
    source = path.read_text()
    shown = "cx[tasks].iter().filter(|task| cx[filter].keeps(task)).cloned().collect::<Vec<Task>>()"
    probes = [
        (f"let shown = cx.derive(move |cx| {shown});",
         "let probes = crate::gallery_probes();\n"
         "    let shown = cx.derive(move |cx| {\n"
         "        probes.shown.fetch_add(1, std::sync::atomic::Ordering::Relaxed);\n"
         f"        {shown}\n"
         "    });"),
        ("let id = cx[task].id;",
         "let id = cx[task].id;\n"
         "    let probes = crate::gallery_probes();"),
        ("|_, priority| priority.tag().into()",
         "move |_, priority| {\n"
         "                    probes.tags.fetch_add(1, std::sync::atomic::Ordering::Relaxed);\n"
         "                    priority.tag().into()\n"
         "                }"),
    ]
    for original, replacement in probes:
        if source.count(original) != 1:
            raise RuntimeError(f"Update the Tasks isolation probe for {original}")
        source = source.replace(original, replacement)
    path.write_text(source)


def stage(dest, driver="driver.rs"):
    # dx patches the final binary crate. Keep the complete gallery, including
    # the test generator and localized strings, in that crate. Never change
    # the developer's source tree or move app code into a synthetic wrapper.
    for folder in ("src", "locales", "tests"):
        shutil.copytree(GALLERY / folder, dest / folder)
    for name in ("build.rs", "Cargo.lock"):
        shutil.copy2(GALLERY / name, dest / name)
    manifest = (GALLERY / "Cargo.toml").read_text()
    manifest = manifest[:manifest.index("[lib]")] + manifest[manifest.index("[features]"):]
    (dest / "Cargo.toml").write_text(manifest)
    lib = dest / "src/lib.rs"
    main = lib.with_name("main.rs")
    lib.rename(main)
    with main.open("a") as f:
        f.write("\n" + (HERE / driver).read_text())
    instrument(dest)


def drive(dest, output):
    path = dest / "src/pages/tasks.rs"
    source = path.read_text()
    assert source.count(ORIGINAL) == 1, "Tasks completion rule changed. Update the live edit."
    assert source.count(TITLE) == 1, "Tasks add handler changed. Update the live edit."
    expected = iter(["READY", "ISOLATED", "UNDONE", "PATCHED", "RESTORED", "INTERACTIONS", "PASS"])
    pid = None
    for line in output:
        print(line, end="", flush=True)
        if any(failure in line for failure in ("Build failed", "Failed to generate patch", "panicked at", "hot patch failed")):
            raise RuntimeError(line)
        marker = re.search(r"GALLERY_([A-Z]+) pid=(\d+)", line)
        if marker is None:
            continue
        stage_name, current = marker.groups()
        if pid is None:
            pid = current
        if current != pid or stage_name != next(expected):
            raise RuntimeError("Gallery was restarted or skipped a check")
        if stage_name == "READY":
            path.write_text(source.replace(ORIGINAL, EDIT))
        elif stage_name == "UNDONE":
            path.write_text(source.replace(ORIGINAL, EDIT).replace(TITLE, UPPERCASE))
        elif stage_name in ("ISOLATED", "PATCHED"):
            path.write_text(source)
        elif stage_name == "PASS":
            return
    raise RuntimeError("dx exited before the catalog finished")


def serve(dest):
    if not shutil.which("dx"):
        raise SystemExit("Install Dioxus CLI 0.7.10 (dx) first")
    command = [
        "dx", "serve", "--features", "hot-reload", "--bin", "craft_ui_gallery",
        "--platform", "linux", "--renderer", "native", "--hot-patch",
        "--interactive", "false", "--open", "false",
    ]
    # Keep debug assertions and the symbol table for patching. Omitting
    # line tables saves hundreds of MB per library with this test catalog.
    env = os.environ.copy()
    env.setdefault("CARGO_PROFILE_DESKTOP_DEV_DEBUG", "0")
    with subprocess.Popen(command, cwd=dest, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, start_new_session=True) as server:
        def timeout(*_):
            raise TimeoutError("Timed out waiting for the gallery hot reload test")
        signal.signal(signal.SIGALRM, timeout)
        signal.alarm(2400)
        try:
            drive(dest, server.stdout)
        finally:
            signal.alarm(0)
            if server.poll() is None:
                os.killpg(server.pid, signal.SIGTERM)
                try:
                    server.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(server.pid, signal.SIGKILL)


def run():
    # Sibling of gallery, so the exact same relative dependencies and
    # component test sources are used by Cargo and build.rs.
    with tempfile.TemporaryDirectory(prefix="craft-live-", dir=GALLERY.parent) as tmp:
        dest = Path(tmp)
        stage(dest)
        serve(dest)


if __name__ == "__main__":
    run()
