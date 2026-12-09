#!/usr/bin/env python3
"""Check that each call id of docs/decisions.md has one row.

  python3 -I scripts/check-callids.py [--self-test]

A row of the table "Calls made without a ruling" starts with
`| DATE | CNNNN |`. A merge of two branches that change one row can keep
both forms. A fault is a call id on two rows. The order of the ids is not
checked: the table is not in id order.

Exit 0: no fault. Exit 1: a fault, one line for each.
"""
import re
import sys

ROW = re.compile(r"^\| \d{4}-\d\d-\d\d \| (C\d+) \|")


def faults(text):
    seen = {}
    found = []
    for n, line in enumerate(text.split("\n"), 1):
        m = ROW.match(line)
        if not m:
            continue
        cid = m.group(1)
        if cid in seen:
            found.append(f"docs/decisions.md:{n}: call {cid} has a row at line {seen[cid]}")
        else:
            seen[cid] = n
    return found


def self_test():
    row = "| 2026-12-09 | C1 | text |\n"
    assert faults(row + "| 2026-12-09 | C2 | x |\n") == [], "false fault"
    assert len(faults(row + "| 2026-11-05 | C1 | old |\n")) == 1, "duplicate not found"
    assert faults("| 2026-12-09 | C1 | a |\n| 2026-12-09 | C10 | b |\n") == [], "prefix match"
    print("ok check-callids self-test")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        sys.exit(0)
    with open("docs/decisions.md", encoding="utf-8") as f:
        res = faults(f.read())
    print("\n".join(res))
    sys.exit(1 if res else 0)
