"""The second path of the watchers: one read through `gh api`, when the
mirror refuses a read. `watch.py` and `runs.py` import it. Python's
standard library only."""

import json
import shutil
import subprocess
import sys

LIMIT = 30


def run_gh(args, timeout=LIMIT):
    """Run `gh` with ARGS, no shell, no input, a time limit. Returns
    (exit code, stdout, stderr); the code is -1 when `gh` did not run."""
    try:
        p = subprocess.run(["gh", *args], capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return -1, "", "timeout"
    except OSError as e:
        return -1, "", type(e).__name__


def read(path, gh=None, which=None):
    """The JSON of `path` by `gh api`, as (document, why). The document is
    None on a failure; why is the cause in a few words. `gh` runs the
    command and `which` finds it: both are parameters for tests."""
    if not (which or shutil.which)("gh"):
        return None, "gh is not on PATH"
    code, out, err = (gh or run_gh)(["api", path])
    if code != 0:
        line = (err.strip().splitlines() or [""])[0][:80]
        return None, f"exit {code}" + (f": {line}" if line else "")
    try:
        return json.loads(out), ""
    except ValueError:
        return None, "no JSON"


def fallback(tool, path, mirror_why, say=None, gh=None, which=None):
    """Read PATH by `gh api` after the mirror refused it for MIRROR_WHY.
    Says one line: the path that answered, or both causes. Returns the
    document or None."""
    say = say or (lambda line: print(line, file=sys.stderr, flush=True))
    clean = path.split("?")[0]
    doc, why = read(path, gh, which)
    if doc is None:
        say(f"{tool}: GET {clean}: {mirror_why}; gh api: {why}")
    else:
        say(f"{tool}: GET {clean}: mirror {mirror_why}; answered via gh api")
    return doc
