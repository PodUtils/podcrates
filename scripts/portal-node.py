#!/usr/bin/env python3
"""Measure labelled pairs with the release programs on one host.

    python3 -I scripts/portal-node.py PODRELAY PODPORTAL [--delay MS] [--mib N] [--waiting N] [--flow MB_S]

PODRELAY serves on the loopback over TLS. A way in front of it holds each byte
for half of --delay, so a byte takes --delay from one end to the other, and the
round trip is two times that. `podportal node` and `podportal connect` are the
two ends, each a process of its own.

It prints one JSON object for each of these:

* the memory of podrelay with no pair, with --waiting labelled pairs, and with a
  node at each of them, and the memory of one node;
* the time of the list and of the revoke of these labels, and what the nodes did;
* the time from the start of `connect` to the answer to the first line of an SSH
  client, with the line in the opening and with --hold-stdin;
* the speed from the node and to it, of one stream, of eight streams on eight
  pairs of one label, and of eight streams on one pair.

With --flow, each TCP connection of the way carries so many MB/s at most, as one
connection does on a long path with losses. The speed is then that of 16 streams
on one pair and on four pairs of one target, and of nothing else: all sessions of
a pair share the one connection of its node.

It needs Linux and openssl. It asserts nothing about the numbers.
"""
import argparse
import asyncio
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import urllib.request

HOST = "127.0.0.1"
MIB = 1 << 20


def free_port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


def memory(pid, what="VmRSS"):
    """The resident memory of a process, in KiB."""
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith(f"{what}:"):
            return int(line.split()[1])
    return 0


class Way:
    """A way to a port that gives each byte after a time."""

    def __init__(self, to, hold, flow):
        self.to, self.hold, self.flow, self.port = to, hold, flow, 0

    async def start(self):
        server = await asyncio.start_server(self.carry, HOST, 0, limit=MIB)
        self.port = server.sockets[0].getsockname()[1]

    async def carry(self, reader, writer):
        far_reader, far_writer = await asyncio.open_connection(HOST, self.to, limit=MIB)
        await asyncio.gather(self.copy(reader, far_writer), self.copy(far_reader, writer), return_exceptions=True)

    async def copy(self, reader, writer):
        queue = asyncio.Queue()

        async def give():
            while (item := await queue.get()) is not None:
                due, data = item
                await asyncio.sleep(max(0, due - time.monotonic()))
                writer.write(data)
                await writer.drain()
            writer.close()

        giving = asyncio.create_task(give())
        free = 0
        try:
            while data := await reader.read(256 << 10):
                free = max(free, time.monotonic())
                if self.flow:
                    free += len(data) / (1e6 * self.flow)
                queue.put_nowait((free + self.hold, data))
                await asyncio.sleep(max(0, free - time.monotonic()))
        except ConnectionError:
            pass
        queue.put_nowait(None)
        await giving


class Relay:
    def __init__(self, program, root):
        self.root, self.port = root, free_port()
        subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "2",
             "-subj", "/CN=relay.test", "-addext", "basicConstraints=critical,CA:FALSE",
             "-addext", f"subjectAltName=IP:{HOST},DNS:relay.test",
             "-keyout", root / "key", "-out", root / "cert"],
            check=True, capture_output=True)
        (root / "secret").write_text(secrets.token_hex(32))
        for name in ("key", "secret"):
            (root / name).chmod(0o600)
        self.process = subprocess.Popen(
            [program, "serve", "--name", "relay.test", "--cert", root / "cert", "--key", root / "key",
             "--forward-secret", root / "secret", "--state", root / "state", "--https", f"{HOST}:{self.port}",
             "--http", "off", "--stun", "off", "--qad", "off", "--no-cover"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.tls = ssl.create_default_context(cafile=str(root / "cert"))
        for _ in range(200):
            try:
                socket.create_connection((HOST, self.port), 1).close()
                break
            except OSError:
                time.sleep(0.05)
        self.owner = self.ask("POST", "/v1/owner", {})["owner_token"]

    def ask(self, method, path, body=None, owner=None):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(f"https://{HOST}:{self.port}{path}", data=data, method=method)
        if owner:
            request.add_header("X-Relay-Token", owner)
        opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}), urllib.request.HTTPSHandler(context=self.tls))
        with opener.open(request, timeout=30) as answer:
            return json.load(answer)

    def pair(self, label, port):
        """The two parts of a new pair, for ends that reach the relay at `port`."""
        made = self.ask("POST", "/v1/pair", {"label": label, "ttl_s": 3600}, self.owner)
        both = {"relay": f"{HOST}:{port}", "name": made["name"], "expires": made["expires"], "layered": True}
        node = json.dumps({**both, "node_token": made["node_token"]})
        return node, json.dumps({**both, "connect_token": made["connect_token"]})


def program(podportal, relay, args, pair, **pipes):
    env = {**os.environ, "PODPORTAL_PAIR": pair, "SSL_CERT_FILE": str(relay.root / "cert")}
    return subprocess.Popen([podportal, *args], env=env, **pipes)


def node(podportal, relay, pair, target):
    child = program(podportal, relay, ["node", "--to", f"{HOST}:{target}", "--sessions", "16", "--json"], pair,
                    stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
    ready = json.loads(child.stdout.readline())
    assert ready["event"] == "ready", ready
    return child


async def target(size):
    """Take a byte: `d` gives `size` bytes, `u` takes them and says so, `S` gives its line back."""
    block = secrets.token_bytes(MIB)

    async def serve(reader, writer):
        try:
            first = await reader.readexactly(1)
            if first == b"S":
                writer.write(first + await reader.readline())
                await writer.drain()
                await reader.read()
            elif first == b"d":
                for _ in range(size // MIB):
                    writer.write(block)
                    await writer.drain()
            else:
                left = size
                while left:
                    left -= len(await reader.read(min(left, MIB)))
                writer.write(b"k")
                await writer.drain()
            writer.close()
        except (ConnectionError, asyncio.IncompleteReadError):
            pass

    server = await asyncio.start_server(serve, HOST, 0, limit=4 * MIB)
    return server.sockets[0].getsockname()[1]


def one_copy(podportal, relay, pair, down, size):
    child = program(podportal, relay, ["connect"], pair, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    child.stdin.write(b"d" if down else b"u")
    child.stdin.flush()
    if down:
        left = size
        while left and (part := os.read(child.stdout.fileno(), min(left, MIB))):
            left -= len(part)
        whole = left == 0
    else:
        block = bytes(MIB)
        for _ in range(size // MIB):
            child.stdin.write(block)
        child.stdin.flush()
        whole = child.stdout.read(1) == b"k"
    ended = time.monotonic()
    child.stdin.close()
    child.stdout.read()
    return whole, child.wait(), ended


async def speed(args, relay, way, port, streams, pairs, down):
    size = args.mib * MIB
    made = [relay.pair("speed", way.port) for _ in range(pairs)]
    nodes = [await asyncio.to_thread(node, args.podportal, relay, pair, port) for pair, _ in made]
    started = time.monotonic()
    copies = [asyncio.to_thread(one_copy, args.podportal, relay, made[n % pairs][1], down, size) for n in range(streams)]
    results = await asyncio.gather(*copies)
    seconds = max(ended for _, _, ended in results) - started
    relay.ask("POST", "/v1/labels/speed/revoke", {}, relay.owner)
    # The loop carries the bytes of the nodes: it must not stop for them.
    codes = [await asyncio.to_thread(child.wait) for child in nodes]
    print(json.dumps({
        "measure": "speed", "streams": streams, "pairs": pairs, "from": "node" if down else "operator",
        "round_trip_ms": 2 * args.delay, "flow_mb_per_s": args.flow or None, "mib_each": args.mib, "seconds": round(seconds, 2),
        "mb_per_s": round(streams * size / seconds / 1e6, 1), "whole": all(r[0] and r[1] == 0 for r in results),
        "node_exits": sorted(set(codes)),
    }), flush=True)


async def first_line(args, relay, way, port):
    (pair, operator), line = relay.pair("line", way.port), b"SSH-2.0-a_client\r\n"
    at_node = await asyncio.to_thread(node, args.podportal, relay, pair, port)

    def once(flags):
        started = time.monotonic()
        child = program(args.podportal, relay, ["connect", *flags], operator, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        child.stdin.write(line)
        child.stdin.flush()
        whole = child.stdout.readline() == line
        ended = time.monotonic()
        child.stdin.close()
        return 1000 * (ended - started) if whole and child.wait() == 0 else float("nan")

    rows = {"early": [], "held": []}
    for _ in range(10):
        rows["early"].append(await asyncio.to_thread(once, []))
        rows["held"].append(await asyncio.to_thread(once, ["--hold-stdin"]))
    relay.ask("POST", "/v1/labels/line/revoke", {}, relay.owner)
    await asyncio.to_thread(at_node.wait)
    print(json.dumps({"measure": "first_line", "round_trip_ms": 2 * args.delay,
                      **{f"{name}_ms_middle": round(sorted(each)[5], 1) for name, each in rows.items()}}), flush=True)


async def waiting(args, relay, way, port):
    pid = relay.process.pid
    rows = {"measure": "waiting", "pairs": args.waiting, "relay_kib_before": memory(pid)}
    # A label has 64 pairs at most.
    made = [relay.pair(f"waiting-{n // 64}", way.port) for n in range(args.waiting)]
    labels = [row["label"] for row in relay.ask("GET", "/v1/labels", None, relay.owner)["labels"]]
    await asyncio.sleep(12)
    rows["relay_kib_pairs"] = memory(pid)
    nodes = await asyncio.gather(
        *(asyncio.to_thread(node, args.podportal, relay, pair, port) for pair, _ in made))
    await asyncio.sleep(12)
    rows["relay_kib_nodes"] = memory(pid)
    each = sorted(memory(child.pid) for child in nodes)
    rows["node_kib_middle"] = each[len(each) // 2]
    each = sorted(memory(child.pid, "RssAnon") for child in nodes)
    rows["node_kib_own"] = each[len(each) // 2]
    started = time.monotonic()
    listed = [row for name in labels for row in relay.ask("GET", f"/v1/labels/{name}", None, relay.owner)["pairs"]]
    rows["list_ms"] = round(1000 * (time.monotonic() - started), 1)
    rows["online"] = sum(row["online"] for row in listed)
    started = time.monotonic()
    rows["revoked"] = sum(
        relay.ask("POST", f"/v1/labels/{name}/revoke", {}, relay.owner)["revoked"] for name in labels)
    rows["revoke_ms"] = round(1000 * (time.monotonic() - started), 1)
    rows["node_exits"] = sorted({await asyncio.to_thread(child.wait) for child in nodes})
    rows["nodes_ended_ms"] = round(1000 * (time.monotonic() - started), 1)
    print(json.dumps(rows), flush=True)


async def run(args):
    with tempfile.TemporaryDirectory() as root:
        relay = Relay(args.podrelay, Path(root))
        try:
            way = Way(relay.port, args.delay / 2000, args.flow)
            await way.start()
            port = await target(args.mib * MIB)
            if args.flow:
                for pairs in (1, 4):
                    for down in (True, False):
                        await speed(args, relay, way, port, 16, pairs, down)
                return
            # First: the buffers of a copy stay in the memory of the relay for a time.
            await waiting(args, relay, way, port)
            await first_line(args, relay, way, port)
            for streams, pairs in ((1, 1), (8, 8), (8, 1)):
                for down in (True, False):
                    await speed(args, relay, way, port, streams, pairs, down)
        finally:
            relay.process.send_signal(signal.SIGKILL)
            relay.process.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("podrelay")
    parser.add_argument("podportal")
    parser.add_argument("--delay", type=float, default=75, help="ms from one end to the other")
    parser.add_argument("--flow", type=float, default=0, help="most MB/s of one TCP connection; 0 for no bound")
    parser.add_argument("--mib", type=int, default=256, help="MiB of each stream")
    parser.add_argument("--waiting", type=int, default=100, help="pairs that wait, each with a node")
    asyncio.run(run(parser.parse_args()))


if __name__ == "__main__":
    sys.exit(main())