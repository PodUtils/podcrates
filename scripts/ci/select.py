"""Select CI jobs from the changes since a successful main push."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

FULL = {"test", "check-os", "fuzz-test", "static", "wasm", "install"}
ROOTS = {
    "static": {"static-probe", "static-probe-lean", "pod-lab", "pod-testkit",
               "pod-release", "pod-trial", "pod-relay-serve", "pod-portal", "pod-alloc"},
    "wasm": {"wasm-probe"},
    "install": {"pod-lab", "pod-relay-serve", "pod-portal"},
    "fuzz-test": {"podcrates-fuzz"},
}


def dependencies():
    # Lock files include optional, build, dev and target dependencies.
    graph = {}
    for path in ("Cargo.lock", "fuzz/Cargo.lock"):
        for pkg in tomllib.loads(Path(path).read_text())["package"]:
            edges = graph.setdefault(pkg["name"], set())
            edges.update(dep.split()[0] for dep in pkg.get("dependencies", []))
    return graph


def select(paths, graph):
    changed = set()
    for path in paths:
        if path in {"docs/design.md", "docs/development.md", "docs/maintenance.md", "docs/HANDOFF.md"}:
            continue
        if re.fullmatch(r"docs/(research|releases)/[\w./-]+\.md", path):
            continue
        match = re.fullmatch(r"crates/(pod-[a-z0-9-]+)/src/[\w./-]+\.rs", path)
        if not match or match[1] not in graph:
            return FULL
        changed.add(match[1])
    if not paths:
        return FULL
    if not changed:
        return set()
    while True:
        parents = {pkg for pkg, deps in graph.items() if deps & changed}
        if parents <= changed:
            break
        changed |= parents
    jobs = {"test", "check-os"}
    for job, roots in ROOTS.items():
        if roots & changed or roots - graph.keys():
            jobs.add(job)
    return jobs


def self_test():
    # The fixture stays valid when a leaf gains a consumer.
    graph = {pkg: {"pod-middle"} for roots in ROOTS.values() for pkg in roots}
    graph.update({"pod-middle": {"pod-core"}, "pod-core": set(), "pod-todo": set()})
    cases = [
        ("docs/releases/v1.md", set()),
        ("crates/pod-todo/src/lib.rs", {"test", "check-os"}),
        ("crates/pod-core/src/lib.rs", FULL),
        (".github/workflows/ci.yml", FULL),
        ("Cargo.lock", FULL),
        ("scripts/plants/x.patch", FULL),
        ("docs/wire.md", FULL),
    ]
    for path, expected in cases:
        actual = select([path], graph)
        assert actual == expected, (path, actual)
        print(path, sorted(actual))


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    else:
        jobs = FULL
        base = os.environ.get("PROVEN_BASE", "")
        if re.fullmatch("[0-9a-f]{40}", base):
            try:
                diff = subprocess.check_output(["git", "diff", "--no-renames",
                                                "--name-only", "-z", base, "HEAD"])
                jobs = select(os.fsdecode(diff).split("\0")[:-1], dependencies())
            except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
                print(f"Run all jobs: {error}", file=sys.stderr)
        print(json.dumps(sorted(jobs)))
