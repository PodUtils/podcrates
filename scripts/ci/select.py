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
# The files that only the jobs lint and record read, which run always;
# plants.yml runs the plants.
TEXT = re.compile(r"docs/(decisions|design|development|maintenance|HANDOFF|hosted-sessions|session-protocol)\.md"
                  r"|docs/(research|releases|reports)/[\w./-]+\.md"
                  r"|TODO/[\w-]+\.(md|txt|toml)"
                  r"|scripts/plants/[a-z0-9-]+\.(patch|plant)")
# A path of TEXT in the code of a test.
READER = (r"docs/(decisions|design|development|maintenance|HANDOFF|hosted-sessions|session-protocol)\.md"
          r"|docs/(research|releases|reports)|\.\./TODO|"
          r'"(TODO|TODO/[^"]*)"|scripts/plants')


def readers():
    """The lines of Rust outside pod-todo, which record tests, that name a file of TEXT."""
    found = subprocess.run(["git", "grep", "-nE", READER, "--", "*.rs", ":!crates/pod-todo"],
                           stdout=subprocess.PIPE, text=True, encoding="utf-8")
    if found.returncode > 1:
        raise SystemExit("select: git grep failed")
    return [line for line in found.stdout.splitlines() if not line.split(":", 2)[2].lstrip().startswith("//")]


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
        if TEXT.fullmatch(path):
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
        ("scripts/plants/x.patch", set()),
        ("scripts/plant-each.sh", FULL),
        ("TODO/PROGRESS.md", set()),
        ("docs/decisions.md", set()),
        ("docs/wire.md", FULL),
        ("docs/relay-limits.md", FULL),
        ("vendor/smoltcp/src/lib.rs", FULL),
        ("crates/pod-todo/build.rs", FULL),
        ("crates/pod-todo/tests/github.rs", FULL),
        ("crates/pod-unknown/src/lib.rs", FULL),
    ]
    for path, expected in cases:
        actual = select([path], graph)
        assert actual == expected, (path, actual)
        print(path, sorted(actual))
    assert select([], graph) == FULL
    assert select(["TODO/PROGRESS.md", "Cargo.lock"], graph) == FULL
    assert not readers(), ("a test reads a file of TEXT", readers())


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
