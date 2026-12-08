#!/usr/bin/env python3
"""Check a module of wasm32-unknown-unknown of the Worker class (call C1684).

  python3 -I scripts/check-wasm.py FILE --budget BYTES --export NAME [--allow MODULE]...
  python3 -I scripts/check-wasm.py --self-test

The rules (docs/design.md, section 7):

* The module imports nothing: the bindings to the platform are the shell of
  the Worker. An import of WASI (`wasi_snapshot_preview1`) or of the host is
  a fault. `--allow MODULE` admits the imports of one module, for a backend
  that a crate enables for wasm32 alone (the `wasm_js` backend of getrandom).
* The module exports NAME, so that a module that the linker emptied does
  not pass.
* The module has BYTES bytes or fewer.

The reader takes the binary format of WebAssembly 1.0 with no third-party
package. Exit 1 with one line for each fault, 2 when FILE cannot be read.
"""

import argparse
import sys
from pathlib import Path

MAGIC = b"\0asm\x01\0\0\0"
IMPORT, EXPORT = 2, 7
KINDS = {0: "func", 1: "table", 2: "memory", 3: "global", 4: "tag"}


class Malformed(Exception):
    pass


class Reader:
    def __init__(self, data: bytes):
        self.data, self.at = data, 0

    def byte(self) -> int:
        if self.at >= len(self.data):
            raise Malformed(f"the module ends at byte {self.at}")
        self.at += 1
        return self.data[self.at - 1]

    def uleb(self) -> int:
        value = shift = 0
        while True:
            b = self.byte()
            value |= (b & 0x7F) << shift
            if b < 0x80:
                return value
            shift += 7
            if shift > 63:
                raise Malformed(f"a number at byte {self.at} is too long")

    def take(self, n: int) -> bytes:
        if self.at + n > len(self.data):
            raise Malformed(f"the module ends at byte {len(self.data)}, before byte {self.at + n}")
        self.at += n
        return self.data[self.at - n:self.at]

    def name(self) -> str:
        return self.take(self.uleb()).decode("utf-8", errors="replace")

    def limits(self) -> None:
        flags = self.byte()
        self.uleb()
        if flags & 1:
            self.uleb()


def sections(data: bytes) -> dict[int, bytes]:
    """The payload of each known section, by its id."""
    if data[:8] != MAGIC:
        raise Malformed("no magic number of WebAssembly 1.0")
    r, found = Reader(data), {}
    r.at = 8
    while r.at < len(data):
        sid = r.byte()
        found[sid] = r.take(r.uleb())
    return found


def imports(payload: bytes) -> list[tuple[str, str, str]]:
    r, out = Reader(payload), []
    for _ in range(r.uleb()):
        module, field, kind = r.name(), r.name(), r.byte()
        if kind == 0:
            r.uleb()
        elif kind == 1:
            r.byte()
            r.limits()
        elif kind == 2:
            r.limits()
        elif kind == 3:
            r.byte()
            r.byte()
        elif kind == 4:
            r.byte()
            r.uleb()
        else:
            raise Malformed(f"an import of an unknown kind {kind}")
        out.append((module, field, KINDS[kind]))
    return out


def exports(payload: bytes) -> list[str]:
    r, out = Reader(payload), []
    for _ in range(r.uleb()):
        name = r.name()
        r.byte()
        r.uleb()
        out.append(name)
    return out


def check(label: str, data: bytes, budget: int, export: str, allow: list[str]) -> list[str]:
    try:
        found = sections(data)
        have_imports = imports(found.get(IMPORT, b"\0"))
        have_exports = exports(found.get(EXPORT, b"\0"))
    except Malformed as e:
        return [f"{label}: not a module: {e}"]
    faults = [f"{label}: imports {kind} {module}.{field}" for module, field, kind in have_imports if module not in allow]
    if export not in have_exports:
        faults.append(f"{label}: does not export {export}")
    if len(data) > budget:
        faults.append(f"{label}: {len(data)} bytes, over the budget of {budget} bytes")
    return faults


def leb(n: int) -> bytes:
    out = bytearray()
    while True:
        b, n = n & 0x7F, n >> 7
        out.append(b | (0x80 if n else 0))
        if not n:
            return bytes(out)


def vec_name(s: str) -> bytes:
    return leb(len(s)) + s.encode()


def module(imported: list[tuple[str, str]], exported: list[str], pad: int = 0) -> bytes:
    """A module with one type, a function import for each pair, and a
    memory export for each name (an export needs no code)."""
    out = bytearray(MAGIC)
    out += b"\x01" + leb(4) + b"\x01\x60\x00\x00"
    if imported:
        body = leb(len(imported)) + b"".join(vec_name(m) + vec_name(f) + b"\x00\x00" for m, f in imported)
        out += b"\x02" + leb(len(body)) + body
    out += b"\x05\x03\x01\x00\x01"
    if exported:
        body = leb(len(exported)) + b"".join(vec_name(n) + b"\x02\x00" for n in exported)
        out += b"\x07" + leb(len(body)) + body
    if pad:
        body = vec_name("pad") + bytes(pad)
        out += b"\x00" + leb(len(body)) + body
    return bytes(out)


def self_test() -> int:
    cases = [
        ("clean", module([], ["probe_x"]), [], ""),
        ("wasi", module([("wasi_snapshot_preview1", "clock_time_get")], ["probe_x"]), [],
         "imports func wasi_snapshot_preview1.clock_time_get"),
        ("host", module([("host", "host_now_ms")], ["probe_x"]), [], "imports func host.host_now_ms"),
        ("allowed", module([("__wbindgen_placeholder__", "__wbg_x")], ["probe_x"]), ["__wbindgen_placeholder__"], ""),
        ("no export", module([], ["other"]), [], "does not export probe_x"),
        ("over", module([], ["probe_x"], pad=300), [], "over the budget of 256 bytes"),
        ("magic", b"\0elf\x01\0\0\0", [], "no magic number"),
        ("cut", module([("host", "f")], ["probe_x"])[:-3], [], "the module ends"),
    ]
    bad = 0
    for label, data, allow, want in cases:
        faults = check(label, data, 256, "probe_x", allow)
        ok = not faults if not want else any(want in f for f in faults)
        if not ok:
            bad += 1
            print(f"check-wasm self-test: {label}: want {want or 'no fault'}, got {faults}")
    print(f"check-wasm self-test: {len(cases)} cases, {bad} failed")
    return 1 if bad else 0


def main(argv: list[str]) -> int:
    p = argparse.ArgumentParser(prog="check-wasm.py", description="Check a module of the Worker class.")
    p.add_argument("file", nargs="?")
    p.add_argument("--budget", type=int)
    p.add_argument("--export")
    p.add_argument("--allow", action="append", default=[])
    p.add_argument("--self-test", action="store_true")
    a = p.parse_args(argv)
    if a.self_test:
        return self_test()
    if not a.file or a.budget is None or not a.export:
        p.error("FILE, --budget and --export are necessary")
    try:
        data = Path(a.file).read_bytes()
    except OSError as e:
        print(f"check-wasm: {e}", file=sys.stderr)
        return 2
    faults = check(a.file, data, a.budget, a.export, a.allow)
    for fault in faults:
        print(fault)
    if faults:
        return 1
    print(f"check-wasm: {a.file}: {len(data)} bytes (budget {a.budget}), no import, exports {a.export}: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
