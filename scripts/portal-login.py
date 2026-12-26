#!/usr/bin/env python3
"""Measure a login through podportal (crates/pod-portal) on one Linux host.

  python3 -I scripts/portal-login.py --podportal EXE [--part PART]
      [--sockets N[,N]] [--logins N] [--rtt MS] [--json]

The parts, each in a run of its own so that they can run side by side:

* memory: what COUNT connections that wait ahead (?dial=lazy) cost podportal,
  and what COUNT idle logins cost it, in anonymous memory for each one;
* owner: the time and the processor time of a login (the connection, the
  upgrade and the first bytes of the target) with --sockets sockets in
  TIME_WAIT on the host, to a fixed address and to an owner file;
* ssh: the time of `ssh HOST true` with an sshd of this user, direct and
  through podportal, with a connection that is opened at the login and with one
  that waits ahead. With --rtt, a line of this process holds each byte for half
  the time, and a new connection pays two round trips before its upgrade, as
  TCP and TLS 1.3 do.

Exit 0 with a table, 2 when a program does not start.
"""

import argparse
import getpass
import importlib.util
import json
import os
import queue
import secrets
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

COUNT = 1000
KEY = "dGhlIHNhbXBsZSBub25jZQ=="
LAZY = "/ws/fixed?dial=lazy"


def sibling(name: str):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name("portal-compare.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


compare = sibling("portal_compare")


def websocket(port: int, token: str, path: str) -> socket.socket:
    """An open WebSocket: the 101 is read, and no byte after it."""
    sock = socket.create_connection(("127.0.0.1", port), timeout=30)
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    sock.sendall((f"GET {path} HTTP/1.1\r\nHost: h\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                  f"Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {KEY}\r\n"
                  f"Authorization: Bearer {token}\r\n\r\n").encode())
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        head += compare.read_exactly(sock, 1)
    if not head.startswith(b"HTTP/1.1 101 ") or (path == LAZY) != (b"X-Podportal-Dial: lazy" in head):
        raise RuntimeError(head.decode(errors="replace"))
    return sock


def message(sock: socket.socket) -> bytes:
    """The next data message; a ping is passed over. Empty at a Close."""
    while True:
        first, size = compare.read_exactly(sock, 2)
        if size == 126:
            size = struct.unpack(">H", compare.read_exactly(sock, 2))[0]
        elif size == 127:
            size = struct.unpack(">Q", compare.read_exactly(sock, 8))[0]
        payload = compare.read_exactly(sock, size)
        if first & 0x0F == 8:
            return b""
        if first & 0x0F < 8:
            return payload


def serving(exe: str, work: Path, targets: dict[str, str], more: list[str]) -> tuple[subprocess.Popen, int, str]:
    port, token = compare.free_port(), secrets.token_hex(16)
    args = ["serve", "--listen", f"127.0.0.1:{port}", *more]
    for name, to in targets.items():
        args += ["--target", f"{name}={to}"]
    env = {"PATH": os.environ.get("PATH", ""), "PODPORTAL_TOKEN": token}
    return compare.start("podportal", exe, args, port, env, work / "podportal.log"), port, token


def banner(listener: socket.socket, most: int) -> None:
    """A target that greets each connection and holds the last `most` ones."""
    held = []
    while True:
        sock, _ = listener.accept()
        sock.sendall(b"SSH-2.0-greeting\r\n")
        held.append(sock)
        if len(held) > most:
            held.pop(0).close()


def greeter(most: int = 2 * COUNT) -> int:
    listener = socket.create_server(("127.0.0.1", 0), backlog=1024)
    threading.Thread(target=banner, args=(listener, most), daemon=True).start()
    return listener.getsockname()[1]


def anonymous(pid: int) -> int:
    lines = Path(f"/proc/{pid}/status").read_text().splitlines()
    return next(int(line.split()[1]) for line in lines if line.startswith("RssAnon:"))


def memory(options, work: Path) -> dict[str, float]:
    row = {}
    for name, path in [("ahead", LAZY), ("login", "/ws/fixed")]:
        child, port, token = serving(options.podportal, work, {"fixed": f"127.0.0.1:{greeter()}"},
                                     ["--max-ahead", str(COUNT + 8), "--max-connections", str(COUNT + 8), "--ping", "1s"])
        try:
            websocket(port, token, path).close()
            time.sleep(0.5)
            before = anonymous(child.pid)
            open_ones = [websocket(port, token, path) for _ in range(COUNT)]
            time.sleep(5)
            row[f"{name}_kib_each"] = (anonymous(child.pid) - before) / COUNT
            row[f"{name}_mib_total"] = anonymous(child.pid) / 1024
            for sock in open_ones:
                sock.close()
        finally:
            child.kill()
            child.wait()
    return row


def worked(pid: int) -> float:
    """The processor time of each thread of `pid`, in ms."""
    threads = Path(f"/proc/{pid}/task").iterdir()
    return sum(int((thread / "schedstat").read_text().split()[0]) for thread in threads) / 1e6


def sleepers(count: int) -> None:
    """`count` sockets in TIME_WAIT, for a minute."""
    listeners = [socket.create_server((f"127.0.1.{n + 1}", 0)) for n in range(count // 15000 + 1)]
    for n in range(count):
        listener = listeners[n % len(listeners)]
        one = socket.create_connection(listener.getsockname())
        other, _ = listener.accept()
        one.close()
        other.close()


def owner(options, work: Path) -> dict[str, float]:
    row = {}
    # As few descriptors as an sshd has: the check looks at each one.
    at, pid = greeter(8), os.getpid()
    birth = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19]
    (work / "owner.json").write_text(json.dumps({"port": at, "pid": pid, "start": birth}))
    for count in options.sockets:
        sleepers(count)
        lines = sum(1 for _ in open("/proc/net/tcp", encoding="ascii"))
        targets = {"fixed": f"127.0.0.1:{at}", "file": f"@{work / 'owner.json'}"}
        child, port, token = serving(options.podportal, work, targets, ["--max-connections", "4096"])
        try:
            for name in targets:
                times = []
                for n in range(options.logins + 1):
                    if n == 1:
                        before = worked(child.pid)
                    start = time.perf_counter()
                    sock = websocket(port, token, f"/ws/{name}")
                    message(sock)
                    times.append((time.perf_counter() - start) * 1e3)
                    sock.close()
                times, first = sorted(times[1:]), times[0]
                key = f"{lines}_lines_{name}"
                row[f"{key}_first_ms"] = first
                row[f"{key}_p50_ms"] = times[len(times) // 2]
                row[f"{key}_p95_ms"] = times[len(times) * 95 // 100]
                row[f"{key}_cpu_ms"] = (worked(child.pid) - before) / options.logins
        finally:
            child.kill()
            child.wait()
    return row


# The line of a distance: each byte waits for half a round trip.


def delayed(take, give, half: float) -> None:
    """Give each part of `take` to `give` after `half` seconds."""
    line: queue.Queue = queue.Queue()

    def out() -> None:
        while True:
            due, part = line.get()
            time.sleep(max(0.0, due - time.monotonic()))
            try:
                give(part)
            except OSError:
                return
            if not part:
                return

    threading.Thread(target=out, daemon=True).start()
    part = b"x"
    while part:
        try:
            part = take()
        except (OSError, EOFError):
            part = b""
        line.put((time.monotonic() + half, part))


def carried(near: socket.socket, far: socket.socket, half: float) -> None:
    def up(part: bytes) -> None:
        if part:
            far.sendall(compare.frame(part))
        else:
            far.close()

    def down(part: bytes) -> None:
        if part:
            near.sendall(part)
        else:
            near.shutdown(socket.SHUT_RDWR)

    threading.Thread(target=delayed, args=(lambda: near.recv(65536), up, half), daemon=True).start()
    delayed(lambda: message(far), down, half)


def bridge(port: int, token: str, ahead: bool, rtt: float) -> int:
    """A local port whose connections go through podportal."""
    listener = socket.create_server(("127.0.0.1", 0))
    ready: queue.Queue = queue.Queue()

    def serve() -> None:
        while True:
            near, _ = listener.accept()
            near.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            if ahead:
                far = ready.get()
                ready.put(websocket(port, token, LAZY))
            else:
                # TCP, TLS 1.3 and the upgrade: one round trip each.
                time.sleep(3 * rtt)
                far = websocket(port, token, "/ws/fixed")
            threading.Thread(target=carried, args=(near, far, rtt / 2), daemon=True).start()

    if ahead:
        ready.put(websocket(port, token, LAZY))
    threading.Thread(target=serve, daemon=True).start()
    return listener.getsockname()[1]


def ssh(options, work: Path) -> dict[str, float]:
    for name in ["host", "user"]:
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(work / name)], check=True)
    (work / "authorized").write_text((work / "user.pub").read_text())
    at = compare.free_port()
    settings = {"Port": at, "ListenAddress": "127.0.0.1", "HostKey": work / "host", "PidFile": "none",
                "AuthorizedKeysFile": work / "authorized", "StrictModes": "no", "UsePAM": "no",
                "PasswordAuthentication": "no"}
    (work / "sshd_config").write_text("".join(f"{key} {value}\n" for key, value in settings.items()))
    server = compare.start("sshd", "/usr/sbin/sshd", ["-D", "-e", "-f", str(work / "sshd_config")], at,
                           dict(os.environ), work / "sshd.log")
    birth = Path(f"/proc/{server.pid}/stat").read_text().rsplit(")", 1)[1].split()[19]
    (work / "owner.json").write_text(json.dumps({"port": at, "pid": server.pid, "start": birth}))
    child, port, token = serving(options.podportal, work, {"fixed": f"@{work / 'owner.json'}"}, [])
    rtt = options.rtt / 1e3
    roads = {"through_ms": bridge(port, token, False, rtt), "ahead_ms": bridge(port, token, True, rtt)}
    if not rtt:
        roads["direct_ms"] = at
    times: dict[str, list[float]] = {name: [] for name in roads}
    try:
        for _ in range(options.logins):
            for name, to in roads.items():
                command = ["ssh", "-F", "none", "-i", str(work / "user"), "-p", str(to), "-o", "BatchMode=yes", "-o",
                           "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
                           f"{getpass.getuser()}@127.0.0.1", "true"]
                start = time.perf_counter()
                subprocess.run(command, check=True, stdin=subprocess.DEVNULL)
                times[name].append((time.perf_counter() - start) * 1e3)
    finally:
        for program in [child, server]:
            program.kill()
            program.wait()
    return {name: statistics.median(took) for name, took in times.items()}


def main() -> int:
    parts = {"memory": memory, "owner": owner, "ssh": ssh}
    parser = argparse.ArgumentParser(description="Measure a login through podportal on one Linux host.")
    parser.add_argument("--podportal", required=True, metavar="EXE")
    parser.add_argument("--part", choices=parts, action="append")
    parser.add_argument("--sockets", type=lambda text: [int(n) for n in text.split(",")], default=[5000])
    parser.add_argument("--logins", type=int, default=30, metavar="N")
    parser.add_argument("--rtt", type=float, default=0, metavar="MS")
    parser.add_argument("--json", action="store_true")
    options = parser.parse_args()
    rows: dict[str, float] = {}
    for part in options.part or parts:
        with tempfile.TemporaryDirectory() as work:
            rows |= parts[part](options, Path(work))
    if options.json:
        print(json.dumps(rows))
        return 0
    for key, value in rows.items():
        print(f"{key:32}{value:12.3f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
