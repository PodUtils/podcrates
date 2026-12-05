#!/usr/bin/env python3
"""Write src/isprint.rs of pod-gotmpl from the UnicodeData.txt of Unicode.

  python3 -I crates/pod-gotmpl/tools/isprint.py UnicodeData.txt > crates/pod-gotmpl/src/isprint.rs

A code point is printable as in Go's `strconv.IsPrint`: its general category
is a letter, a mark, a number, a punctuation or a symbol (L, M, N, P, S), or
it is U+0020. The file of Unicode 15.0.0 (the version of Go 1.21 to 1.25):
https://www.unicode.org/Public/15.0.0/ucd/UnicodeData.txt, SHA-256
806e9aed65037197f1ec85e12be6e8cd870fc5608b4de0fffd990f689f376a73.
"""

import sys

PER_LINE = 5


def ranges(path):
    """The printable code points of the file, as sorted ranges."""
    points = []
    first = None
    with open(path, encoding="ascii") as f:
        for line in f:
            field = line.split(";")
            code, name, cat = int(field[0], 16), field[1], field[2]
            printable = cat[0] in "LMNPS" or code == 0x20
            if name.endswith(", First>"):
                first = code
                continue
            start = first if name.endswith(", Last>") else code
            first = None
            if printable:
                points.append((start, code))
    merged = []
    for lo, hi in points:
        if merged and merged[-1][1] + 1 == lo:
            merged[-1] = (merged[-1][0], hi)
        else:
            merged.append((lo, hi))
    return merged


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: isprint.py UnicodeData.txt")
    table = ranges(sys.argv[1])
    out = [
        "//! The printable code points of Go's `strconv.IsPrint` (Unicode 15.0.0):",
        "//! the general categories L, M, N, P and S, and U+0020.",
        "//!",
        "//! Generated: `python3 -I crates/pod-gotmpl/tools/isprint.py UnicodeData.txt`.",
        "//! Do not edit.",
        "",
        "/// The ranges of printable code points, sorted, each one `(first, last)`.",
        "#[rustfmt::skip]",
        "const PRINT: &[(u32, u32)] = &[",
    ]
    for i in range(0, len(table), PER_LINE):
        row = table[i : i + PER_LINE]
        out.append("    " + " ".join(f"(0x{lo:05X}, 0x{hi:05X})," for lo, hi in row))
    out += [
        "];",
        "",
        "/// Go's `strconv.IsPrint`: a letter, a mark, a number, a punctuation, a",
        "/// symbol or the ASCII space.",
        "pub fn is_print(c: char) -> bool {",
        "    let c = c as u32;",
        "    PRINT",
        "        .binary_search_by(|&(lo, hi)| {",
        "            if hi < c {",
        "                std::cmp::Ordering::Less",
        "            } else if lo > c {",
        "                std::cmp::Ordering::Greater",
        "            } else {",
        "                std::cmp::Ordering::Equal",
        "            }",
        "        })",
        "        .is_ok()",
        "}",
    ]
    print("\n".join(out))


if __name__ == "__main__":
    main()
