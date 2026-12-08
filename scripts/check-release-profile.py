#!/usr/bin/env python3
"""Check the size profiles of each Cargo manifest of the repository.

  python3 -I scripts/check-release-profile.py [--self-test]

A profile that sets `opt-level` to "s" or "z" makes the AES-GCM seal of the
pure provider of `pod-tls` about 40 times slower, as each block calls the
`memcpy` of musl. Such a profile must set `opt-level = 3` for each crate of
CRATES, in `[profile.NAME.package.CRATE]` (docs/design.md, section 7). The
root `[profile.release]` must keep `opt-level = 3`.

The scan reads each `Cargo.toml` under the root, but not in `vendor/`, in a
directory named `target`, or in a directory whose name starts with `.`. A
scan that reads no manifest is a fault.

--self-test runs the check on temporary trees with planted faults. It exits
0 only when the check finds each fault and passes the control tree.

Exit 0: no fault. Exit 1: a fault, one line for each.
"""

import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SMALL = {"s", "z"}
CRATES = [
    "pod-tls", "aes", "aes-gcm", "ctr", "ghash", "polyval", "chacha20", "poly1305",
    "chacha20poly1305", "cipher", "universal-hash", "aead", "inout", "crypto-common",
    "hybrid-array",
]


def manifests(root: Path) -> list[Path]:
    out = []
    stack = [root]
    while stack:
        here = stack.pop()
        for entry in here.iterdir():
            if entry.is_dir() and not entry.is_symlink():
                skip = entry.name == "target" or entry.name.startswith(".")
                if here == root and entry.name == "vendor":
                    skip = True
                if not skip:
                    stack.append(entry)
            elif entry.name == "Cargo.toml" and entry.is_file():
                out.append(entry)
    return sorted(out)


def opt_level(profiles: dict, name: str, seen: tuple = ()):
    """The opt-level of a profile, as it inherits one; None when unset."""
    profile = profiles.get(name)
    if not isinstance(profile, dict) or name in seen:
        return None
    if "opt-level" in profile:
        return profile["opt-level"]
    parent = profile.get("inherits")
    return opt_level(profiles, parent, seen + (name,)) if parent else None


def check_manifest(path: Path, rel: str, is_root: bool) -> list[str]:
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as e:
        return [f"{rel}: cannot read: {e}"]
    profiles = data.get("profile", {})
    faults = []
    if is_root and opt_level(profiles, "release") != 3:
        faults.append(f"{rel}: [profile.release] must set opt-level = 3")
    for name, profile in profiles.items():
        if not isinstance(profile, dict):
            continue
        small = opt_level(profiles, name)
        if small not in SMALL:
            continue
        packages = profile.get("package", {})
        missing = []
        for crate in CRATES:
            level = packages.get(crate, {}).get("opt-level") if isinstance(packages.get(crate), dict) else None
            if level != 3:
                missing.append(crate)
        if missing:
            faults.append(
                f"{rel}: [profile.{name}] sets opt-level = {small!r}; "
                f"[profile.{name}.package.CRATE] opt-level = 3 is missing for: {', '.join(missing)}"
            )
    return faults


def check(root: Path) -> list[str]:
    files = manifests(root)
    if not files:
        return ["no Cargo.toml read: the scan read too little to pass"]
    faults = []
    for path in files:
        rel = path.relative_to(root).as_posix()
        faults += check_manifest(path, rel, path.parent == root)
    return faults


def self_test() -> int:
    root_ok = "[workspace]\n[profile.release]\nopt-level = 3\n"
    z = '[profile.release]\nopt-level = "z"\n'
    overrides = "".join(f"[profile.release.package.{c}]\nopt-level = 3\n" for c in CRATES)
    short = overrides.replace("[profile.release.package.aes]\nopt-level = 3\n", "")
    at_two = overrides.replace("opt-level = 3", "opt-level = 2", 1)
    # (label, text of the root manifest, text of a member manifest or None, must fail)
    cases = [
        ("control", root_ok, None, False),
        ("member at 3", root_ok, "[profile.release]\nopt-level = 3\n", False),
        ("member z with overrides", root_ok, z + overrides, False),
        ("member z without overrides", root_ok, z, True),
        ("member z with one override short", root_ok, z + short, True),
        ("member z with an override at 2", root_ok, z + at_two, True),
        ("member s through inherits", root_ok, '[profile.dist]\ninherits = "release"\nopt-level = "s"\n', True),
        ("root z with overrides", z + overrides, None, True),
        ("root release at 2", "[workspace]\n[profile.release]\nopt-level = 2\n", None, True),
        ("root release unset", "[workspace]\n", None, True),
    ]
    bad = 0
    for label, root_text, member, must_fail in cases:
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "Cargo.toml").write_text(root_text, encoding="utf-8")
            if member is not None:
                (Path(tmp) / "tool").mkdir()
                (Path(tmp) / "tool" / "Cargo.toml").write_text(member, encoding="utf-8")
            failed = bool(check(Path(tmp)))
        ok = failed == must_fail
        print(("ok " if ok else "FAIL ") + label)
        bad += not ok
    with tempfile.TemporaryDirectory() as tmp:
        failed = bool(check(Path(tmp)))
    print(("ok " if failed else "FAIL ") + "no manifest")
    bad += not failed
    return 1 if bad else 0


def main() -> int:
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if sys.argv[1:]:
        print(__doc__)
        return 2
    faults = check(ROOT)
    for line in faults:
        print(f"check-release-profile: {line}")
    if not faults:
        print("check-release-profile: ok")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
