"""Exercise the real file watcher without touching the caller's working source."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SHOTS = HERE / "target/frames/house_lights"


def change(text, old, new):
    assert text.count(old) == 1, f"expected a unique {old!r} in the view"
    return text.replace(old, new)


def edits(source):
    def price(amount):
        return change(source, "checked_mul(24u64)", f"checked_mul({amount}u64)")

    action = change(source, "String::from(cx[draft].trim())", "cx[draft].trim().to_uppercase()")
    mixed = change(action, "checked_mul(24u64)", "checked_mul(22u64)")
    start = mixed.index("let charges = rx::row()")
    end = mixed.index(";", start)
    block = change(mixed[start:end], "rx::row()", "rx::column()")
    block = change(block, ".gap_2()", ".gap_3()")
    block += '\n        .child(rx::label(Text::untranslated("Opening offer")))'
    return {
        "rate": price(19),
        "overflow": price(2**64 - 1),
        "mixed": mixed[:start] + block + mixed[end:],
        "reject_capture": change(price(31), "cx[draft].trim())", "cx[query].trim())"),
        "reject_parse": price(17) + "\nfn incomplete(\n",
        "restore": source,
        "action": action,
        "undo_action": source,
    }


def run(stage):
    shutil.copytree(HERE / "src", stage / "src")
    shutil.copytree(HERE / "tests", stage / "tests")
    # The watcher embeds its source root. Give the copy a separate Cargo
    # identity so a shared target cannot reuse the working app's executable.
    for name in ("Cargo.toml", "Cargo.lock"):
        text = change((HERE / name).read_text(), 'name = "house_lights"',
                      'name = "house_lights_reload"')
        if name == "Cargo.toml":
            text = text.replace('path = "../..', 'path = "../../../..')
            text += '\n[lib]\nname = "house_lights"\n'
        (stage / name).write_text(text)
    source = stage / "src/lib.rs"
    source.touch()  # Recompile with this temporary directory on repeat runs.
    pending = edits(source.read_text())
    env = dict(os.environ, HOUSE_SHOTS=str(SHOTS))
    env.setdefault("CARGO_TARGET_DIR", str(HERE / "target"))
    command = ["cargo", "test", "--locked", "--features", "auto-reload", "--test", "live",
               "--", "--ignored", "--nocapture"]
    with subprocess.Popen(command, cwd=stage, env=env, text=True,
                          stdout=subprocess.PIPE) as child:
        for line in child.stdout:
            print(line, end="", flush=True)
            if line.startswith("HOUSE_EDIT "):
                stage_name = line.split()[1]
                draft = source.with_suffix(".next")
                draft.write_text(pending.pop(stage_name))
                draft.replace(source)
        if child.wait():
            raise SystemExit(child.returncode)
    assert not pending, f"stages did not run: {list(pending)}"


if __name__ == "__main__":
    SHOTS.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "target") as tmp:
        run(Path(tmp))
