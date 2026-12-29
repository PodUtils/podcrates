"""List the test programs, their companion programs and the build outputs."""
import json
from pathlib import Path
import sys


def files(messages, root):
    paths = set()
    for line in messages:
        if not line.startswith("{"):
            continue
        item = json.loads(line)
        if item["reason"] == "compiler-artifact":
            path = item.get("executable")
        elif item["reason"] == "build-script-executed":
            path = item["out_dir"]
        else:
            continue
        if path:
            # Refuse paths outside this build before tar reads them.
            relative = Path(path).resolve().relative_to(root)
            if relative.parts[0] != "target":
                raise ValueError(relative)
            paths.add(relative)
    return sorted(paths)


if __name__ == "__main__":
    for path in files(sys.stdin, Path.cwd()):
        sys.stdout.buffer.write(bytes(path) + b"\0")
