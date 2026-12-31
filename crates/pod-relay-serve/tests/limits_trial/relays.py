"""Two local daemons with a short-lived reverse road in front of each."""
import asyncio
import contextlib
import http.client
import json
from pathlib import Path
import secrets
import socket
import ssl
import subprocess
import sys
import tempfile

HOST = "127.0.0.1"
MIB = 1 << 20


def port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


async def copy(reader, writer):
    while data := await reader.read(65536):
        writer.write(data)
        await writer.drain()


async def frames(reader, writer, used, cap):
    while True:
        head = await reader.readexactly(2)
        size = head[1] & 127
        ext = await reader.readexactly({126: 2, 127: 8}.get(size, 0))
        if ext:
            size = int.from_bytes(ext, "big")
        mask = await reader.readexactly(4 if head[1] & 128 else 0)
        if size > MIB:
            raise ValueError("unexpected frame size")
        data = await reader.readexactly(size)
        if head[0] & 15 == 2:
            used[0] += size
            if used[0] > cap:
                return "bytes"
        writer.write(head + ext + mask + data)
        await writer.drain()


class Road:
    def __init__(self, directory, index):
        self.directory = directory
        self.index = index
        self.port = port()
        self.process = None
        self.active = False
        self.admitted = 0
        self.counts = dict(bytes=0, age=0, sessions=0)
        self.tls = ssl.create_default_context(cafile=str(directory / "cert"))

    def start(self):
        root = self.directory
        self.process = subprocess.Popen([
            sys.argv[1], "serve", "--name", "trial.example", "--cert", root / "cert",
            "--key", root / "key", "--forward-secret", root / "secret",
            "--https", f"{HOST}:{self.port}", "--http", "off", "--stun", "off",
            "--qad", "off", "--state", root / str(self.index), "--no-cover",
            "--max-session-mib", "128",
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def stop(self):
        if self.process:
            self.process.kill()
            self.process.wait()

    async def connect(self, reader, client):
        upstream = None
        holds = False
        tasks = []
        try:
            head = await reader.readuntil(b"\r\n\r\n")
            operator = head.startswith(b"GET /v1/connect/")
            if operator:
                if self.active:
                    self.counts["sessions"] += 1
                    client.write(b"HTTP/1.1 503 Busy\r\nContent-Length: 16\r\nConnection: close\r\n\r\nnode session cap")
                    await client.drain()
                    return
                self.active = holds = True
            server, upstream = await asyncio.open_connection(
                HOST, self.port, ssl=self.tls, server_hostname="localhost")
            upstream.write(head)
            await upstream.drain()
            if operator:
                reply = await server.readuntil(b"\r\n\r\n")
                client.write(reply)
                await client.drain()
                if not reply.startswith(b"HTTP/1.1 101"):
                    return
                self.admitted += 1
                # Cycle limits so one fast or slow machine still reaches all three.
                kind = self.admitted % 3
                used = [0]
                cap = (32 if kind == 1 else 128) * MIB
                jobs = [frames(reader, upstream, used, cap), frames(server, client, used, cap)]
                if kind == 2:
                    jobs.append(asyncio.sleep(0.4, result="age"))
            else:
                jobs = [copy(reader, upstream), copy(server, client)]
            tasks = [asyncio.create_task(job) for job in jobs]
            done, _ = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
            for task in done:
                reason = task.result()
                if reason in ("age", "bytes"):
                    self.counts[reason] += 1
                    code, words = (1009, b"session byte cap") if reason == "bytes" else (1001, b"session time cap")
                    close = code.to_bytes(2, "big") + words
                    client.write(bytes((0x88, len(close))) + close)
                    await client.drain()
                    break
        except (ConnectionError, asyncio.IncompleteReadError, ssl.SSLError):
            pass
        finally:
            for task in tasks:
                task.cancel()
            await asyncio.gather(*tasks, return_exceptions=True)
            if holds:
                self.active = False
            client.close()
            if upstream:
                upstream.close()

    async def ready(self):
        async with asyncio.timeout(10):
            while self.process.poll() is None:
                try:
                    _, writer = await asyncio.open_connection(HOST, self.port)
                except ConnectionRefusedError:
                    await asyncio.sleep(0.02)
                    continue
                writer.close()
                return
            raise RuntimeError("local relay failed to start")

    def pair(self):
        conn = http.client.HTTPSConnection("localhost", self.port, context=self.tls, timeout=5)
        conn.request("POST", "/v1/pair", body=b"{}")
        response = conn.getresponse()
        if response.status != 200:
            raise RuntimeError(f"pair request returned {response.status}")
        result = json.load(response)
        conn.close()
        return result


async def run(directory):
    subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt",
                    "ec_paramgen_curve:P-256", "-nodes", "-subj", "/CN=localhost",
                    "-addext", "subjectAltName=DNS:localhost,DNS:trial.example", "-days", "1",
                    "-keyout", directory / "key", "-out", directory / "cert"],
                   check=True, stderr=subprocess.DEVNULL)
    (directory / "secret").write_text(secrets.token_hex(32))
    (directory / "secret").chmod(0o600)
    roads = [Road(directory, i) for i in range(2)]
    with contextlib.ExitStack() as cleanup:
        for road in roads:
            road.start()
            cleanup.callback(road.stop)
            await road.ready()
            listener = await asyncio.start_server(road.connect, HOST, 0)
            cleanup.callback(listener.close)
            print(json.dumps([listener.sockets[0].getsockname()[1], road.pair()]), flush=True)
        while line := await asyncio.to_thread(sys.stdin.readline):
            if line.strip() == "end":
                print(json.dumps({key: sum(r.counts[key] for r in roads)
                                  for key in roads[0].counts}), flush=True)
                return
            road = roads[int(line)]
            road.stop()
            road.start()
            await road.ready()
            print("ready", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as scratch:
        asyncio.run(run(Path(scratch)))
