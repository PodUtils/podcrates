"""Run the archive steps in separate workspaces with external target directories."""
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import yaml

repo = Path.cwd()
jobs = yaml.safe_load((repo / ".github/workflows/nightly-cross.yml").read_text())["jobs"]


def step(job, name):
    return next(item["run"] for item in jobs[job]["steps"] if item.get("name") == name)


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    build = root / "build checkout"
    target = root / "build target"
    crate = build / "crates/pkg"
    crate.mkdir(parents=True)
    target.mkdir()
    helper = target / "helper"
    data = os.urandom(4 << 20)
    helper.write_bytes(data)
    test = target / "test"
    test.write_text('#!/bin/sh\nset -e\ntest "${PWD##*/}" = pkg\ncp "$(dirname "$0")/helper" "$RUNNER_TEMP/result"\n')
    test.chmod(0o755)
    records = [dict(reason="compiler-artifact", executable=str(path), profile={"test": path == test},
                    manifest_path=str(crate / "Cargo.toml")) for path in (helper, test)]
    env = dict(os.environ, RUNNER_TEMP=tmp, CARGO_TARGET_DIR=str(target))
    with (root / "files").open("wb") as files:
        subprocess.run(["python3", "-I", repo / "scripts/ci/cross-files.py", "--pack-tests", root / "all.txt"],
                       input="\n".join(map(json.dumps, records)), text=True, stdout=files, cwd=build, env=env, check=True)
    subprocess.run(["bash", "-ec", step("build", "Pack the tests and their files")], cwd=build, env=env, check=True)
    used = sum(path.stat().st_blocks * 512 for path in root.rglob("*") if path.is_file())
    assert used < len(data) + (1 << 20), "the runner still holds two copies"

    dest = root / "test checkout"
    (dest / "crates/pkg").mkdir(parents=True)
    (dest / "scripts").symlink_to(repo / "scripts")
    other = root / "test target"
    env.update(CARGO_TARGET_DIR=str(other), PARTS="[1]", PART="1")
    subprocess.run(["bash", "-ec", step("test", "Run the tests")], cwd=dest, env=env, check=True)
    assert (root / "result").read_bytes() == data
    assert not (other / "test").exists()
