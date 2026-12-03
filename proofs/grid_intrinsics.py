"""Check native grid bit counts.

The width normalization, packed Start edges and fast Start recipe checks
examined `f32` lowering; layout lengths are integer units now
(`src/units.rs`, verified in Verus), so only the bit counts remain native."""

from pathlib import Path
import re
import subprocess
import tempfile
from textwrap import dedent
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
from crate_prelude import STD, prelude


SOURCE = Path(__file__).resolve().parents[1] / 'src/grid_words.rs'
STATE = SOURCE.with_name('grid_state.rs')
INTRINSICS = {'leading': 'ctlz', 'trailing': 'cttz'}


def compile_primitives(directory):
    wrappers = [prelude(),
                f'#[path = r"{SOURCE}"] mod words;',
                'use words::{IntrinsicZeroCounts, ZeroCounts};']
    for name in INTRINSICS:
        wrappers.append(f'#[unsafe(no_mangle)] pub fn grid_{name}(word: u64) -> u32 '
                        f'{{ IntrinsicZeroCounts::{name}(word) }}')
    (directory / 'kernel.rs').write_text('\n'.join(wrappers))
    subprocess.run(['rustc', '--edition=2024', '--crate-type=lib', '--emit=llvm-ir',
                    '-Copt-level=3', '-Coverflow-checks=on', '-Cpanic=unwind', *STD,
                    '-Adead_code', 'kernel.rs', '-o', 'kernel.ll'], cwd=directory, check=True)
    return (directory / 'kernel.ll').read_text()


def check_lowering(ir, name, intrinsic):
    function = re.search(rf'^define [^\n]*i32 @grid_{name}\(i64 (?:noundef )?%word\)'
                         r'[^\n]*#(\d+)[^\n]*\{\n(.*?)^\}', ir, re.M | re.S)
    if function is None:
        raise ValueError(f'missing definition for {name}')
    attributes = re.search(rf'^attributes #{function[1]} = \{{[^\n]*\bnounwind\b', ir, re.M)
    if attributes is None:
        raise ValueError(f'{name} lacks nounwind')

    # LLVM's i1 false makes the zero-input result the input width. The
    # intrinsic returns a count in 0..=64, so trunc to i32 preserves it.
    operation = (rf'start:\s+(%[\w.]+) = (?:tail )?call (?:range\(i64 0, 65\) )?'
                 rf'i64 @llvm\.{intrinsic}\.i64\(i64 %word, i1 false\)\s+'
                 r'(%[\w.]+) = trunc (?:(?:nuw|nsw) )*i64 \1 to i32\s+'
                 r'ret i32 \2')
    if re.fullmatch(operation, function[2].strip()) is None:
        raise ValueError(f'unexpected lowering for {name}:\n{function[2]}')
    print(f'grid {name} zero count verified')


def main():
    with tempfile.TemporaryDirectory() as tmp:
        ir = compile_primitives(Path(tmp))
    for name, intrinsic in INTRINSICS.items():
        check_lowering(ir, name, intrinsic)


if __name__ == '__main__':
    main()
