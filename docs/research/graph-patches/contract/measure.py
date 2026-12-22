"""Linux compile boundary probe. No process is live-patched here."""

import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
SOURCE = (HERE / "rule.rs").read_text()
OPEN = SOURCE.replace("(done & present)", "(!done & present)")
assert OPEN != SOURCE
MANIFEST = """[package]
name = "craft_tasks_contract"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]
path = "rule.rs"
"""


def run(base):
    env = dict(os.environ, CARGO_TARGET_DIR=str(base / "target"), CARGO_INCREMENTAL="1",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_DEV_OPT_LEVEL="0",
               CARGO_PROFILE_DEV_CODEGEN_UNITS="256", RUSTFLAGS="-Dwarnings")
    for name in ("CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        env.pop(name, None)

    def command(*args):
        subprocess.run(args, cwd=base, env=env, check=True)

    command("rustc", "-vV")
    command("cargo", "--version")
    (base / "Cargo.toml").write_text(MANIFEST)
    source = base / "rule.rs"
    source.write_text(SOURCE)
    command("cargo", "generate-lockfile", "--offline")
    debug = base / "target/debug"
    lib = debug / "libcraft_tasks_contract.so"
    samples = []
    print("pass,variant,build_ms,library_bytes")
    for i in range(31):
        source.write_text(OPEN if i % 2 else SOURCE)
        start = time.perf_counter_ns()
        command("cargo", "build", "--offline", "--locked", "--quiet")
        ms = (time.perf_counter_ns() - start) / 1e6
        print(f"{i},{'open' if i % 2 else 'done'},{ms:.3f},{lib.stat().st_size}")
        if i == 0:
            command("cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                    str(HERE / "consumer.c"), "-L", str(debug),
                    "-lcraft_tasks_contract", "-Wl,-rpath,$ORIGIN/target/debug",
                    "-o", "consumer")
        else:
            samples.append(ms)
        command("./consumer", str(i % 2))

    p95 = sorted(samples)[math.ceil(0.95 * len(samples)) - 1]
    print(f"warm n={len(samples)} median_ms={statistics.median(samples):.3f} p95_ms={p95:.3f}")
    print("C ABI and scalar oracle passed in all 31 fresh processes")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="craft-compile-") as temp:
        run(Path(temp))
