r"""Generate the public API inventory from rustdoc JSON. Run from ui/

    RUSTDOCFLAGS="-Z unstable-options --output-format json" \
      cargo +nightly doc --locked --no-deps -p craft_ui -p craft_planes
    python3 tools/api_inventory.py target/doc > API_INVENTORY.md

Items appear once at their shortest non-prelude path, with aliases.
Hidden items (`#[doc(hidden)]`) are left out.
"""
import collections, json, sys

SKIP_TRAITS = {'Clone', 'Copy', 'Debug', 'PartialEq', 'Eq', 'Hash', 'Default', 'StructuralPartialEq', 'Send', 'Sync',
               'Freeze', 'Unpin', 'UnwindSafe', 'RefUnwindSafe', 'PartialOrd', 'Ord'}

def hidden(it):
    return any('hidden' in str(a) for a in it.get('attrs', []))

def kind(it):
    return next(iter(it['inner']))

def load(path):
    with open(path) as source:
        d = json.load(source)
    idx = d['index']
    paths = collections.defaultdict(list)   # item id -> public paths
    reexports = []                           # (path, source) of items from other crates
    seen = set()

    def walk(mid, prefix):
        if (mid, prefix) in seen:
            return
        seen.add((mid, prefix))
        for iid in idx[str(mid)]['inner']['module']['items']:
            it = idx.get(str(iid))
            if not it or it.get('visibility') != 'public' or hidden(it):
                continue
            k = kind(it)
            if k == 'use':
                u = it['inner']['use']
                tgt = u.get('id')
                if tgt is not None and str(tgt) in idx:
                    t = idx[str(tgt)]
                    if kind(t) == 'module':
                        walk(tgt, prefix if u.get('is_glob') else prefix + u['name'] + '::')
                    elif not hidden(t):
                        paths[tgt].append(prefix + u['name'])
                else:
                    reexports.append((prefix + u['name'], u['source']))
            elif k == 'module':
                walk(iid, prefix + it['name'] + '::')
            else:
                paths[iid].append(prefix + it['name'])

    walk(d['root'], idx[str(d['root'])]['name'] + '::')
    return idx, paths, reexports

def members(idx, it):
    k = kind(it)
    inner = it['inner'][k]
    methods, constants, traits = set(), set(), set()
    for i in inner.get('impls', []):
        im = idx.get(str(i))
        if not im or hidden(im):
            continue
        imp = im['inner']['impl']
        if imp.get('is_synthetic') or imp.get('blanket_impl'):
            continue
        if imp.get('trait'):
            name = imp['trait']['path'].split('::')[-1]
            if name not in SKIP_TRAITS:
                traits.add(name)
        else:
            for mi in imp['items']:
                m = idx.get(str(mi))
                if m and m.get('visibility') == 'public' and not hidden(m):
                    if kind(m) == 'assoc_const':
                        constants.add(m['name'])
                    elif kind(m) == 'function':
                        methods.add(m['name'])
    return sorted(methods), sorted(constants), sorted(traits)

def describe(idx, it):
    k = kind(it)
    parts = []
    if k == 'enum':
        variants = [idx[str(v)]['name'] for v in it['inner']['enum']['variants']
                    if str(v) in idx and not hidden(idx[str(v)])]
        if variants:
            parts.append('variants ' + ', '.join(variants))
    if k == 'struct':
        st = it['inner']['struct']['kind']
        if isinstance(st, dict) and 'plain' in st:
            fields = [idx[str(f)]['name'] for f in st['plain']['fields']
                      if str(f) in idx and idx[str(f)].get('visibility') == 'public' and not hidden(idx[str(f)])]
            if fields:
                parts.append('fields ' + ', '.join(fields))
    if k in ('struct', 'enum'):
        methods, constants, traits = members(idx, it)
        if constants:
            parts.append('constants ' + ', '.join(constants))
        if methods:
            parts.append(f'methods ({len(methods)}) ' + ', '.join(methods))
        if traits:
            parts.append('implements ' + ', '.join(traits))
    if k == 'trait':
        items = [idx[str(x)]['name'] for x in it['inner']['trait']['items'] if str(x) in idx and not hidden(idx[str(x)])]
        if items:
            parts.append(f'items ({len(items)}) ' + ', '.join(items))
    if k == 'function':
        sig = it['inner']['function']['sig']
        parts.append('(' + ', '.join(p[0] for p in sig['inputs']) + ')')
    return ' · '.join(parts)

def module_of(path):
    return path.rsplit('::', 1)[0]

def main(doc_dir):
    out = ['# Craft UI and reactive API inventory', '',
           'Run `tools/api_inventory.py` on the rustdoc JSON for `craft_ui` and',
           '`craft_planes` to regenerate this file. The default UI features enable',
           '`std` in `craft_planes`. Each item appears at its shortest public path',
           'outside the prelude when available. Other paths are listed as aliases.',
           'Inherent methods shared across implementations are listed once by name.', '']
    for crate in ('craft_planes', 'craft_ui'):
        idx, paths, reexports = load(f'{doc_dir}/{crate}.json')
        by_module = collections.defaultdict(list)
        counts = collections.Counter()
        total_paths = duplicated = 0
        for iid, ps in paths.items():
            it = idx[str(iid)]
            # A prelude path is a second path by design: never the canonical one.
            ps = sorted(set(ps), key=lambda p: ('::prelude::' in p, p.count('::'), p))
            canon = ps[0]
            by_module[module_of(canon)].append((canon, ps[1:], it))
            counts[kind(it)] += 1
            total_paths += len(ps)
            duplicated += any('::prelude::' not in a for a in ps[1:])
        out.append(f'## `{crate}`')
        out.append('')
        out.append(' · '.join(f'{k} ({n})' for k, n in counts.most_common()))
        out.append('')
        out.append(f'{sum(counts.values())} items at {total_paths} paths. Of these, {duplicated} have multiple paths outside the prelude.')
        out.append('')
        for module in sorted(by_module):
            out.append(f'### `{module}`')
            out.append('')
            for canon, aliases, it in sorted(by_module[module], key=lambda x: (kind(x[2]), x[0])):
                line = f'- **{kind(it)}** `{canon.rsplit("::", 1)[1]}`'
                desc = describe(idx, it)
                if desc:
                    line += ' — ' + desc
                if aliases:
                    line += ' *(also ' + ', '.join(f'`{a}`' for a in aliases) + ')*'
                out.append(line)
            out.append('')
        if reexports:
            out.append(f'### Re-exported from other crates into `{crate}`')
            out.append('')
            for p, src in sorted(set(reexports)):
                out.append(f'- `{p}` = `{src}`')
            out.append('')
    print('\n'.join(out).rstrip())

if __name__ == '__main__':
    main(sys.argv[1])
