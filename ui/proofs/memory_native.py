"""Check the LLVM lowering of craft_ui's `RustVec` (`ui/src/memory.rs`), the
implementation outside Verus of the `VecMemory` contracts the verified
modules use. `empty`, `take_last` and `cut` make no call. `replace`, under
its precondition (`index < len`), keeps no bounds-check panic. `append`
calls nothing but the vector's growth routine, and `extend` nothing but
its reserve routine (and a copy): those calls are where the allocation
premise applies.
"""

from pathlib import Path
import re
import subprocess
import tempfile

SOURCE = Path(__file__).resolve().parents[1] / 'src/memory.rs'
WRAPPERS = '''
use memory::{RustVec, VecMemory};

#[unsafe(no_mangle)]
pub fn ui_empty() -> Vec<[i32; 4]> { RustVec::empty() }

#[unsafe(no_mangle)]
pub fn ui_replace(items: &mut Vec<[i32; 4]>, index: usize, item: [i32; 4]) {
    // The contract's precondition.
    if index < items.len() { RustVec::replace(items, index, item); }
}

#[unsafe(no_mangle)]
pub fn ui_append(items: &mut Vec<[i32; 4]>, item: [i32; 4]) { RustVec::append(items, item); }

#[unsafe(no_mangle)]
pub fn ui_extend(items: &mut Vec<u32>, more: &[u32]) { RustVec::extend(items, more); }

#[unsafe(no_mangle)]
pub fn ui_take_last(items: &mut Vec<[i32; 4]>) -> Option<[i32; 4]> { RustVec::take_last(items) }

#[unsafe(no_mangle)]
pub fn ui_cut(items: &mut Vec<[i32; 4]>, len: usize) {
    // The contract's precondition.
    if len <= items.len() { RustVec::cut(items, len); }
}
'''
TRIVIAL = r'@llvm\.(?:assume|experimental\.noalias\.scope\.decl|mem(?:cpy|set)\.[\w.]+|lifetime\.[\w.]+)\('
GROWTH = r'@[\w$.]*raw_vec[\w$.]*grow_one[\w$.]*\('
RESERVE = r'@[\w$.]*raw_vec[\w$.]*reserve[\w$.]*\('


def body(ir, name):
    match = re.search(rf'^define [^\n]* @{name}\([^\n]*\{{\n(.*?)^\}}', ir, re.M | re.S)
    if not match:
        raise RuntimeError(f'missing definition for {name}')
    return [line.split(';', 1)[0] for line in match[1].splitlines()]


def main():
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        (work / 'kernel.rs').write_text(f'extern crate alloc;\n#[path = r"{SOURCE}"] mod memory;\n' + WRAPPERS)
        subprocess.run(['rustc', '--edition=2024', '--crate-type=lib', '-Adead_code', '--emit=llvm-ir',
                        '-Copt-level=3', '-Coverflow-checks=yes', '-Cpanic=unwind', 'kernel.rs', '-o', 'memory.ll'],
                       cwd=work, check=True)
        ir = (work / 'memory.ll').read_text()
    for name, allowed in [('ui_empty', None), ('ui_replace', None), ('ui_take_last', None), ('ui_cut', None), ('ui_append', GROWTH), ('ui_extend', RESERVE)]:
        grew = False
        for instruction in body(ir, name):
            if re.search(r'\b(invoke|callbr|unreachable|resume)\b', instruction):
                raise RuntimeError(f'{name} has an unexpected control transfer: {instruction}')
            if re.search(r'\bcall\b', instruction) and not re.search(TRIVIAL, instruction):
                if allowed and re.search(allowed, instruction):
                    grew = True
                    continue
                raise RuntimeError(f'{name} has an unexpected call: {instruction}')
        if allowed and not grew:
            raise RuntimeError(f'{name} no longer calls the growth routine; update the check')
        print(f'{name} verified')


if __name__ == '__main__':
    main()
