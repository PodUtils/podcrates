#!/usr/bin/env python3
"""Check that no tracked text file holds a git conflict marker.

  python3 -I scripts/check-markers.py [--self-test]

A merge that is committed with `git commit -a` can keep the lines
`<<<<<<< HEAD` and `>>>>>>> BRANCH` in a file. A fault is a line that
starts with `<<<<<<< ` or `>>>>>>> `. A lone `=======` is a markdown
underline and is not a fault. Binary files are skipped.

Exit 0: no fault. Exit 1: a fault, one line for each.
"""
import subprocess
import sys

MARKS = (b"<<<<<<< ", b">>>>>>> ")


def faults(name, data):
    if b"\0" in data[:8192]:
        return []
    return [
        f"{name}:{n}: git conflict marker"
        for n, line in enumerate(data.split(b"\n"), 1)
        if line.startswith(MARKS)
    ]


def scan():
    out = subprocess.run(["git", "ls-files", "-z"], capture_output=True, check=True).stdout
    found = []
    for raw in out.split(b"\0"):
        if not raw:
            continue
        name = raw.decode()
        try:
            with open(name, "rb") as f:
                found += faults(name, f.read())
        except OSError:
            pass  # a deleted or special file has no text
    return found


def self_test():
    bad = b"a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> w\n"
    assert len(faults("f", bad)) == 2, "markers not found"
    assert faults("f", b"Title\n=======\ntext <<<<<<< x\n") == [], "false fault"
    assert faults("f", b"\0\n<<<<<<< HEAD\n") == [], "binary not skipped"
    print("ok check-markers self-test")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        sys.exit(0)
    res = scan()
    print("\n".join(res))
    sys.exit(1 if res else 0)
