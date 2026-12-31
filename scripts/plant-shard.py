#!/usr/bin/env python3
"""The plants of one shard of plants.yml.

    python3 scripts/plant-shard.py SHARDS SHARD

Keep groups together when they fit in one share of the total time.
Split a larger group into equal parts so that its builds can run in parallel.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

DIR = Path(__file__).resolve().parent / "plants"


# Mean seconds per plant in run 52840708470, rounded to whole seconds.
SECONDS = {
    "acme": 10, "actions": 4, "agent": 1, "alloc": 39, "beneath": 1,
    "cloudflare": 18, "confine": 8, "control": 7, "core": 7, "derp": 38,
    "devtunnel": 13, "dns": 8, "e2e": 26, "egress": 15, "enter": 18,
    "extract": 5, "files": 5, "fuzz": 242, "gotmpl": 7, "guest": 8,
    "gzip": 1, "hold": 6, "hostprobe": 7, "identity": 11, "incus": 10,
    "install": 1, "job": 5, "lab": 16, "link": 20, "lint": 11,
    "manual": 3, "netlab": 3, "netstack": 11, "network": 4, "oci": 8,
    "offline": 6, "opentunnel": 14, "piping": 13, "proxy": 19, "qga": 4,
    "record": 2, "relay": 24, "release": 10, "rootfs": 4, "services": 11,
    "session": 12, "static": 221, "supervise": 13, "term": 6, "testkit": 8,
    "tls": 7, "tpm": 3, "transit": 11, "trial": 7, "turn": 14,
    "udf": 5, "unit": 4, "warp": 14, "wg": 4, "workflows": 1,
    "wormhole": 22, "ws": 11,
}


def groups() -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for f in sorted(DIR.glob("*.plant")):
        group = f.stem
        for line in f.read_text(encoding="utf-8").splitlines():
            if line.startswith("GROUP="):
                group = line.split("=", 1)[1].strip().strip("'\"") or f.stem
        out.setdefault(group, []).append(f.stem)
    return out


def shards(count: int) -> list[list[str]]:
    grouped = groups()
    costs = {g: len(ids) * SECONDS.get(g, 10) for g, ids in grouped.items()}
    share = max(1, math.ceil(sum(costs.values()) / count))
    parts = []
    for group, ids in grouped.items():
        size = math.ceil(len(ids) / math.ceil(costs[group] / share))
        for start in range(0, len(ids), size):
            part = ids[start:start + size]
            parts.append((len(part) * SECONDS.get(group, 10), part))
    load = [0] * count
    picked = [[] for _ in range(count)]
    for seconds, ids in sorted(parts, key=lambda part: (-part[0], part[1][0])):
        index = min(range(count), key=load.__getitem__)
        load[index] += seconds
        picked[index].extend(ids)
    return [sorted(ids) for ids in picked]


def main(argv: list[str]) -> int:
    if len(argv) != 2 or not all(a.isdigit() for a in argv):
        print(__doc__.strip().splitlines()[2].strip(), file=sys.stderr)
        return 64
    count, index = int(argv[0]), int(argv[1])
    if count < 1 or index >= count:
        print(f"plant-shard: shard {index} of {count} does not exist", file=sys.stderr)
        return 64
    print(" ".join(shards(count)[index]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
