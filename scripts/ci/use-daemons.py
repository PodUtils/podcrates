# One use of podrelay and of podportal: serve, one client, bytes each way, stop.
#
#   python3 -I scripts/ci/use-daemons.py DIR
import base64, os, socket, ssl, struct, subprocess, sys, tempfile, threading, time

bin_dir = os.path.abspath(sys.argv[1])
work = tempfile.mkdtemp()
data = os.urandom(60000)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def echo():
    server = socket.create_server(("127.0.0.1", 0))

    def serve(c):
        while chunk := c.recv(65536):
            c.sendall(chunk)

    def accept():
        while True:
            c, _ = server.accept()
            threading.Thread(target=serve, args=(c,), daemon=True).start()

    threading.Thread(target=accept, daemon=True).start()
    return server.getsockname()[1]


def read(sock, n):
    got = b""
    while len(got) < n:
        chunk = sock.recv(n - len(got))
        if not chunk:
            raise SystemExit(f"the connection ended after {len(got)} of {n} bytes")
        got += chunk
    return got


def round_trip(sock, host, path, fields):
    key = base64.b64encode(os.urandom(16)).decode()
    sock.sendall((f"GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                  f"Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n{fields}\r\n").encode())
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        head += read(sock, 1)
    if b" 101 " not in head.split(b"\r\n")[0]:
        raise SystemExit(f"no upgrade: {head.decode()} {sock.recv(2000)!r}")
    mask = os.urandom(4)
    body = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    sock.sendall(bytes([0x82, 0x80 | 126]) + struct.pack(">H", len(data)) + mask + body)
    got = b""
    while len(got) < len(data):
        first, second = read(sock, 2)
        n = second & 0x7F
        if n == 126:
            n = struct.unpack(">H", read(sock, 2))[0]
        elif n == 127:
            n = struct.unpack(">Q", read(sock, 8))[0]
        payload = read(sock, n)
        if first & 0x0F in (0, 2):
            got += payload
        elif first & 0x0F == 8:
            raise SystemExit(f"a Close: {payload!r}")
    if got[-len(data):] != data:
        raise SystemExit("the bytes that came back differ")


def wait_for(port, process):
    for _ in range(300):
        if process.poll() is not None:
            raise SystemExit(f"the server ended with {process.returncode}")
        try:
            return socket.create_connection(("127.0.0.1", port), timeout=20)
        except ConnectionRefusedError:
            time.sleep(0.1)
    raise SystemExit("no listener")


def stop(process, name):
    process.terminate()
    code = process.wait(timeout=30)
    if code != 0:
        raise SystemExit(f"{name}: exit {code} after SIGTERM")


target = echo()

port, token = free_port(), "a-made-up-token-of-a-test"
portal = subprocess.Popen([f"{bin_dir}/podportal", "serve", "--listen", f"127.0.0.1:{port}", "--target",
                           f"vm=127.0.0.1:{target}", "--drain", "0s"], env={**os.environ, "PODPORTAL_TOKEN": token})
round_trip(wait_for(port, portal), "portal.test", "/ws", f"Authorization: Bearer {token}\r\n")
stop(portal, "podportal")
print(f"podportal: {len(data)} bytes each way, ok")

cert, key, secret = f"{work}/cert.pem", f"{work}/key.pem", f"{work}/secret"
subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
                "-keyout", key, "-out", cert, "-days", "1", "-subj", "/CN=relay.test",
                "-addext", "subjectAltName=DNS:relay.test"], check=True, capture_output=True)
with open(os.open(secret, os.O_WRONLY | os.O_CREAT, 0o600), "w") as f:
    f.write("a-made-up-secret-of-a-test-with-enough-length\n")
os.chmod(key, 0o600)
bearer = subprocess.run([f"{bin_dir}/podrelay", "mint", "--scope", "forward", "--secret", secret],
                        check=True, capture_output=True, text=True).stdout.strip()
port = free_port()
relay = subprocess.Popen([f"{bin_dir}/podrelay", "serve", "--name", "relay.test", "--cert", cert, "--key", key,
                          "--https", f"127.0.0.1:{port}", "--http", "off", "--stun", "off", "--qad", "off",
                          "--forward-secret", secret, "--allow-private", "--no-cover"])
context = ssl.create_default_context(cafile=cert)
tls = context.wrap_socket(wait_for(port, relay), server_hostname="relay.test")
round_trip(tls, "relay.test", f"/t/{bearer}/connect/127.0.0.1/{target}", "")
tls.close()
stop(relay, "podrelay")
print(f"podrelay: {len(data)} bytes each way, ok")
