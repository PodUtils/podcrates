#!/usr/bin/env python3
"""The second writer and reader of the index of a net (T-4529).

Written from docs/relay-nets.md alone, with no code of pod-relay-core: it
makes crates/pod-relay-core/vectors/net-index.json, and reads each vector
again by the rules of the page. The tests of pod-relay-core are the first
reader.

Exit codes:

    0   the file is what this script writes, and each vector gives its result
    1   a vector disagrees, each named
    2   the file could not be read. Never a pass.

Usage:
    net-index-vectors.py            check the file
    net-index-vectors.py --write    write the file
    net-index-vectors.py --plant    change one byte of each index that is
                                    taken; passes only when each is refused
"""

from __future__ import annotations

import base64
import binascii
import hashlib
import json
import re
import struct
import sys
from pathlib import Path

# The curve beside this file, also under `python -I`.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import wire_ed25519 as ed  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
FILE = ROOT / "crates" / "pod-relay-core" / "vectors" / "net-index.json"

NAMESPACE = "podssh-net-index"
MOST = 65536
MEMBERS = 512
LIFE = 400 * 86400
AHEAD = 600
EXACT = 2**53 - 1
NOW = 1793577600
LABEL = b"podssh relay key, version 1\0"


def string(raw: bytes) -> bytes:
    return struct.pack(">I", len(raw)) + raw


def b64(raw: bytes) -> str:
    return base64.b64encode(raw).decode()


def key_blob(key: bytes) -> bytes:
    return string(b"ssh-ed25519") + string(key)


def owner_id(blob: bytes) -> str:
    return hashlib.sha256(blob).hexdigest()


def signed_bytes(namespace: str, index: str, hash_name: str = "sha512") -> bytes:
    digest = hashlib.new(hash_name, index.encode()).digest()
    return b"SSHSIG" + string(namespace.encode()) + string(b"") + string(hash_name.encode()) + string(digest)


def sshsig(seed: bytes, index: str, namespace: str = NAMESPACE, hash_name: str = "sha512") -> str:
    signature = ed.sign(seed, signed_bytes(namespace, index, hash_name))
    blob = b"SSHSIG" + struct.pack(">I", 1) + string(key_blob(ed.public(seed))) + string(namespace.encode())
    blob += string(b"") + string(hash_name.encode()) + string(string(b"ssh-ed25519") + string(signature))
    return b64(blob)


# --- the reader --------------------------------------------------------


class Refused(Exception):
    """A put that the page refuses; its text is the code."""


def number(text: str, least: int) -> int:
    if not re.fullmatch(r"0|[1-9][0-9]{0,15}", text) or not least <= int(text) <= EXACT:
        raise Refused("bad_index")
    return int(text)


def hexed(text: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{64}", text):
        raise Refused("bad_index")
    return text


def read_index(text: str) -> dict:
    """The values of an index, line by line."""
    if not text.endswith("\n") or not text.isascii():
        raise Refused("bad_index")
    lines = text[:-1].split("\n")

    def take(word: str, count: int) -> list[str]:
        parts = lines.pop(0).split(" ") if lines else [""]
        if parts[0] != word or len(parts) != count + 1 or "" in parts:
            raise Refused("bad_index")
        return parts[1:]

    if take("podssh-net-index", 1) != ["1"]:
        raise Refused("bad_index")
    kind, key = take("owner", 2)
    if kind != "ssh-ed25519":
        raise Refused("key_type")
    try:
        blob = base64.b64decode(key, validate=True)
    except (binascii.Error, ValueError):
        raise Refused("bad_index") from None
    if b64(blob) != key or len(blob) != 51 or blob[:19] != key_blob(b"\0" * 32)[:19]:
        raise Refused("bad_index")
    out = {"blob": blob, "serial": number(take("serial", 1)[0], 1), "issued": number(take("issued", 1)[0], 0)}
    if lines == ["deleted"]:
        return out | {"deleted": True}
    out["expires"] = number(take("expires", 1)[0], 0)
    if not out["issued"] < out["expires"] <= out["issued"] + LIFE:
        raise Refused("bad_index")
    digest, size = take("body", 2)
    out["body"], out["size"] = hexed(digest), number(size, 1)
    members = []
    while lines:
        members.append(hexed(take("member", 1)[0]))
    if members != sorted(set(members)) or len(members) > MEMBERS:
        raise Refused("bad_index")
    return out | {"members": members, "deleted": False}


def verified(index: str, signature: str, blob: bytes) -> bool:
    try:
        raw = base64.b64decode(signature, validate=True)
    except (binascii.Error, ValueError):
        return False
    head = b"SSHSIG" + struct.pack(">I", 1) + string(blob) + string(NAMESPACE.encode()) + string(b"")
    head += string(b"sha512") + struct.pack(">I", 83) + string(b"ssh-ed25519") + struct.pack(">I", 64)
    if len(raw) != len(head) + 64 or not raw.startswith(head):
        return False
    return ed.verify(blob[19:], signed_bytes(NAMESPACE, index), raw[-64:])


def body_of(row: dict) -> bytes | None:
    if "body_zeros" in row:
        return b"\0" * row["body_zeros"]
    return None if row["body"] is None else base64.b64decode(row["body"], validate=True)


def verdict(row: dict) -> str:
    """What the page says of the put of `row`."""
    try:
        return decided(row)
    except Refused as why:
        return str(why)


def decided(row: dict) -> str:
    index, body, held, now = row["index"], body_of(row), row["held"], row["now_s"]
    if len(index) + len(body or b"") > MOST:
        raise Refused("too_large")
    read = read_index(index)
    if owner_id(read["blob"]) != row["owner"]:
        raise Refused("bad_request")
    if not verified(index, row["signature"], read["blob"]):
        raise Refused("bad_signature")
    if read["deleted"] != (body is None):
        raise Refused("bad_body")
    if body is not None and (len(body) != read["size"] or hashlib.sha256(body).hexdigest() != read["body"]):
        raise Refused("bad_body")
    if held is not None:
        if read["serial"] < held["serial"]:
            raise Refused("old_serial")
        if read["serial"] == held["serial"]:
            if hashlib.sha256(index.encode()).hexdigest() != held["digest"]:
                raise Refused("serial_conflict")
            if held["list"] or held["deleted"]:
                return "same"
    if not read["deleted"] and read["expires"] <= now:
        raise Refused("ended")
    if read["issued"] > now + AHEAD or (held is not None and read["issued"] < held["issued"]):
        raise Refused("clock")
    return "taken"


# --- the writer --------------------------------------------------------

OWNER = bytes([0x5A]) * 32
OTHER = bytes([0x5B]) * 32
BODY = b"podssh reads these bytes, and the relay does not.\n"


def member(n: int) -> str:
    return ed.public(bytes([n]) * 32).hex()


def index_of(seed: bytes = OWNER, serial=7, issued=NOW, expires=NOW + 90 * 86400, body=BODY, members=(1, 2), **more):
    lines = [
        f"podssh-net-index {more.get('version', 1)}",
        more.get("owner", f"owner ssh-ed25519 {b64(key_blob(ed.public(seed)))}"),
        f"serial {serial}",
        f"issued {issued}",
    ]
    if more.get("deleted"):
        return "\n".join(lines + ["deleted"]) + "\n"
    lines += [f"expires {expires}", f"body {hashlib.sha256(body).hexdigest()} {len(body)}"]
    return "\n".join(lines + [f"member {m}" for m in sorted(member(n) for n in members)]) + "\n"


def held_of(index: str, listed=True) -> dict:
    read = read_index(index)
    return {
        "serial": read["serial"], "issued": read["issued"], "digest": hashlib.sha256(index.encode()).hexdigest(),
        "deleted": read["deleted"], "list": listed and not read["deleted"],
    }


def put_rows() -> list[dict]:
    rows = []

    def add(name, want, index, held=None, now=NOW, signer=OWNER, signature=None, owner=OWNER, **body):
        row = {"name": name, "want": want, "owner": owner_id(key_blob(ed.public(owner))), "now_s": now, "held": held,
               "index": index, "signature": signature or sshsig(signer, index)}
        rows.append(row | (body or {"body": b64(BODY)}))

    good = index_of()
    lines = good.split("\n")
    seven = held_of(good)
    gone = index_of(serial=8, deleted=True)

    add("a first list", "taken", good)
    add("a list with no member", "taken", index_of(members=()))
    add("a list of the longest life", "taken", index_of(expires=NOW + LIFE))
    add("a list with the largest numbers", "taken", index_of(serial=EXACT))
    add("a higher serial", "taken", index_of(serial=8, members=(1, 3)), seven)
    add("the same list again", "same", good, seven)
    add("the same list again after its end", "same", good, seven, now=NOW + 91 * 86400)
    add("the same list after the relay dropped it", "taken", good, held_of(good, listed=False))
    add("an issue 600 s ahead of the relay", "taken", index_of(issued=NOW + 600))
    add("a deletion", "taken", gone, seven, body=None)
    add("a deletion at a relay that knows no list", "taken", gone, body=None)
    add("the same deletion again", "same", gone, held_of(gone), body=None)
    add("a list after a deletion", "taken", index_of(serial=9), held_of(gone))

    add("an older serial", "old_serial", index_of(serial=6), seven)
    add("an older serial after a deletion", "old_serial", good, held_of(gone))
    add("an older serial after the list was dropped", "old_serial", index_of(serial=6), held_of(good, listed=False))
    add("another list of the same serial", "serial_conflict", index_of(members=(1, 3)), seven)
    add("a list of the serial of a deletion", "serial_conflict", index_of(serial=8), held_of(gone))
    add("a list that ends now", "ended", good, now=NOW + 90 * 86400)
    add("an issue 601 s ahead of the relay", "clock", index_of(issued=NOW + 601))
    add("an issue before that of the last serial", "clock", index_of(serial=8, issued=NOW - 1), seven)

    add("the signature of another key", "bad_signature", good, signer=OTHER)
    add("a signature in the namespace of the document", "bad_signature", good,
        signature=sshsig(OWNER, good, "podssh-net"))
    add("a signature with the hash sha256", "bad_signature", good, signature=sshsig(OWNER, good, NAMESPACE, "sha256"))
    add("a signature of another index", "bad_signature", good, signature=sshsig(OWNER, index_of(serial=8)))
    raw = base64.b64decode(sshsig(OWNER, good))
    add("a signature with one byte more", "bad_signature", good, signature=b64(raw + b"\0"))
    more = int.from_bytes(raw[-32:], "little") + ed.L
    add("a signature whose S is not reduced", "bad_signature", good, signature=b64(raw[:-32] + more.to_bytes(32, "little")))

    add("a body with one byte changed", "bad_body", good, body=b64(BODY[:-1] + b"!"))
    add("a list with no body", "bad_body", good, body=None)
    add("a deletion with a body", "bad_body", gone)
    add("an index and a body of 65537 bytes", "too_large", good, body_zeros=MOST + 1 - len(good))
    add("an OWNER of another key", "bad_request", good, owner=OTHER)
    rsa = "owner ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAAAAwEAAQ=="
    add("an owner with an RSA key", "key_type", index_of(owner=rsa))

    def bad(name, index):
        add(name, "bad_index", index)

    bad("another version", index_of(version=2))
    bad("a CR before each LF", good.replace("\n", "\r\n"))
    bad("no LF at the end", good[:-1])
    bad("an empty line at the end", good + "\n")
    bad("two spaces", good.replace("serial 7", "serial  7"))
    bad("a space at the end of a line", good.replace("serial 7\n", "serial 7 \n"))
    bad("a comment after the owner's key", good.replace("\nserial", " me@host\nserial"))
    bad("an owner's key that is one byte short", good.replace(lines[1], lines[1][:-1] + "="))
    bad("the serial 0", index_of(serial=0))
    bad("a serial with a leading zero", good.replace("serial 7", "serial 07"))
    bad("a serial with a sign", good.replace("serial 7", "serial +7"))
    bad("a serial past 2^53 - 1", index_of(serial=EXACT + 1))
    bad("an end at the issue", index_of(expires=NOW))
    bad("a life of 400 days and 1 s", index_of(expires=NOW + LIFE + 1))
    bad("two lines in the other order", "\n".join([*lines[:3], lines[4], lines[3], *lines[5:]]))
    bad("no line of the body", "\n".join([*lines[:5], *lines[6:]]))
    bad("a body of 0 bytes", index_of(body=b""))
    bad("the members in the other order", "\n".join([*lines[:6], lines[7], lines[6], ""]))
    bad("a member two times", "\n".join([*lines[:7], lines[6], lines[7], ""]))
    bad("a member in upper case", good.replace(lines[6], "member " + lines[6][7:].upper()))
    bad("a member with 63 digits", good.replace(lines[7], lines[7][:-1]))
    bad("a line that the version does not have", good + "note x\n")
    bad("a deletion with a member", gone + lines[6] + "\n")
    bad("a byte that is not ASCII", good.replace("serial 7", "serial 7\u00a0"))
    return rows


def proof_row(name: str, n: int, host: str, path: str) -> dict:
    seed, challenge = bytes([n]) * 32, "c1.1793577900000.AAAAAAAAAAAAAAAAAAAAAA.made-up"
    message = LABEL + host.encode() + b"\0" + path.encode() + b"\0" + challenge.encode()
    return {"name": name, "seed": seed.hex(), "key": ed.public(seed).hex(), "host": host, "path": path,
            "challenge": challenge, "message": message.hex(), "signature": b64(ed.sign(seed, message))}


def document() -> dict:
    owners = [("the owner of the vectors", OWNER), ("another owner", OTHER)]
    ids = [{"name": name, "seed": seed.hex(), "type": "ssh-ed25519", "key": b64(key_blob(ed.public(seed))),
            "id": owner_id(key_blob(ed.public(seed)))} for name, seed in owners]
    base = f"/v1/net/{ids[0]['id']}"
    return {
        "part": "net-index", "version": 1,
        "about": "The index of a net and the put of it (docs/relay-nets.md); scripts/net-index-vectors.py writes it.",
        "owner_ids": ids,
        "proofs": [
            proof_row("a member reads the list", 1, "relay.example", f"{base}/get"),
            proof_row("a member asks for a leg, at a port", 1, "relay.example:8443", f"{base}/leg/{member(2)}"),
        ],
        "puts": put_rows(),
    }


def text_of(doc: dict) -> str:
    return json.dumps(doc, indent=2) + "\n"


def main(argv: list[str]) -> int:
    if argv[1:] not in ([], ["--write"], ["--plant"]):
        print(__doc__.strip().split("\n\n")[-1], file=sys.stderr)
        return 2
    problems = ed.self_test()
    fresh = text_of(document())
    if argv[1:] == ["--write"]:
        FILE.write_text(fresh, encoding="utf-8", newline="\n")
    try:
        text = FILE.read_text(encoding="utf-8")
        doc = json.loads(text)
    except (OSError, ValueError) as e:
        print(f"net-index-vectors: cannot read: {e}", file=sys.stderr)
        return 2
    if argv[1:] == ["--plant"]:
        taken = [r for r in doc["puts"] if r["want"] in ("taken", "same")]
        missed = [r["name"] for r in taken if verdict(r | {"index": r["index"].replace("serial ", "serial 1", 1)})
                  in ("taken", "same")]
        for name in missed:
            print(f"net-index-vectors: MISSED: {name}")
        print(f"net-index-vectors: {len(taken) - len(missed)} of {len(taken)} changed indexes refused")
        return 1 if missed or not taken else 0
    if text != fresh:
        problems.append("the file is not what --write gives")
    for row in doc["puts"]:
        got = verdict(row)
        if got != row["want"]:
            problems.append(f"{row['name']}: {got}, not {row['want']}")
    names = [r["name"] for r in doc["puts"]]
    problems += [f"two vectors have the name {n!r}" for n in sorted({n for n in names if names.count(n) > 1})]
    for p in problems:
        print(f"net-index-vectors: {p}")
    print(f"net-index-vectors: {len(names)} puts, {len(doc['proofs'])} proofs: "
          + ("ok" if not problems else f"{len(problems)} problems"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
