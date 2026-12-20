"""List every panic and abort site in craft_ui's wasm build.

Builds craft_ui as shipped (no_std, wasm32, release) with layout's audit
flags (`-C panic=abort -C overflow-checks=on`), emits its LLVM IR, and lists
each function whose body calls a panicking or aborting routine of `core`
or `alloc`: explicit panics, `unwrap`/`expect` failures, bounds and slice
checks, overflow checks, `RefCell` borrow failures and allocation failure.
Generic code from other crates instantiated in craft_ui is listed too; code
compiled in other crates is not (it is covered by its own premises).

`--check` compares the list with `panic_audit.allow`, the sites attributed
to a premise or a deliberate contract (see `proofs/README.md`), and fails on
any site not there. `--write` replaces the allow list with the current
sites.

    python3 ui/proofs/panic_audit.py [--check | --write]
"""

from collections import defaultdict
from pathlib import Path
import os
import re
import subprocess
import sys

UI = Path(__file__).resolve().parents[1]
ALLOW = Path(__file__).with_name('panic_audit.allow')
TARGET = UI / 'target' / 'panic-audit'

# Panic and abort routines, by demangled name.
SINKS = [
    ('panic', r'^core::panicking::panic(_fmt|_nounwind|_const\w*|_display|_str\w*)?$'),
    ('panic', r'^core::panicking::panic_explicit$'),
    ('panic', r'^std::panicking::'),
    ('bounds', r'^core::panicking::panic_bounds_check$'),
    ('bounds', r'^core::slice::index::'),
    ('bounds', r'^core::str::slice_error_fail'),
    ('overflow', r'^core::panicking::panic_const::panic_const_(add|sub|mul|neg|shl|shr|div|rem)'),
    ('unwrap', r'^core::option::(unwrap_failed|expect_failed)$'),
    ('unwrap', r'^core::result::unwrap_failed$'),
    ('borrow', r'^core::cell::panic_already_(mutably_)?borrowed$'),
    ('alloc', r'^alloc::(alloc::handle_alloc_error|raw_vec::handle_error|raw_vec::capacity_overflow)'),
    ('abort', r'^(core::intrinsics::abort|llvm\.trap|abort)$'),
    ('unreachable', r'^core::panicking::panic_cannot_unwind$'),
]


def build():
    env = dict(os.environ, CARGO_TARGET_DIR=str(TARGET))
    flags = ['-C', 'panic=abort', '-C', 'overflow-checks=on', '-C', 'codegen-units=1', '--emit=llvm-ir']
    subprocess.run(['cargo', 'rustc', '--offline', '--release', '--lib', '--no-default-features',
                    '--target', 'wasm32-unknown-unknown', '--', *flags], cwd=UI, env=env, check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    irs = sorted((TARGET / 'wasm32-unknown-unknown' / 'release').rglob('craft_ui-*.ll'), key=lambda p: p.stat().st_mtime)
    if not irs:
        raise RuntimeError('no LLVM IR for craft_ui')
    return irs[-1].read_text()


def demangle(names):
    out = subprocess.run(['llvm-cxxfilt'], input='\n'.join(names), capture_output=True, text=True, check=True).stdout
    return dict(zip(names, out.splitlines()))


def strip_hash(name):
    return re.sub(r'::h[0-9a-f]{16}$', '', name)


def sites(ir):
    functions = re.findall(r'^define [^\n]*?@("?[\w.$]+"?)\([^\n]*\{\n(.*?)^\}', ir, re.M | re.S)
    names = set()
    calls = []
    for name, body in functions:
        name = name.strip('"')
        callees = re.findall(r'\bcall [^\n]*?@("?[\w.$]+"?)\(', body)
        callees = [c.strip('"') for c in callees]
        names.add(name)
        names.update(callees)
        calls.append((name, callees))
    readable = demangle(sorted(names))
    result = defaultdict(lambda: defaultdict(int))
    for name, callees in calls:
        for callee in callees:
            sink = strip_hash(readable.get(callee, callee))
            for kind, pattern in SINKS:
                if re.search(pattern, sink):
                    result[strip_hash(readable.get(name, name))][kind] += 1
                    break
    return result


def render(result):
    lines = []
    for function in sorted(result):
        kinds = ', '.join(f'{kind} {count}' for kind, count in sorted(result[function].items()))
        lines.append(f'{function}\t{kinds}')
    return lines


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else ''
    result = sites(build())
    lines = render(result)
    totals = defaultdict(int)
    for kinds in result.values():
        for kind, count in kinds.items():
            totals[kind] += count
    if mode == '--write':
        ALLOW.write_text('\n'.join(lines) + '\n')
        print(f'wrote {len(lines)} functions to {ALLOW.name}')
        return
    if mode == '--check':
        allowed = {line.split('\t')[0] for line in ALLOW.read_text().splitlines() if line and not line.startswith('#')}
        new = [line for line in lines if line.split('\t')[0] not in allowed]
        for line in new:
            print(f'new panic site: {line}')
        if new:
            sys.exit(1)
        print(f'{len(lines)} functions with panic sites, all in {ALLOW.name}')
        return
    for line in lines:
        print(line)
    print(f'\n{len(lines)} functions; ' + ', '.join(f'{kind} {count}' for kind, count in sorted(totals.items())))


if __name__ == '__main__':
    main()
