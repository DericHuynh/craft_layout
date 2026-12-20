"""Asks rust-analyzer for a rename over stdio and prints the edits it would
make, without applying them: how ui/docs/design/REDESIGN.md 3.10 checks that renaming a
message variant or field reaches every translation file.
Usage: lsp_rename.py CRATE_ROOT FILE LINE COL NEWNAME (0-based line and column)."""
import json, os, subprocess, sys, time, pathlib
root, file, line, col, new = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
p = subprocess.Popen(['rust-analyzer'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
mid = 0
def send(method, params, notify=False):
    global mid
    msg = {'jsonrpc': '2.0', 'method': method, 'params': params}
    if not notify:
        mid += 1; msg['id'] = mid
    body = json.dumps(msg).encode()
    p.stdin.write(b'Content-Length: %d\r\n\r\n' % len(body) + body); p.stdin.flush()
    return None if notify else mid
def read():
    headers = {}
    while True:
        l = p.stdout.readline().decode().strip()
        if not l: break
        k, v = l.split(': ', 1); headers[k] = v
    return json.loads(p.stdout.read(int(headers['Content-Length'])))
def wait(i):
    while True:
        m = read()
        if m.get('id') == i and 'method' not in m: return m
        if m.get('method') == 'workspace/configuration':
            body = json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': [None] * len(m['params']['items'])}).encode()
            p.stdin.write(b'Content-Length: %d\r\n\r\n' % len(body) + body); p.stdin.flush()
        elif 'id' in m and 'method' in m:
            body = json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': None}).encode()
            p.stdin.write(b'Content-Length: %d\r\n\r\n' % len(body) + body); p.stdin.flush()
uri = pathlib.Path(root).resolve().as_uri()
wait(send('initialize', {'processId': os.getpid(), 'rootUri': uri, 'capabilities': {'workspace': {'workspaceEdit': {'documentChanges': True}}, 'window': {'workDoneProgress': True}}}))
send('initialized', {}, notify=True)
furi = pathlib.Path(file).resolve().as_uri()
send('textDocument/didOpen', {'textDocument': {'uri': furi, 'languageId': 'rust', 'version': 1, 'text': open(file).read()}}, notify=True)
# Wait for indexing: retry until the rename answers with edits.
for attempt in range(60):
    r = wait(send('textDocument/rename', {'textDocument': {'uri': furi}, 'position': {'line': line, 'character': col}, 'newName': new}))
    res = r.get('result')
    if res: break
    time.sleep(1)
edits = []
for dc in (res or {}).get('documentChanges', []):
    for e in dc.get('edits', []):
        edits.append((pathlib.Path(dc['textDocument']['uri'][7:]).name, e['range']['start']['line'] + 1, e['range']['start']['character'] + 1, e['newText']))
for f, l, c, t in sorted(edits): print(f'{f}:{l}:{c} -> {t!r}')
if not res: print('no result:', r)
p.kill()
