#!/usr/bin/env python3
"""List the public structs and functions whose public form changed.

  python3 -I scripts/check-api-fields.py [OLD [NEW]] [--self-test]

OLD and NEW are git revisions. OLD is the last tag (version order) and NEW
is HEAD when not given. The script reads `crates/*/src/**/*.rs` of each
revision and parses each `pub struct NAME { ... }` item. It prints one line
for each struct that gained, lost or retyped a `pub` field, or that gained
or lost `#[non_exhaustive]`, and one line for each `pub fn` whose
signature changed (the arguments, the return type, the bounds):

  pod-egress src/wisp.rs Connect: gained `login`
  pod-core src/names.rs fn check_node_name: `(name: &str) -> Result<(), String>` is now `(name: &str) -> Result<(), NameError>`

A release puts these lines in the section of the breaking changes of its
notes (`docs/maintenance.md`, "A release"). The parse is of the source, not
of the resolved API: a struct in a private module is listed too, a field
of a macro is not read, and a struct that moves to another file shows as
lost and gained. The functions of one name in one file (methods of two
types) are compared as one set. A change of behaviour with no change of a
signature is not found: the notes give it by hand.

--self-test runs the parsers and the compares on texts with a planted
field and a planted signature.

Exit 0: the lines (or none) are printed. Exit 2: a bad revision.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HEAD = re.compile(r"\bpub\s+struct\s+(\w+)\s*(?:<[^{;(]*>)?\s*(?:where[^{;(]*)?([{;(])")
ATTRS = re.compile(r"(?:#\s*\[[^\]]*\]\s*)*$")


def blank(src: str) -> str:
    """Remove comments and the content of strings, keep the other bytes."""
    out, i, n = [], 0, len(src)
    while i < n:
        two = src[i : i + 2]
        if two == "//":
            while i < n and src[i] != "\n":
                i += 1
        elif two == "/*":
            depth = 0
            while i < n:
                if src.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif src.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                    if depth == 0:
                        break
                else:
                    i += 1
            out.append(" ")
        elif src[i] == '"' or (src[i] == "r" and re.match(r'r#*"', src[i:])):
            m = re.match(r'r(#*)"', src[i:])
            if m:
                end = src.find('"' + m.group(1), i + m.end())
                i = n if end < 0 else end + 1 + len(m.group(1))
            else:
                i += 1
                while i < n and src[i] != '"':
                    i += 2 if src[i] == "\\" else 1
                i += 1
            out.append('""')
        elif src[i] == "'" and re.match(r"'(\\.[^']*|[^\\'])'", src[i:]):
            i += re.match(r"'(\\.[^']*|[^\\'])'", src[i:]).end()
            out.append("''")
        else:
            out.append(src[i])
            i += 1
    return "".join(out)


def split_fields(body: str) -> list[str]:
    parts, depth, cur = [], 0, []
    body = body.replace("->", "")
    for ch in body:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    parts.append("".join(cur))
    return parts


def structs(src: str) -> dict[str, tuple[dict[str, str], bool]]:
    """Each braced `pub struct`: name -> (public fields name -> type, non_exhaustive)."""
    text = blank(src)
    found = {}
    for m in HEAD.finditer(text):
        if m.group(2) != "{":
            continue
        i, depth = m.end(), 1
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        fields = {}
        for part in split_fields(text[m.end() : i - 1]):
            part = re.sub(r"#\s*\[[^\]]*\]", " ", part).strip()
            f = re.match(r"pub\s+(\w+)\s*:\s*(.*)$", part, re.S)
            if f:
                fields[f.group(1)] = " ".join(f.group(2).split())
        before = text[: m.start()]
        attrs = ATTRS.search(before).group(0)
        found[m.group(1)] = (fields, "non_exhaustive" in attrs)
    return found


FN = re.compile(r"\bpub\s+(?:(?:const|async|unsafe|extern\s*(?:\"\")?)\s+)*fn\s+(\w+)")


def fns(src: str) -> dict[str, tuple[str, ...]]:
    """Each `pub fn`: name -> its sorted signatures (generics, arguments, return, bounds)."""
    text = blank(src)
    found: dict[str, list[str]] = {}
    for m in FN.finditer(text):
        i, depth = m.end(), 0
        while i < len(text):
            ch = text[i]
            if ch in "([<":
                depth += 1
            elif ch in ")]" or (ch == ">" and text[i - 1] != "-"):
                depth -= 1
            elif ch in "{;" and depth <= 0:
                break
            i += 1
        found.setdefault(m.group(1), []).append(" ".join(text[m.end() : i].split()))
    return {k: tuple(sorted(v)) for k, v in found.items()}


def compare_fns(old: dict, new: dict) -> list[str]:
    """The lines for the functions in both maps (key -> signatures)."""
    lines = []
    for key in sorted(old.keys() & new.keys()):
        if old[key] != new[key]:
            was, now = " | ".join(old[key]), " | ".join(new[key])
            lines.append(f"{key[0]} {key[1]} fn {key[2]}: `{was}` is now `{now}`")
    return lines


def compare(old: dict, new: dict) -> list[str]:
    """The lines for the structs in both maps (key -> (fields, non_exhaustive))."""
    lines = []
    for key in sorted(old.keys() & new.keys()):
        (of, on), (nf, nn) = old[key], new[key]
        notes = []
        if nf.keys() - of.keys():
            notes.append("gained " + ", ".join(f"`{f}`" for f in sorted(nf.keys() - of.keys())))
        if of.keys() - nf.keys():
            notes.append("lost " + ", ".join(f"`{f}`" for f in sorted(of.keys() - nf.keys())))
        retyped = sorted(f for f in of.keys() & nf.keys() if of[f] != nf[f])
        if retyped:
            notes.append("retyped " + ", ".join(f"`{f}`" for f in retyped))
        if nn and not on:
            notes.append("gained `#[non_exhaustive]`")
        if on and not nn:
            notes.append("lost `#[non_exhaustive]`")
        if notes:
            lines.append(f"{key[0]} {key[1]} {key[2]}: " + "; ".join(notes))
    return lines


def git(*args: str, data: bytes | None = None) -> bytes:
    r = subprocess.run(["git", "-C", str(ROOT), *args], input=data, capture_output=True)
    if r.returncode:
        raise SystemExit(f"check-api-fields: git {' '.join(args)}: {r.stderr.decode().strip()}")
    return r.stdout


def tree(rev: str) -> tuple[dict, dict]:
    """At a revision: (crate, path in src, name) -> (fields, non_exhaustive),
    and (crate, path in src, name) -> the signatures of the `pub fn`."""
    names = git("ls-tree", "-r", "--name-only", rev, "--", "crates").decode().split("\n")
    paths = [p for p in names if re.match(r"crates/[^/]+/src/.*\.rs$", p)]
    out, funcs = {}, {}
    for p in paths:
        _, crate, _, rest = p.split("/", 3)
        src = git("show", f"{rev}:{p}").decode("utf-8", "replace")
        for name, value in structs(src).items():
            out[(crate, "src/" + rest, name)] = value
        for name, value in fns(src).items():
            funcs[(crate, "src/" + rest, name)] = value
    return out, funcs


def last_tag() -> str:
    tags = git("tag", "--sort=-version:refname").decode().split()
    if not tags:
        raise SystemExit("check-api-fields: no tag")
    return tags[0]


def self_test() -> int:
    old = """
    /// doc { pub x: u8, }
    #[derive(Debug)]
    pub struct Connect<'a> { pub url: String, pub(crate) hid: u8, pub map: HashMap<u8, Vec<u8>>, f: fn(u8) -> u8 }
    pub struct Same { pub a: u8 }
    pub struct Tuple(pub u8);
    pub struct Gone { pub a: u8 }
    const S: &str = "pub struct Fake { pub z: u8 }"; // pub struct Fake2 { pub z: u8 }
    """
    new = """
    #[derive(Debug)]
    #[non_exhaustive]
    pub struct Connect<'a> {
        pub url: String,
        #[allow(dead_code)]
        pub login: Option<String>,
        pub(crate) hid: u8,
        pub map: HashMap<u8, Vec<u8>>,
        f: fn(u8) -> u8,
    }
    pub struct Same { pub a: u8, b: u8 }
    pub struct Tuple(pub u8, pub u8);
    """
    o, n = structs(old), structs(new)
    ok = True

    def expect(name, got, want):
        nonlocal ok
        if got != want:
            ok = False
            print(f"FAIL {name}: got {got!r}, want {want!r}")
        else:
            print(f"ok {name}")

    expect("fields", o["Connect"][0], {"url": "String", "map": "HashMap<u8, Vec<u8>>"})
    expect("skips", sorted(o), ["Connect", "Gone", "Same"])
    expect("non_exhaustive", (o["Connect"][1], n["Connect"][1]), (False, True))
    key = lambda d: {("c", "src/a.rs", k): v for k, v in d.items()}
    expect(
        "compare",
        compare(key(o), key(n)),
        ["c src/a.rs Connect: gained `login`; gained `#[non_exhaustive]`"],
    )
    retyped = structs("pub struct Same { pub a: u16 }")
    expect("retyped", compare(key(o), key(retyped)), ["c src/a.rs Same: retyped `a`"])
    lost = structs("pub struct Same {}")
    expect("lost", compare(key(o), key(lost)), ["c src/a.rs Same: lost `a`"])
    expect("none", compare(key(o), key(o)), [])
    old_fn = """
    pub fn check(name: &str) -> Result<(), String> { "pub fn fake() {}" }
    pub(crate) fn hidden(a: u8) {}
    pub fn bound<F: Fn(u8) -> u8>(f: F) -> impl Iterator<Item = u8> where F: Clone;
    impl A { pub fn new() -> A { A } }
    impl B { pub fn new() -> B { B } }
    pub const fn same(x: [u8; 2]) -> u8 { x[0] }
    """
    new_fn = """
    // pub fn check(name: &str) -> u8
    pub fn check(name: &str) -> Result<(), NameError> {
        todo!()
    }
    pub(crate) fn hidden(a: u16) {}
    pub fn bound<F: Fn(u8) -> u8>(f: F) -> impl Iterator<Item = u8> where F: Clone;
    impl A { pub fn new() -> A { A } }
    impl B { pub fn new(x: u8) -> B { B } }
    pub const fn same(x: [u8; 2]) -> u8 { x[0] }
    """
    fo, fn_ = fns(old_fn), fns(new_fn)
    expect("fn names", sorted(fo), ["bound", "check", "new", "same"])
    expect("fn bound", fo["bound"], ("<F: Fn(u8) -> u8>(f: F) -> impl Iterator<Item = u8> where F: Clone",))
    expect(
        "fn compare",
        compare_fns(key(fo), key(fn_)),
        [
            "c src/a.rs fn check: `(name: &str) -> Result<(), String>` is now `(name: &str) -> Result<(), NameError>`",
            "c src/a.rs fn new: `() -> A | () -> B` is now `() -> A | (x: u8) -> B`",
        ],
    )
    expect("fn none", compare_fns(key(fo), key(fo)), [])
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    revs = [a for a in argv if not a.startswith("-")]
    if len(revs) > 2 or len(revs) != len(argv):
        print(__doc__)
        return 2
    old = revs[0] if revs else last_tag()
    new = revs[1] if len(revs) > 1 else "HEAD"
    (os_, of), (ns, nf) = tree(old), tree(new)
    for line in compare(os_, ns) + compare_fns(of, nf):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
