"""Select the shards that contain changed plants."""
import json
from pathlib import Path
import os
import re
import runpy
import subprocess
import sys

SHARDS = list(range(8))


def select(paths, shards):
    selected = set()
    for path in paths:
        match = re.fullmatch(r"scripts/plants/([a-z0-9-]+)\.(patch|plant)", path)
        if not match:
            return SHARDS
        matches = [index for index, names in enumerate(shards) if match[1] in names]
        if len(matches) != 1:
            return SHARDS
        selected.update(matches)
    return sorted(selected) or SHARDS


def plan():
    shards = runpy.run_path("scripts/plant-shard.py")["shards"](8)
    if sys.argv[1:] == ["--self-test"]:
        assert sorted(name for shard in shards for name in shard) == sorted(
            path.stem for path in Path("scripts/plants").glob("*.plant"))
        for index, names in enumerate(shards):
            assert select([f"scripts/plants/{names[0]}.patch"], shards) == [index]
        assert select(["Cargo.lock"], shards) == SHARDS
        assert select(["scripts/plants/deleted-example.plant"], shards) == SHARDS
        return
    result = SHARDS
    base = os.environ.get("PROVEN_BASE", "")
    if re.fullmatch("[0-9a-f]{40}", base):
        diff = subprocess.run(["git", "diff", "--name-only", "--no-renames", "-z",
                               base, "HEAD"], stdout=subprocess.PIPE)
        if diff.returncode == 0:
            result = select(os.fsdecode(diff.stdout).split("\0")[:-1], shards)
    print(json.dumps(result))


if __name__ == "__main__":
    plan()
