"""The renewals of scripts/check-wire-vectors.py (T-1670), from docs/wire.md
alone: section 4, "Renewal of a pair", and section 3, "Bootstrap leases"."""

from __future__ import annotations

import base64
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import wire_ed25519 as ed  # noqa: E402
from wire_check_parts import LEASE_PREFIX, Refused, lease_refusal, lease_signed, read_lease  # noqa: E402

LIFE_MS = 259_200_000
MAX_LEGS = 8
SEED = bytes([0x42]) * 32


def b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()


def strict_json(text: str):
    """JSON of RFC 8259: no NaN, no Infinity."""
    def no_constant(name):
        raise ValueError(name)
    return json.loads(text, parse_constant=no_constant)


def whole(n) -> bool:
    return isinstance(n, int) and not isinstance(n, bool) and n >= 0


def ask_legs(text: str) -> int | None:
    """The count of legs of a body, or None for a 400."""
    if text.strip(" \t\r\n\f") == "":
        return 0
    try:
        value = strict_json(text)
    except ValueError:
        return None
    if not isinstance(value, dict):
        return None
    legs = value.get("legs", 0)
    return legs if whole(legs) and legs <= MAX_LEGS else None


def answer_refusal(v: dict) -> tuple[str | None, dict]:
    """The first check of the node that the answer fails, and its fields."""
    try:
        a = strict_json(v["text"])
    except ValueError:
        return "form", {}
    legs = a.get("legTokens", []) if isinstance(a, dict) else None
    if (not isinstance(a, dict) or not isinstance(a.get("name"), str) or not isinstance(a.get("node_token"), str)
            or not whole(a.get("expires")) or not isinstance(legs, list)
            or not all(isinstance(t, str) for t in legs)):
        return "form", {}
    if a["name"] != v["pair"]:
        return "name", a
    tok = a["node_token"]
    if not (8 <= len(tok.encode()) <= 4096 and all(0x21 <= ord(c) <= 0x7E for c in tok)):
        return "token", a
    if a["expires"] < v["expires_before"]:
        return "expires", a
    if len(legs) > v["legs"]:
        return "legs", a
    for leg in legs:
        try:
            f, _, _ = read_lease(leg)
        except Refused:
            return "leg", a
        if f["audience"] != v["host"].rstrip(".").lower() or f["target"] != f"/v1/connect/{v['pair']}":
            return "leg", a
    return None, a


def run_term(v: dict) -> list[str]:
    """The relay's state of one pair, step by step."""
    digest = lambda t: hashlib.sha256(t.encode()).digest()  # noqa: E731
    node, nxt, expires = digest(v["node_token"]), None, v["expires"]
    problems = []
    for i, s in enumerate(v["steps"]):
        given = digest(s["token"])
        if s["now"] >= expires:
            got = "ended"
        elif given == nxt:
            node, nxt, got = given, None, "ok"
        elif given == node:
            got = "ok"
        else:
            got = "forbidden"
        if got != s["then"]:
            problems.append(f"step {i}: {got}, not {s['then']}")
            continue
        if got == "ok" and s["op"] == "renew":
            nxt = digest(b64url(bytes.fromhex(s["entropy"])))
            expires = max(expires, s["now"] + LIFE_MS)
            if expires != s["expires"]:
                problems.append(f"step {i}: the end is {expires}, not {s['expires']}")
    return problems


def mint_scope(text: str) -> str | None:
    """The scope of a body of /v1/mint, or None for a 400."""
    if text.strip(" \t\r\n\f") == "":
        return "forward"
    try:
        value = strict_json(text)
    except ValueError:
        return None
    if not isinstance(value, dict):
        return None
    scope = value.get("scope", "forward")
    return scope if scope in ("forward", "bootstrap-pair") else None


def check_bootstrap(v: dict) -> list[str]:
    seed = bytes.fromhex(v["issuer_seed"])
    fields = {"issuer": ed.public(seed).hex(), "nbf": v["now"], "exp": v["now"] + 300, "nonce": v["nonce"],
              "audience": v["host"], "target": "/v1/pair"}
    signed = lease_signed(fields)
    problems = []
    if LEASE_PREFIX + b64url(signed + ed.sign(seed, signed)) != v["lease"]:
        problems.append("its fields do not encode to its lease")
    answer = f'{{"lease":"{v["lease"]}","expires":{(v["now"] + 300) * 1000},"scope":"bootstrap-pair"}}'
    if answer != v["answer"]:
        problems.append("its answer is not the page's")
    check = {"text": v["lease"], "audience": v["host"], "target": "/v1/pair", "now": v["now"]}
    got = lease_refusal(check, fields["issuer"])
    if got is not None:
        problems.append(f"its lease is refused for {got}")
    return problems


def check_renewals(v: dict) -> list[str]:
    kind = v["kind"]
    if kind == "renew-ask":
        got = ask_legs(v["text"])
        return [] if got == v["legs"] else [f"the relay reads {got} legs, not {v['legs']}"]
    if kind == "renew-ask-refused":
        got = ask_legs(v["text"])
        return [] if got is None else [f"the relay takes it with {got} legs"]
    if kind == "renew-answer-refused":
        got, _ = answer_refusal(v)
        return [] if got == v["reason"] else [f"the node refuses it for {got}, not {v['reason']}"]
    if kind == "renew-answer":
        got, a = answer_refusal(v)
        if got is not None:
            return [f"the node refuses it for {got}"]
        problems = [f"its {k} is not the vector's" for k in ("node_token", "expires") if a[k] != v[k]]
        issuer = ed.public(SEED).hex()
        for leg in a.get("legTokens", []):
            f, _, _ = read_lease(leg)
            check = {"text": leg, "audience": v["host"], "target": f"/v1/connect/{v['pair']}", "now": f["nbf"]}
            if lease_refusal(check, issuer) is not None:
                problems.append("a leg lease does not verify")
        legs = ",".join(json.dumps(t) for t in a.get("legTokens", []))
        text = (f'{{"name":{json.dumps(a["name"])},"node_token":{json.dumps(a["node_token"])},'
                f'"expires":{a["expires"]},"legTokens":[{legs}]}}')
        if text != v["text"]:
            problems.append("it is not the relay's text of its fields")
        return problems
    if kind == "term":
        return run_term(v)
    if kind == "mint-ask":
        got = mint_scope(v["text"])
        return [] if got == v["scope"] else [f"the relay reads the scope {got}, not {v['scope']}"]
    if kind == "bootstrap":
        return check_bootstrap(v)
    return [f"unknown kind {kind}"]
