#!/usr/bin/env python3
"""Replay source edits against Craft syntax and a versioned Rust LSP session."""
import argparse
import json
import math
import os
import re
from pathlib import Path
from queue import Empty, Queue
from statistics import median
import subprocess
from threading import Thread
from time import monotonic, perf_counter_ns, sleep

TIMEOUT = 90
UNDO = 48
SIZES = {"small": 128, "large": 480}


def make_fixture(root, size):
    # A dependency-free Cargo project. Each module includes the shipping
    # easing source and a probe whose unresolved call diagnoses a version.
    source = (Path(__file__).resolve().parents[4] / "ui/src/tween.rs").read_text()
    root.mkdir(parents=True, exist_ok=True)
    (root / "Cargo.toml").write_text(
        '[package]\nname = "ide_replay"\nversion = "0.0.0"\nedition = "2024"\n'
        '[lib]\npath = "lib.rs"\n'
    )
    path = root / "lib.rs"
    with path.open("w", encoding="utf-8") as out:
        for index in range(SIZES[size]):
            out.write(f"pub mod sample_{index:04} {{\n")
            out.write(source)
            out.write(f"\npub fn probe_{index:04}() -> u32 {{ progress(1, 2) /* probe_{index:04} */ }}\n}}\n")
    return path


class LspError(RuntimeError):
    def __init__(self, method, data):
        super().__init__(f"{method}: {data}")
        self.code = data["code"]


class LanguageServer:
    def __init__(self, command, root, stderr):
        self.proc = subprocess.Popen(
            command, cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr
        )
        self.messages = Queue()
        self.id = 0
        Thread(target=self.read, daemon=True).start()

    def read(self):
        stream = self.proc.stdout
        try:
            while line := stream.readline():
                headers = {}
                while line.strip():
                    key, _, value = line.partition(b":")
                    headers[key.lower()] = value.strip()
                    line = stream.readline()
                size = int(headers[b"content-length"])
                message = json.loads(stream.read(size))
                self.messages.put((perf_counter_ns(), message))
        finally:
            self.messages.put((perf_counter_ns(), None))

    def send(self, **message):
        body = json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False).encode()
        self.proc.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        self.proc.stdin.flush()

    def next(self, timeout=TIMEOUT):
        try:
            when, message = self.messages.get(timeout=timeout)
        except Empty as error:
            raise TimeoutError("No response from rust-analyzer") from error
        if message is None:
            raise RuntimeError(f"rust-analyzer disconnected, status {self.proc.poll()}")
        if "method" in message and "id" in message:
            if message["method"] == "workspace/configuration":
                result = [None for _ in message["params"]["items"]]
            else:
                result = None
            self.send(id=message["id"], result=result)
        return when, message

    def notify(self, method, **params):
        self.send(method=method, params=params)

    def request(self, method, **params):
        self.id += 1
        if params:
            self.send(id=self.id, method=method, params=params)
        else:
            self.send(id=self.id, method=method)
        while True:
            when, message = self.next()
            if message.get("id") == self.id and "method" not in message:
                if "error" in message:
                    raise LspError(method, message["error"])
                return when, message.get("result")

    def open(self, path, original):
        _, init = self.request(
            "initialize", processId=os.getpid(), rootUri=path.parent.as_uri(),
            capabilities={"general": {"positionEncodings": ["utf-16"]},
                          "textDocument": {"diagnostic": {"dynamicRegistration": False}}},
            initializationOptions={"checkOnSave": False, "cargo": {"buildScripts": {"enable": False}},
                                   "diagnostics": {"experimental": {"enable": True}, "disabled": ["inactive_code"]},
                                   "numThreads": 1, "cachePriming": {"enable": False}},
        )
        assert init["capabilities"].get("positionEncoding", "utf-16") == "utf-16"
        self.notify("initialized")
        self.notify("textDocument/didOpen", textDocument={
            "uri": path.as_uri(), "languageId": "rust", "version": 1, "text": original,
        })
        return init.get("serverInfo")

    def change(self, uri, version, change):
        self.notify("textDocument/didChange",
                    textDocument={"uri": uri, "version": version}, contentChanges=[change])

    def diagnostic(self, uri, expected, warmup):
        deadline = monotonic() + TIMEOUT
        while True:
            try:
                when, report = self.request("textDocument/diagnostic", textDocument={"uri": uri})
            except LspError as error:
                if error.code not in {-32801, -32802} or monotonic() > deadline:
                    raise
                continue
            diagnosed = {
                int(name)
                for item in report["items"]
                if item.get("code") == "unresolved-macro-call"
                for name in re.findall(r"missing_probe_(\d{4})", item["message"])
            }
            if diagnosed == expected:
                return when
            if not warmup or monotonic() > deadline:
                raise RuntimeError(f"LSP diagnosed {diagnosed}, expected {expected}")
            sleep(0.1)

    def shutdown(self):
        self.request("shutdown")
        self.send(method="exit")
        assert self.proc.wait(timeout=10) == 0


def command_for(cpu, path, *args):
    return ["taskset", "-c", str(cpu), str(path), *map(str, args)]


def peak_kib(pid):
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmHWM:"):
            return int(line.split()[1])
    raise RuntimeError(f"No high-water mark for {pid}")


def patch_offset(text, index):
    label = f"pub fn probe_{index:04}() -> u32 {{ ".encode()
    start = text.index(label) + len(label)
    end = text.index(f" /* probe_{index:04} */".encode(), start)
    return start, end


def verify_position(text, offset):
    line = text.count(b"\n", 0, offset)
    start = text.rfind(b"\n", 0, offset) + 1
    units = len(text[start:offset].decode().encode("utf-16-le")) // 2
    return {"line": line, "character": units}


def replay(args, path, backend, steps, name):
    original = path.read_bytes()
    with (args.output / f"{name}-server.log").open("wb") as log:
        lsp = LanguageServer(command_for(args.server_cpu, args.server), path.parent, log)
        worker = subprocess.Popen(
            command_for(args.editor_cpu, args.editor, backend, path),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )

        def receive():
            line = worker.stdout.readline()
            if not line:
                raise RuntimeError(f"editor disconnected, status {worker.poll()}")
            return json.loads(line)

        def send(command):
            worker.stdin.write(json.dumps(command, ensure_ascii=False) + "\n")
            worker.stdin.flush()

        try:
            server = lsp.open(path, original.decode())
            assert receive()["ready"]
            uri = path.as_uri()
            model = original
            edits = []
            expected = set()
            results = []
            # Traverse distant regions with a deterministic permutation.
            indices = [(17 + step * 61) % SIZES[args.size] for step in range(steps + 1)]
            for step, index in enumerate(indices + indices[-min(UNDO, steps):][::-1]):
                undo = step >= len(indices)
                if undo:
                    low, high, after, before = edits.pop()
                    start, end, replacement = low, high, before.decode()
                    assert model[low:high] == after
                    expected.remove(index)
                    command = {"undo": True}
                else:
                    start, end = patch_offset(model, index)
                    # Include Unicode before the error for LSP column
                    # checking and occasional multiline pastes.
                    padding = "/* café 🦀 */ "
                    if step % 12 == 11:
                        padding += "/*\n" + "    large pasted Rust comment 🦀\n" * 200 + "*/ "
                    replacement = f"{padding}missing_probe_{index:04}!()"
                    expected.add(index)
                    inserted = replacement.encode()
                    edits.append((start, start + len(inserted), inserted, model[start:end]))
                    command = {"start": start, "end": end, "text": replacement}
                positions = {key: verify_position(model, offset)
                             for key, offset in [("start", start), ("end", end)]}
                model = model[:start] + replacement.encode() + model[end:]
                version = step + 2
                # The first edit warms project analysis. Require its real
                # diagnostic before timing the next version.
                started = perf_counter_ns()
                send(command)
                change = receive()
                event = change["change"]
                assert event["range"] == positions and event["text"] == replacement
                lsp.change(uri, version, event)
                when = lsp.diagnostic(uri, expected, warmup=step == 0)
                highlight = receive()
                if step > 0:
                    results.append({
                        "phase": "undo" if undo else "edit", "version": version,
                        "diagnostics_ms": (when - started) / 1e6,
                        "lsp_ready_us": change["lsp_ready_us"], **highlight,
                    })
            oracle = args.output / f"{name}-final.rs"
            send({"finish": str(oracle)})
            memory = receive()
            assert worker.wait(timeout=TIMEOUT) == 0
            assert oracle.read_bytes() == model
            oracle.unlink()
            memory["server_peak_kib"] = peak_kib(lsp.proc.pid)
            lsp.shutdown()
            return {"backend": backend, "server": server, "source_bytes": len(original),
                    **memory, "samples": results}
        finally:
            for process in (worker, lsp.proc):
                if process.poll() is None:
                    process.kill()
                process.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--size", choices=SIZES, required=True)
    parser.add_argument("--steps", type=int, default=80)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--resume", action="store_true")
    parser.add_argument("--editor-cpu", type=int, default=3)
    parser.add_argument("--server-cpu", type=int, default=4)
    args = parser.parse_args()
    if args.rounds < 1 or not 1 <= args.steps < SIZES[args.size]:
        parser.error("choose at least one round and fewer edits than fixture modules")
    args.editor = args.editor.resolve()
    args.server = args.server.resolve()
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    path = make_fixture(args.output / args.size, args.size)
    all_runs = []
    for index in range(args.rounds):
        order = ["pieces", "rope"] if index % 2 else ["rope", "pieces"]
        runs = {}
        for backend in order:
            name = f"{args.size}-{backend}-{index}"
            output = args.output / f"{name}.json"
            if args.resume and output.is_file():
                result = json.loads(output.read_text())
                assert result["source_bytes"] == path.stat().st_size
                assert len(result["samples"]) == args.steps + min(UNDO, args.steps)
            else:
                print(f"Running {name}", flush=True)
                result = replay(args, path, backend, args.steps, name)
                output.write_text(json.dumps(result, indent=2) + "\n")
            runs[backend] = result
            all_runs.append(result)
        assert [x["signature"] for x in runs["rope"]["samples"]] == [
            x["signature"] for x in runs["pieces"]["samples"]
        ], "backends produced different highlight spans"

    def p95(values):
        values = sorted(values)
        return values[math.ceil(len(values) * 0.95) - 1]

    for backend in ("rope", "pieces"):
        runs = [run for run in all_runs if run["backend"] == backend]
        for phase in ("edit", "undo"):
            samples = [row for run in runs for row in run["samples"] if row["phase"] == phase]
            highlight = p95([item["highlights_us"] / 1000 for item in samples])
            diagnostics = p95([item["diagnostics_ms"] for item in samples])
            dispatch = p95([item["lsp_ready_us"] for item in samples])
            print(f"{args.size} {backend} {phase} {len(samples)} samples "
                  f"highlights={highlight:.3f} ms diagnostics={diagnostics:.3f} ms "
                  f"change-ready={dispatch:.3f} µs")
        print(f"{args.size} {backend} median peak RSS over {len(runs)} runs "
              f"editor={median([r['peak_kib'] for r in runs])/1024:.2f} MiB "
              f"server={median([r['server_peak_kib'] for r in runs])/1024:.2f} MiB")


if __name__ == "__main__":
    main()
