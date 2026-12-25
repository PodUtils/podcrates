#!/usr/bin/env python3
"""Compare podportal (crates/pod-portal) with dbrelay ws-serve on one host.

  python3 -I scripts/portal-compare.py --podportal EXE --dbrelay EXE
      [--seconds 60] [--volume MIB] [--json]

Linux only. Both programs run at the same time on the loopback in front of
one target, and each one is idle while the other is measured. A round
measures both, and the order changes with each round, until --seconds
passed (three rounds at least):

* the latency of a one-byte echo: p50 and p95 of ECHOES round trips;
* the throughput from the client to the target and back to the client, of
  --volume MiB in messages of 256 KiB, ended by one byte of the target;
* the CPU time of the program for each GiB, and its largest memory (VmHWM).

The client is this process and the target is a child. The table gives the
median of the rounds. The token is made for the run. Exit 0 with a table,
2 when a program does not start.
"""

import argparse
import ctypes
import hashlib
import json
import multiprocessing
import os
import secrets
import signal
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ECHOES = 2000
MESSAGE = 256 << 10
ORIGIN = "https://compare.chatgpt.site"
KEY = "dGhlIHNhbXBsZSBub25jZQ=="


def read_exactly(sock: socket.socket, count: int) -> bytes:
    out = bytearray()
    while len(out) < count:
        part = sock.recv(count - len(out))
        if not part:
            raise EOFError("the connection closed")
        out += part
    return bytes(out)


# The target: the first byte of a connection selects what it does.


def serve_one(sock: socket.socket) -> None:
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    try:
        mode = read_exactly(sock, 1)
        if mode == b"e":
            while part := sock.recv(65536):
                sock.sendall(part)
            return
        left = struct.unpack(">Q", read_exactly(sock, 8))[0]
        room = memoryview(bytearray(1 << 20))
        while left > 0:
            if mode == b"r":
                sock.sendall(room[: min(left, len(room))])
                left -= min(left, len(room))
            else:
                got = sock.recv_into(room, min(left, len(room)))
                if got == 0:
                    return
                left -= got
        if mode == b"s":
            sock.sendall(b"k")
            sock.recv(1)
    except (OSError, EOFError):
        pass
    finally:
        sock.close()


def target(pipe) -> None:
    # dbrelay asks for a process with this name.
    Path("/proc/self/comm").write_text("sshd")
    listener = socket.create_server(("127.0.0.1", 0))
    pipe.send(listener.getsockname()[1])
    while True:
        sock, _ = listener.accept()
        threading.Thread(target=serve_one, args=(sock,), daemon=True).start()


# The client of one WebSocket. Its mask is zero, so that the client has no
# work with it; the server does the same work for each mask.


def frame(payload: bytes) -> bytes:
    size = len(payload)
    if size < 126:
        head = struct.pack(">BB", 0x82, 0x80 | size)
    elif size < 65536:
        head = struct.pack(">BBH", 0x82, 0x80 | 126, size)
    else:
        head = struct.pack(">BBQ", 0x82, 0x80 | 127, size)
    return head + bytes(4) + payload


class Client:
    def __init__(self, port: int, token: str):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=30)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.room = memoryview(bytearray(4 << 20))
        fields = [
            "GET /ws HTTP/1.1", f"Host: 127.0.0.1:{port}", "Upgrade: websocket", "Connection: Upgrade",
            "Sec-WebSocket-Version: 13", f"Sec-WebSocket-Key: {KEY}", f"Origin: {ORIGIN}",
            f"X-Dot-Lease-Token: {token}",
        ]
        self.sock.sendall(("\r\n".join(fields) + "\r\n\r\n").encode())
        head = b""
        while not head.endswith(b"\r\n\r\n"):
            head += read_exactly(self.sock, 1)
        if not head.startswith(b"HTTP/1.1 101 "):
            raise RuntimeError(head.decode(errors="replace").splitlines()[0])

    def read(self) -> int:
        """The size of the next data message; a ping is passed over (a run
        is shorter than the time of a dead client)."""
        while True:
            first, size = read_exactly(self.sock, 2)
            if size == 126:
                size = struct.unpack(">H", read_exactly(self.sock, 2))[0]
            elif size == 127:
                size = struct.unpack(">Q", read_exactly(self.sock, 8))[0]
            left = size
            while left > 0:
                got = self.sock.recv_into(self.room, min(left, len(self.room)))
                if got == 0:
                    raise EOFError("the connection closed in a message")
                left -= got
            if first & 0x0F in (0, 1, 2):
                return size

    def close(self) -> None:
        self.sock.close()


def latency(port: int, token: str) -> tuple[float, float]:
    client = Client(port, token)
    client.sock.sendall(frame(b"e"))
    one, times = frame(b"x"), []
    for _ in range(ECHOES):
        start = time.perf_counter()
        client.sock.sendall(one)
        client.read()
        times.append((time.perf_counter() - start) * 1e6)
    client.close()
    times.sort()
    return times[len(times) // 2], times[len(times) * 95 // 100]


def upload(port: int, token: str, volume: int) -> float:
    client = Client(port, token)
    client.sock.sendall(frame(b"s" + struct.pack(">Q", volume)))
    message = frame(bytes(MESSAGE))
    start = time.perf_counter()
    for _ in range(volume // MESSAGE):
        client.sock.sendall(message)
    client.read()
    took = time.perf_counter() - start
    client.close()
    return volume / took / (1 << 20)


def download(port: int, token: str, volume: int) -> float:
    client = Client(port, token)
    start = time.perf_counter()
    client.sock.sendall(frame(b"r" + struct.pack(">Q", volume)))
    left = volume
    while left > 0:
        left -= client.read()
    took = time.perf_counter() - start
    client.close()
    return volume / took / (1 << 20)


# The two programs.


def ticks(pid: int) -> int:
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def most_memory(pid: int) -> float:
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmHWM:"):
            return int(line.split()[1]) / 1024
    return 0.0


def end_with_parent() -> None:
    ctypes.CDLL(None).prctl(1, signal.SIGKILL)


def free_port() -> int:
    with socket.create_server(("127.0.0.1", 0)) as sock:
        return sock.getsockname()[1]


def start(name: str, exe: str, args: list[str], port: int, env: dict[str, str], log: Path) -> subprocess.Popen:
    with log.open("wb") as out:
        child = subprocess.Popen([exe, *args], env=env, stdout=out, stderr=out, preexec_fn=end_with_parent)
    for _ in range(100):
        if child.poll() is not None:
            break
        try:
            socket.create_connection(("127.0.0.1", port), timeout=1).close()
            return child
        except OSError:
            time.sleep(0.05)
    child.kill()
    print(f"portal-compare: {name} does not start: {log.read_text(errors='replace')[-500:]}", file=sys.stderr)
    raise SystemExit(2)


def programs(options, work: Path, at: int, pid: int) -> tuple[str, dict[str, tuple[subprocess.Popen, int]]]:
    """The token of the run, and each program with its port."""
    token = secrets.token_hex(32)
    digest = hashlib.sha256(bytes.fromhex(token)).hexdigest()
    birth = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19]
    owner, lease = work / "target.json", "env-" + secrets.token_hex(16)
    owner.write_text(json.dumps({"port": at, "pid": pid, "start": birth}))
    (work / "digest").write_text(digest)
    receipt = work / ".local/state/dot-bridge-cloud-worker/leases" / lease / "listener.json"
    receipt.parent.mkdir(parents=True)
    receipt.write_text(json.dumps({"lease": lease, "port": at, "pid": pid, "birth": birth}))
    env = {"HOME": str(work), "PATH": os.environ.get("PATH", "")}
    ours, theirs = free_port(), free_port()
    portal = ["serve", "--listen", f"127.0.0.1:{ours}", "--target", f"target=@{owner}", "--origin", ORIGIN,
              "--token-header", "X-Dot-Lease-Token", "--token-form", "hex", "--token-sha256-file", str(work / "digest")]
    relay = ["ws-serve", "-listen", f"127.0.0.1:{theirs}", "-lease", lease, "-port", str(at), "-pid", str(pid),
             "-birth", birth, "-origin", ORIGIN]
    return token, {
        "podportal": (start("podportal", options.podportal, portal, ours, env, work / "podportal.log"), ours),
        "dbrelay": (start("dbrelay", options.dbrelay, relay, theirs, env | {"DBRELAY_TOKEN_SHA256": digest},
                          work / "dbrelay.log"), theirs),
    }


def measure(child: subprocess.Popen, port: int, token: str, volume: int) -> dict[str, float]:
    p50, p95 = latency(port, token)
    before = ticks(child.pid)
    up, down = upload(port, token, volume), download(port, token, volume)
    cpu = (ticks(child.pid) - before) / os.sysconf("SC_CLK_TCK")
    return {"p50_us": p50, "p95_us": p95, "up_mib_s": up, "down_mib_s": down,
            "cpu_s_per_gib": cpu / (2 * volume / (1 << 30)), "memory_mib": most_memory(child.pid)}


def main() -> int:
    parser = argparse.ArgumentParser(description="Compare podportal with dbrelay ws-serve on one host.")
    parser.add_argument("--podportal", required=True, metavar="EXE")
    parser.add_argument("--dbrelay", required=True, metavar="EXE")
    parser.add_argument("--seconds", type=float, default=60)
    parser.add_argument("--volume", type=int, default=1024, metavar="MIB")
    parser.add_argument("--json", action="store_true")
    options = parser.parse_args()
    volume = max(options.volume, 1) << 20
    ours, theirs = multiprocessing.get_context("fork").Pipe()
    behind = multiprocessing.get_context("fork").Process(target=target, args=(theirs,), daemon=True)
    behind.start()
    # Before the programs run: the target has a port of its own by then.
    at = ours.recv()
    rows: dict[str, list[dict[str, float]]] = {"podportal": [], "dbrelay": []}
    with tempfile.TemporaryDirectory() as work:
        token, running = programs(options, Path(work), at, behind.pid)
        try:
            began, rounds = time.monotonic(), 0
            while rounds < 3 or time.monotonic() - began < options.seconds:
                order = list(running) if rounds % 2 == 0 else list(reversed(running))
                for name in order:
                    child, port = running[name]
                    rows[name].append(measure(child, port, token, volume))
                rounds += 1
        finally:
            for child, _ in running.values():
                child.kill()
                child.wait()
            behind.terminate()
    table = {name: {key: statistics.median(row[key] for row in got) for key in got[0]} for name, got in rows.items()}
    if options.json:
        print(json.dumps({"rounds": rounds, "volume_mib": options.volume, "median": table, "rows": rows}))
        return 0
    print(f"{rounds} rounds, {options.volume} MiB each way, {ECHOES} echoes; the median of the rounds")
    print(f"{'':16}{'podportal':>12}{'dbrelay':>12}{'ratio':>8}")
    for key in table["podportal"]:
        one, other = table["podportal"][key], table["dbrelay"][key]
        print(f"{key:16}{one:12.2f}{other:12.2f}{one / other if other else 0:8.2f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
