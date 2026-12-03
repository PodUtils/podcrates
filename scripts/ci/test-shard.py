#!/usr/bin/env python3
"""The test binaries of one shard of a job `cross` of nightly.yml.

    python3 -I scripts/ci/test-shard.py SHARDS SHARD TESTS [WEIGHTS]
    python3 -I scripts/ci/test-shard.py --self-test

TESTS has one line for each test binary: the directory of its package and
the path of the binary. WEIGHTS (default: emulated-seconds.txt beside this
script) has one line for each slow binary: its measured seconds and the
name of the binary without the hash of cargo. A binary that WEIGHTS does
not name weighs DEFAULT seconds. The binaries go to the shards from the
heaviest down, each to the shard with the least load, so that the shards
run about the same time. Prints the lines of shard SHARD (1 to SHARDS) in
their order in TESTS, and the planned seconds of each shard to stderr.
"""

from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

DEFAULT = 3
WEIGHTS = Path(__file__).resolve().parent / "emulated-seconds.txt"
HASH = re.compile(r"-[0-9a-f]{16}$")


def stem(exe: str) -> str:
    name = exe.rsplit("/", 1)[-1]
    if name.endswith(".exe"):
        name = name[:-4]
    return HASH.sub("", name)


def weights(path: Path) -> dict[str, int]:
    out: dict[str, int] = {}
    for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) != 2 or not parts[0].isdigit():
            raise ValueError(f"{path}:{n}: not 'SECONDS NAME': {line}")
        out[parts[1]] = int(parts[0])
    return out


def shards(lines: list[str], count: int, weight: dict[str, int]) -> tuple[list[list[str]], list[int]]:
    load = [0] * count
    picked: list[list[int]] = [[] for _ in range(count)]
    order = sorted(range(len(lines)), key=lambda i: (-weight.get(stem(lines[i].split()[-1]), DEFAULT), i))
    for i in order:
        k = min(range(count), key=lambda s: (load[s], s))
        load[k] += weight.get(stem(lines[i].split()[-1]), DEFAULT)
        picked[k].append(i)
    return [[lines[i] for i in sorted(p)] for p in picked], load


def self_test() -> int:
    lines = [
        "/w/crates/pod-term /t/debug/deps/modes-0123456789abcdef",
        "/w/crates/pod-offline /t/debug/deps/pairing-0123456789abcdef",
        "/w/crates/pod-iroh /t/debug/deps/road-0123456789abcdef",
        "/w/crates/pod-iroh /t/debug/deps/share-0123456789abcdef",
    ] + [f"/w/crates/pod-x /t/debug/deps/small{i}-0123456789abcdef" for i in range(10)]
    with tempfile.TemporaryDirectory() as d:
        w = Path(d) / "w.txt"
        w.write_text("# seconds\n100 modes\n60 pairing\n40 road\n40 share\n", encoding="utf-8")
        weight = weights(w)
        bad = Path(d) / "bad.txt"
        bad.write_text("modes 100\n", encoding="utf-8")
        try:
            weights(bad)
            return fail("a line of the wrong form is accepted")
        except ValueError:
            pass
    assert stem("C:/t/deps/modes-0123456789abcdef.exe") == "modes", "the stem of a binary of Windows"
    for count in (1, 2, 3, 4):
        got, load = shards(lines, count, weight)
        every = [line for shard in got for line in shard]
        if sorted(every) != sorted(lines) or len(every) != len(lines):
            return fail(f"{count} shards do not hold each binary once")
        for shard in got:
            if shard != [line for line in lines if line in shard]:
                return fail(f"{count} shards change the order of the binaries")
        if sum(load) != 100 + 60 + 40 + 40 + 10 * DEFAULT:
            return fail(f"{count} shards plan {sum(load)} s")
    got, load = shards(lines, 2, weight)
    if load != [140, 130] or lines[0] not in got[0] or lines[1] not in got[1]:
        return fail(f"2 shards plan {load}")
    got, load = shards(lines, 3, weight)
    if got[0] != [lines[0]] or load != [100, 84, 86]:
        return fail(f"3 shards plan {load}: the heaviest binary does not run alone")
    print("test-shard: self-test passed")
    return 0


def fail(why: str) -> int:
    print(f"test-shard: self-test: {why}", file=sys.stderr)
    return 1


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) not in (3, 4) or not (argv[0].isdigit() and argv[1].isdigit()):
        print(__doc__.strip().splitlines()[2].strip(), file=sys.stderr)
        return 64
    count, index = int(argv[0]), int(argv[1])
    if count < 1 or not 1 <= index <= count:
        print(f"test-shard: shard {index} of {count} does not exist", file=sys.stderr)
        return 64
    lines = [line for line in Path(argv[2]).read_text(encoding="utf-8").splitlines() if line.strip()]
    weight = weights(Path(argv[3]) if len(argv) == 4 else WEIGHTS)
    got, load = shards(lines, count, weight)
    for k, (shard, secs) in enumerate(zip(got, load), 1):
        print(f"test-shard: shard {k} of {count}: {len(shard)} binaries, {secs} s planned", file=sys.stderr)
    for line in got[index - 1]:
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
