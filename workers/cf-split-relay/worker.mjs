// Free-tier Cloudflare SQLite Durable Object Split-HTTP + WebSocket relay
// for Cloudflare WARP MASQUE over Workers VPC (cf1:network).
//
// Wire contract:
//   GET    /health
//   GET    /relays.json  -> advertises max_session_bytes = u64::MAX (Limits::own) & transports ["split", "ws"]
//   POST   /s/<sid>?host=<h>&port=<p>&piggyback=0|1&max=262144&wait=30
//   GET    /s/<sid>?host=<h>&port=<p>&max=262144&wait=2000
//   DELETE /s/<sid>
//   GET    /connect/<host>/<port>  (WebSocket upgrade)

const DEFAULT_MAX_BYTES = 262144; // 256 KiB cap keeps DO CPU <= 6 ms (< 10 ms Free tier limit)
const HARD_MAX_BYTES = 262144;
const WRITE_CHUNK = 32768; // 32 KiB chunks avoid workerd #7074 large-write stalls
const MAX_WAIT_MS = 5000;
const RELAYS_JSON =
  '{"service":"cf-split-relay","limits":{"max_session_bytes":18446744073709551615},"transports":["split","ws"]}';

function jsonHeaders(extra = {}) {
  return {
    "content-type": "application/json",
    "cache-control": "no-store",
    ...extra,
  };
}

// Constant-time check of X-Relay-Token against env.RELAY_TOKEN secret.
async function checkToken(request, env) {
  const expected = env.RELAY_TOKEN;
  if (!expected) {
    return false;
  }
  const given = request.headers.get("x-relay-token") || "";
  const enc = new TextEncoder();
  const [a, b] = await Promise.all([
    crypto.subtle.digest("SHA-256", enc.encode(given)),
    crypto.subtle.digest("SHA-256", enc.encode(expected)),
  ]);
  return crypto.subtle.timingSafeEqual(a, b);
}

// Allow Cloudflare WARP front doors (162.159.192.0/18 on TCP 443) plus any
// comma-separated hostnames explicitly listed in env.ALLOW_HOSTS.
function isAllowedTarget(host, port, env) {
  if (port !== 443) {
    return false;
  }
  const v4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host);
  if (v4) {
    const octets = v4.slice(1).map(Number);
    if (octets.some((n) => n < 0 || n > 255)) {
      return false;
    }
    // 162.159.192.0/18 -> 162.159.192.0 .. 162.159.255.255
    if (octets[0] === 162 && octets[1] === 159 && (octets[2] & 0xc0) === 0xc0) {
      return true;
    }
  }
  if (env.ALLOW_HOSTS) {
    const allowed = env.ALLOW_HOSTS.split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
    if (allowed.includes(host.toLowerCase())) {
      return true;
    }
  }
  return false;
}

function clamp(val, fallback, min, max) {
  const n = Number.parseInt(val || "", 10);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, n));
}

function concatBytes(chunks, total) {
  if (chunks.length === 0) return new Uint8Array(0);
  if (chunks.length === 1) return chunks[0];
  const out = new Uint8Array(total);
  let off = 0;
  for (const c of chunks) {
    out.set(c, off);
    off += c.byteLength;
  }
  return out;
}

// Stream-read request body with a hard cap before buffering (avoids memory DoS).
async function readBoundedBody(request, maxBytes) {
  const cl = request.headers.get("content-length");
  if (cl !== null) {
    const declared = Number.parseInt(cl, 10);
    if (Number.isFinite(declared) && declared > maxBytes) {
      return null;
    }
  }
  if (!request.body) {
    return new Uint8Array(0);
  }
  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value || value.byteLength === 0) continue;
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel().catch(() => {});
        return null;
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  return concatBytes(chunks, total);
}

export class SplitTunnelDO {
  constructor(ctx, env) {
    this.ctx = ctx;
    this.env = env;
    this.socket = null;
    this.writer = null;
    this.reader = null;
    this.pendingRead = null;
    this.leftover = null;
    this.eof = false;
    this.host = null;
    this.port = 0;
    this.writeChain = Promise.resolve();
    this.readChain = Promise.resolve();
  }

  async ensureOpen(host, port) {
    if (this.socket && !this.eof) {
      if (this.host !== host || this.port !== port) {
        throw new Error("session target mismatch");
      }
      return;
    }
    if (this.eof) {
      return;
    }
    const connector = this.env.EGRESS;
    if (!connector || typeof connector.connect !== "function") {
      throw new Error("EGRESS vpc_networks binding (cf1:network) is not configured");
    }
    this.host = host;
    this.port = port;
    this.socket = connector.connect({ hostname: host, port });
    this.writer = this.socket.writable.getWriter();
    this.reader = this.socket.readable.getReader();
    this.socket.closed.catch(() => {}).finally(() => {
      this.eof = true;
    });
  }

  writeChunked(bytes) {
    if (!bytes || bytes.byteLength === 0) return Promise.resolve();
    const run = this.writeChain.then(async () => {
      if (this.eof || !this.writer) {
        throw new Error("socket closed");
      }
      for (let off = 0; off < bytes.byteLength; off += WRITE_CHUNK) {
        const slice = bytes.subarray(off, Math.min(off + WRITE_CHUNK, bytes.byteLength));
        await this.writer.write(slice);
      }
    });
    this.writeChain = run.catch(() => {});
    return run;
  }

  // Single reusable pendingRead avoids lost chunks on poll timeout and keeps
  // natural TCP backpressure. Keep pendingRead set until a serialized consumer
  // actually consumes its result (never clear in .then() or chunks arriving
  // between a timed-out poll and the next GET would be silently dropped).
  nextRead() {
    if (!this.pendingRead && this.reader && !this.eof) {
      this.pendingRead = this.reader.read().then(
        (res) => {
          if (res.done) {
            this.eof = true;
          }
          return res;
        },
        () => {
          this.eof = true;
          return { done: true, value: undefined };
        }
      );
    }
    return this.pendingRead;
  }

  // Serialize reads so overlapping GET / POST?piggyback=1 calls never duplicate chunks.
  pullBytes(maxBytes, waitMs) {
    const run = this.readChain.then(() => this.pullBytesLocked(maxBytes, waitMs));
    this.readChain = run.catch(() => {});
    return run;
  }

  async pullBytesLocked(maxBytes, waitMs) {
    const chunks = [];
    let total = 0;

    if (this.leftover && this.leftover.byteLength > 0) {
      if (this.leftover.byteLength <= maxBytes) {
        chunks.push(this.leftover);
        total += this.leftover.byteLength;
        this.leftover = null;
      } else {
        chunks.push(this.leftover.subarray(0, maxBytes));
        this.leftover = this.leftover.subarray(maxBytes);
        return { data: concatBytes(chunks, maxBytes), eof: false };
      }
    }

    const deadline = Date.now() + waitMs;
    while (total < maxBytes && (!this.eof || this.pendingRead)) {
      const readPromise = this.nextRead();
      if (!readPromise) break;
      const remaining = total === 0 ? Math.max(0, deadline - Date.now()) : 0;
      let timerId;
      const timer = new Promise((resolve) => {
        timerId = setTimeout(() => resolve({ timeout: true }), remaining);
      });
      const outcome = await Promise.race([readPromise, timer]);
      clearTimeout(timerId);
      if (outcome && outcome.timeout) {
        break;
      }
      this.pendingRead = null;
      if (!outcome || outcome.done) {
        this.eof = true;
        break;
      }
      const val = outcome.value;
      if (val && val.byteLength > 0) {
        const room = maxBytes - total;
        if (val.byteLength <= room) {
          chunks.push(val);
          total += val.byteLength;
        } else {
          chunks.push(val.subarray(0, room));
          this.leftover = val.subarray(room);
          total += room;
          break;
        }
      }
    }

    const hasLeftover = this.leftover && this.leftover.byteLength > 0;
    return { data: concatBytes(chunks, total), eof: this.eof && !hasLeftover && !this.pendingRead };
  }

  async closeAll() {
    this.eof = true;
    this.pendingRead = null;
    this.leftover = null;
    try {
      if (this.writer) await this.writer.close();
    } catch {}
    try {
      if (this.reader) await this.reader.cancel();
    } catch {}
    try {
      if (this.socket) await this.socket.close();
    } catch {}
    this.socket = null;
    this.writer = null;
    this.reader = null;
  }

  async fetch(request) {
    const url = new URL(request.url);
    if (request.method === "DELETE") {
      await this.closeAll();
      return new Response(null, { status: 204, headers: { "cache-control": "no-store" } });
    }

    const host = (url.searchParams.get("host") || "").trim();
    const port = Number.parseInt(url.searchParams.get("port") || "443", 10);
    if (!isAllowedTarget(host, port, this.env)) {
      return new Response("target not in allowlist", { status: 403 });
    }

    const maxBytes = clamp(url.searchParams.get("max"), DEFAULT_MAX_BYTES, 1024, HARD_MAX_BYTES);
    try {
      await this.ensureOpen(host, port);
    } catch (err) {
      return new Response(`connect failed: ${err && err.message ? err.message : String(err)}`, { status: 502 });
    }

    if (request.method === "POST") {
      const body = await readBoundedBody(request, HARD_MAX_BYTES);
      if (body === null) {
        return new Response("payload too large", { status: 413 });
      }
      if (body.byteLength > 0) {
        try {
          await this.writeChunked(body);
        } catch (err) {
          await this.closeAll();
          return new Response(`write failed: ${err && err.message ? err.message : String(err)}`, { status: 502 });
        }
      }
      const piggyback = url.searchParams.get("piggyback") === "1";
      if (!piggyback) {
        return new Response(null, {
          status: 200,
          headers: {
            "content-length": "0",
            "cache-control": "no-store",
            ...(this.eof ? { "x-relay-eof": "1" } : {}),
          },
        });
      }
      const waitMs = clamp(url.searchParams.get("wait"), 30, 0, MAX_WAIT_MS);
      const { data, eof } = await this.pullBytes(maxBytes, waitMs);
      return new Response(data, {
        status: 200,
        headers: {
          "content-type": "application/octet-stream",
          "content-length": String(data.byteLength),
          "cache-control": "no-store",
          ...(eof ? { "x-relay-eof": "1" } : {}),
        },
      });
    }

    if (request.method === "GET") {
      const waitMs = clamp(url.searchParams.get("wait"), 2000, 0, MAX_WAIT_MS);
      const { data, eof } = await this.pullBytes(maxBytes, waitMs);
      return new Response(data, {
        status: 200,
        headers: {
          "content-type": "application/octet-stream",
          "content-length": String(data.byteLength),
          "cache-control": "no-store",
          ...(eof ? { "x-relay-eof": "1" } : {}),
        },
      });
    }

    return new Response("method not allowed", { status: 405 });
  }
}

async function handleWebSocket(request, env, ctx, host, port) {
  if (!isAllowedTarget(host, port, env)) {
    return new Response("target not in allowlist", { status: 403 });
  }
  const upgrade = request.headers.get("upgrade") || "";
  if (upgrade.toLowerCase() !== "websocket") {
    return new Response("Expected Upgrade: websocket", { status: 426 });
  }
  const connector = env.EGRESS;
  if (!connector || typeof connector.connect !== "function") {
    return new Response("EGRESS binding missing", { status: 502 });
  }
  const socket = connector.connect({ hostname: host, port });
  const writer = socket.writable.getWriter();
  const reader = socket.readable.getReader();

  const pair = new WebSocketPair();
  const [client, server] = Object.values(pair);
  server.binaryType = "arraybuffer";
  server.accept();

  let writeChain = Promise.resolve();
  server.addEventListener("message", (event) => {
    const bytes =
      event.data instanceof ArrayBuffer
        ? new Uint8Array(event.data)
        : typeof event.data === "string"
        ? new TextEncoder().encode(event.data)
        : new Uint8Array(0);
    if (bytes.byteLength === 0) return;
    writeChain = writeChain
      .then(async () => {
        for (let off = 0; off < bytes.byteLength; off += WRITE_CHUNK) {
          await writer.write(bytes.subarray(off, Math.min(off + WRITE_CHUNK, bytes.byteLength)));
        }
      })
      .catch(() => {
        try { server.close(1011, "write failed"); } catch {}
      });
  });

  server.addEventListener("close", () => {
    reader.cancel().catch(() => {});
    writeChain.finally(() => {
      writer.close().catch(() => {});
      socket.close().catch(() => {});
    });
  });

  ctx.waitUntil((async () => {
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) {
          server.close(1000, "target closed");
          break;
        }
        if (value && value.byteLength > 0) {
          server.send(value);
        }
      }
    } catch {
      try { server.close(1011, "target error"); } catch {}
    } finally {
      writer.close().catch(() => {});
      socket.close().catch(() => {});
    }
  })());

  return new Response(null, { status: 101, webSocket: client });
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    if (url.pathname === "/health") {
      return new Response('{"ok":true}', { status: 200, headers: jsonHeaders() });
    }
    if (url.pathname === "/relays.json") {
      return new Response(RELAYS_JSON, { status: 200, headers: jsonHeaders() });
    }

    if (!(await checkToken(request, env))) {
      return new Response("forward: missing or wrong token", { status: 403 });
    }

    // Split-HTTP session routed to a per-session SQLite Durable Object.
    const splitMatch = /^\/s\/([a-f0-9]{16,64})$/.exec(url.pathname);
    if (splitMatch) {
      const id = env.TUNNEL.idFromName(splitMatch[1]);
      return env.TUNNEL.get(id).fetch(request);
    }

    // Standard WebSocket forward route for proxies that pass Upgrade: websocket.
    const wsMatch = /^\/connect\/([^/]+)\/(\d+)$/.exec(url.pathname);
    if (wsMatch) {
      let host;
      try {
        host = decodeURIComponent(wsMatch[1]);
      } catch {
        return new Response("bad host encoding", { status: 400 });
      }
      const port = Number.parseInt(wsMatch[2], 10);
      return handleWebSocket(request, env, ctx, host, port);
    }

    return new Response("not found", { status: 404 });
  },
};
