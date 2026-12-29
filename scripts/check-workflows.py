#!/usr/bin/env python3
"""Check the rules of the workflows in a directory.

  python3 scripts/check-workflows.py [DIR]

DIR is .github/workflows when it is not given. The rules:

* Each `uses:` of an action names a commit (40 hex digits), with the version
  in a comment. A local action (`./...`) and a `docker://` image with a
  digest are accepted.
* The top level of each workflow has `permissions:` with `contents: read`
  and no other right, or no right (`permissions: {}`).
* Each job has `timeout-minutes`.
* A job named in READ_ONLY has no right to write.
* A workflow of each push (NO_NETWORK) runs no test with `--ignored` and
  names no host of another party: each `http://` or `https://` host in its
  text, and in each script of `scripts/` that it runs, is a host of the
  downloads (DOWNLOADS and the mirrors of `scripts/zig-mirrors.txt`; call
  C150, T-352), or a name that no job reaches (NAMES_ONLY). A live service belongs to `live.yml` or `services.yml`.
* Each workflow that AGENTS.md or a page of docs/ names (`NAME.yml`, in
  backticks or in a path) is a file of DIR. The pages in docs/research/
  and docs/releases/ are readings at a time, and they name
  the workflows of other repositories: they are not read.

Exit 1 with one line for each fault. Exit 2 when a file cannot be read.
"""

import re
import sys
from pathlib import Path

import yaml

# The jobs that run the code of the repository or of a consumer.
READ_ONLY = {
    "lint", "test", "record", "static", "nightly", "deny", "secrets", "plants", "adoption", "workflows", "sources",
    "numbers", "fuzz", "dry-run", "install", "install-os", "wasm", "check-os",
    "plan", "build", "fuzz-test",
}
# A file of .github that is not a workflow.
NOT_WORKFLOWS = {"dependabot.yml"}
NAME = re.compile(r"(?<![\w./-])([a-z][a-z0-9-]*\.ya?ml)\b")
# The workflows of each push, which reach no host of another party.
NO_NETWORK = {"ci.yml", "ci-lint.yml", "ci-test.yml", "plants.yml", "adoption.yml"}
# The hosts of the downloads of a job: the sources, the toolchains, the
# packages.
DOWNLOADS = {
    "github.com", "api.github.com", "codeload.github.com", "objects.githubusercontent.com",
    "raw.githubusercontent.com", "crates.io", "static.crates.io", "index.crates.io", "static.rust-lang.org",
    "pypi.org", "files.pythonhosted.org", "ziglang.org", "registry.npmjs.org", "nodejs.org",
}
# A server of another party that a script runs on the loopback is no
# host of another party (call C151).
LOOPBACK = {"127.0.0.1", "localhost"}
# A URI that names something and that no job reaches, with the reason.
NAMES_ONLY = {
    "token.actions.githubusercontent.com": "the OIDC issuer of GitHub Actions: a value of a signing certificate "
                                           "that scripts/release-index.py writes into the release index",
    "forge.web.pkgforge.dev": "the mirror of GitHub that scripts/agent/watch.py and runs.py read in a session; "
                              "their self-tests in ci.yml read a fake forge",
}
HOST = re.compile(r"https?://([A-Za-z0-9.-]+)")
SCRIPT = re.compile(r"(scripts/[A-Za-z0-9/_.-]+\.(?:sh|py))")
SHA = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")


def writes(permissions) -> list[str]:
    if permissions is None:
        return []
    if isinstance(permissions, str):
        return [] if permissions == "read-all" else [permissions]
    return [k for k, v in permissions.items() if v == "write"]


def check(path: Path) -> list[str]:
    faults = []
    text = path.read_text(encoding="utf-8")
    for n, line in enumerate(text.splitlines(), 1):
        m = re.match(r"^\s*(?:-\s+)?uses:\s*(\S+)(.*)$", line)
        if not m:
            continue
        ref, rest = m.group(1), m.group(2)
        if ref.startswith("./") or re.match(r"^docker://\S+@sha256:[0-9a-f]{64}$", ref):
            continue
        if not SHA.match(ref):
            faults.append(f"{path}:{n}: {ref} is not pinned to a commit")
        elif "#" not in rest:
            faults.append(f"{path}:{n}: {ref} has no version comment")
    doc = yaml.safe_load(text)
    top = doc.get("permissions")
    if not isinstance(top, dict) or top not in ({"contents": "read"}, {}):
        faults.append(f"{path}: the top-level permissions are not exactly contents: read, or none")
    for name, job in (doc.get("jobs") or {}).items():
        if "uses" in job:
            continue
        if "timeout-minutes" not in job:
            faults.append(f"{path}: job {name} has no timeout-minutes")
        if name in READ_ONLY and writes(job.get("permissions")):
            faults.append(f"{path}: job {name} may write: {', '.join(writes(job.get('permissions')))}")
    return faults


def network(root: Path, path: Path) -> list[str]:
    """The faults of a workflow of NO_NETWORK: a test with `--ignored`, and
    a host that is not a host of the downloads, in its text or in a script
    of `scripts/` that it runs."""
    allowed = set(DOWNLOADS) | LOOPBACK | set(NAMES_ONLY)
    mirrors = root / "scripts" / "zig-mirrors.txt"
    if mirrors.is_file():
        allowed |= set(HOST.findall(mirrors.read_text(encoding="utf-8")))
    text = path.read_text(encoding="utf-8")
    faults = [f"{path}:{n}: a test with --ignored needs a live service"
              for n, line in enumerate(text.splitlines(), 1) if "--ignored" in line and not line.lstrip().startswith("#")]
    sources = [(path, text)]
    for script in sorted(set(SCRIPT.findall(text))):
        file = root / script
        if file.is_file():
            sources.append((file.relative_to(root), file.read_text(encoding="utf-8")))
    for where, body in sources:
        for n, line in enumerate(body.splitlines(), 1):
            if line.lstrip().startswith("#"):
                continue
            for host in HOST.findall(line):
                if host not in allowed:
                    faults.append(f"{where}:{n}: {path.name} reaches the host {host}, not a host of the downloads")
    return faults


def named(root: Path, files: list[Path]) -> list[str]:
    """The workflows that the rule pages name, and that DIR does not hold."""
    have = {f.name for f in files}
    pages = [root / "AGENTS.md"] + sorted((root / "docs").glob("*.md"))
    faults = []
    for page in pages:
        if not page.is_file():
            continue
        for n, line in enumerate(page.read_text(encoding="utf-8").splitlines(), 1):
            for name in NAME.findall(line):
                if name not in have and name not in NOT_WORKFLOWS:
                    faults.append(f"{page.relative_to(root)}:{n}: the workflow {name} does not exist")
    return faults


def main(argv: list[str]) -> int:
    root = Path(argv[0]) if argv else Path(".github/workflows")
    files = sorted(list(root.glob("*.yml")) + list(root.glob("*.yaml")))
    if not files:
        print(f"check-workflows: no workflow in {root}", file=sys.stderr)
        return 2
    faults = []
    for f in files:
        try:
            faults += check(f)
        except (OSError, yaml.YAMLError) as e:
            print(f"check-workflows: {f}: {e}", file=sys.stderr)
            return 2
    top = root.resolve().parent.parent
    for f in files:
        if f.name in NO_NETWORK:
            faults += network(top, f)
    faults += named(top, files)
    for fault in faults:
        print(fault)
    print(f"check-workflows: {len(files)} files, {len(faults)} faults")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
