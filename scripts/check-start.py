"""Compare two directories of binaries. Run from the workspace on Linux."""

import json
import subprocess
import sys
from ipaddress import IPv6Address
from itertools import combinations
from pathlib import Path


# These cases do not start a server or run a payload.
SMALL = {
    "podportal": ["status --json", "status --json --socket missing", "check-owner missing"],
    "podrelay": ["pair --help", "conform --help", "docs", "mint --life bad"],
    "podlab": ["list", "check", "run", "run --expect-exit bad"],
    "pod-release": ["sums missing", "verify", "index missing", "verify --repo x --identity y"],
    "pod-trial": ["run", "check missing out"],
}
OTHER = {
    "pod-harness": ["--data", "--archive"],
    "pod-services-watch": ["--file missing", "--service"],
    "pod-todo": ["next", "next --wrong", "set --help"],
    "pod-fake-github": ["--listen", "--hook"],
    "pod-fake-githome": ["serve --wrong", "source --wrong", "source"],
}


def run(directory, program, args, env=()):
    result = subprocess.run(
        [program, *args], executable=directory / program, env={"LC_ALL": "C", **dict(env)},
        stdin=subprocess.DEVNULL, capture_output=True, timeout=10,
    )
    if result.returncode < 0 or result.returncode == 101:
        raise SystemExit(f"{program} {args} crashed")
    return result.returncode, result.stdout, result.stderr


def rule_refusals(program, command):
    path = tuple(command["path"])
    flags = {"--" + f["long"]: f for f in command["flags"] if f["long"]}
    samples = {"--kill-hung": "2s", "--network-literal": str(IPv6Address(1))}
    for rule in command["rules"]:
        if rule["rule"] == "needs":
            selections = [(rule["flag"],)]
        else:
            selections = list(combinations(rule["flags"], 2))
            if rule.get("required"):
                selections.append(())
        for names in selections:
            words = list(path)
            if program == "pod-release" and path in [("verify",), ("sums",)]:
                words.append("missing")
                if path == ("verify",) and "--all" in names:
                    words.extend(("--identity", "sample"))
            if program == "podlab" and path == ("check",):
                words.append("sample")
            for name in names:
                if name in flags:
                    words.append(name)
                    if flags[name]["value"] is not None:
                        words.append(rule.get("value") or samples.get(name, "1"))
                else:
                    words.append("sample")
            if program == "podlab" and path == ("run",):
                words.extend(("sample", "--", "sample"))
            yield tuple(words)


def cases(before, program):
    for line in ["-V", "--version", "-h", "--help", "--wrong", "man --no-pager"]:
        yield tuple(line.split())
    if program in OTHER:
        for line in OTHER[program]:
            yield tuple(line.split())
        return
    for line in SMALL[program]:
        yield tuple(line.split())
    yield ()
    yield ("man", "--no-pager", "--json")
    yield ("man", "--no-pager", "--roff")
    yield ("man", "--json", "--roff")
    yield ("man", "--no-pager", "unknown-section")
    yield (b"\xff",)
    # Derive the cases from the original so a missing command fails the check.
    code, data, _ = run(before, program, ["man", "--no-pager", "--json"])
    if code:
        raise SystemExit(f"cannot read the manual of {program}")
    for command in json.loads(data)["commands"]:
        path = tuple(command["path"])
        yield from rule_refusals(program, command)
        for words in [path, *(path[:-1] + (alias,) for alias in command["aliases"])]:
            for help_args in [(*words, "-h"), (*words, "--help"), ("help", *words)]:
                yield help_args
                yield (*help_args, "--json")
            yield (*words, "--wrong")
            yield (*words, "--version")
            if words:
                yield (*words[:-1], words[-1] + "x")
                yield ("man", "--no-pager", *words)
        for flag in command["flags"]:
            name = flag["long"]
            if not name or name.startswith("podlab-"):
                continue  # The private child switches dispatch before clap.
            yield (*path, "--" + name + "x")
            yield (*path, "--" + name + "=bad", "--wrong")
            if flag["value"] is not None:
                yield (*path, "--" + name)


def main(before, after):
    for program in [*SMALL, *OTHER]:
        lines = dict.fromkeys((args, ()) for args in cases(before, program))
        if program == "podrelay":
            # Render the unit without opening any of its credential files.
            for key in ("TLS_KEY", "IROH_SECRET", "FORWARD_SECRET", "COVER_ISSUER_KEY", "DERP_KEYS_TOKEN"):
                variable = f"PODRELAY_{key}_FILE"
                for rest in [(), ("--iroh-open",)]:
                    lines[(("print-unit", "--name", "sample", *rest), ((variable, "/missing"),))] = None
        for args, env in lines:
            old = run(before, program, args, env)
            new = run(after, program, args, env)
            for field, a, b in zip(("exit", "stdout", "stderr"), old, new):
                if a != b:
                    variables = ", ".join(name for name, _ in env)
                    raise SystemExit(f"{program} {args} {variables}: {field} differs")
        print(f"{program}: {len(lines)} lines agree")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: check-start.py BEFORE AFTER")
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
