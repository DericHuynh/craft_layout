"""Check that the layout floats' `min` lowers to LLVM's `minnum`.

The finisher caps a corner-avoiding node's Final at its declared bound with
`FloatBounds::min` (`sizing_finish::capped_extent`). The verified model
leaves `minimum` uninterpreted, so the cap's meaning, a result no larger
than the bound, rests on the native operation: this checks that each
`RustFloat::min` the finisher can use compiles to exactly one
`llvm.minnum.f32` or `llvm.minimumnum.f32` (IEEE 754-2019 minimumNumber) of
its two arguments, possibly with fast-math flags such as `nsz` (which only
lets it pick either zero). Either result is never greater than an operand
that is not a NaN, and the declared bound is finite or +inf.
"""

from argparse import ArgumentParser
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1] / "src"
SOURCES = [("placement_geometry.rs", "left", "right"), ("fill_compaction.rs", "a", "b")]
VALUE = r"%[\w.]+"


def extracted_source():
    functions = []
    for index, (file, left, right) in enumerate(SOURCES):
        source = (ROOT / file).read_text()
        method = re.search(rf"^    fn min\({left}: f32, {right}: f32\) -> f32 \{{ ([^\n]*) \}}$", source, re.M)
        if method is None:
            raise ValueError(f"cannot read RustFloat::min from {file}")
        functions.append(f"#[unsafe(no_mangle)]\npub fn layout_min_{index}({left}: f32, {right}: f32) -> f32 {{ {method[1]} }}")
    return "#![no_std]\n" + "\n".join(functions) + "\n"


def compile_ir(directory, target):
    path = directory / "native.rs"
    output = directory / "native.ll"
    path.write_text(extracted_source())
    command = ["rustc", "--edition=2024", "--crate-type=lib", "--emit=llvm-ir", "-Copt-level=3", "-Cpanic=unwind"]
    if target is not None:
        command.extend(["--target", target])
    subprocess.run(command + [str(path), "-o", str(output)], check=True)
    return output.read_text()


def check_minnum(ir, name):
    # Identical functions may be merged into an alias of the first.
    alias = re.search(rf"^@{name} = [^\n]*alias float \(float, float\), ptr @(\w+)$", ir, re.M)
    if alias is not None:
        return check_minnum(ir, alias[1])
    function = re.search(
        rf"^define [^\n]*? @{name}\(float [^\n]*?({VALUE}), float [^\n]*?({VALUE})\)[^\n]*\{{\n(.*?)^\}}", ir, re.M | re.S)
    if function is None:
        raise ValueError(f"missing LLVM definition for {name}")
    left, right, body = function.groups()
    expected = (rf"start:\s+({VALUE}) = (?:tail )?call (?:[a-z]+ )*float @llvm\.(?:minnum|minimumnum)\.f32\(float {re.escape(left)}, float {re.escape(right)}\)"
                rf"\s+ret float \1")
    if re.fullmatch(expected, body.strip()) is None:
        raise ValueError(f"{name} is not one minimum-number of its arguments:\n{body}")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--target")
    args = parser.parse_args()
    with TemporaryDirectory() as directory:
        ir = compile_ir(Path(directory), args.target)
    for index in range(len(SOURCES)):
        check_minnum(ir, f"layout_min_{index}")
    print(f"Both layout float mins lower to one LLVM minimum-number for {args.target or 'host'}")


if __name__ == "__main__":
    main()
