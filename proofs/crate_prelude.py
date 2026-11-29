"""The crate-root items that extracted kernels need: `src/lib.rs`'s `cpu_has!`
macro and `float` module, compiled as the default `std` build compiles them
(pass `STD` to rustc). Kernels put `prelude()` first, before their modules."""
from pathlib import Path

LIB = Path(__file__).resolve().parents[1] / 'src/lib.rs'
STD = ['--cfg', 'feature="std"']


def item(source, start, end='\n}\n'):
    begin = source.index(start)
    return source[begin:source.index(end, begin) + len(end)]


def prelude():
    lib = LIB.read_text()
    return ('#[cfg(target_arch = "x86_64")]\n' + item(lib, 'macro_rules! cpu_has {')
            + '#[allow(dead_code)]\n' + item(lib, 'pub(crate) mod float {'))
