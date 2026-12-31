"""List the cross-test files. Pack each test as soon as Cargo finishes it."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile


def files(messages, root, tests=None):
    target = (root / os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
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
            # Only files from this build can enter the archive.
            program = Path(path).resolve()
            relative = program.relative_to(target)
            if tests is not None and item["reason"] == "compiler-artifact" and item["profile"]["test"]:
                relative = Path(f"{relative}.zst")
                if relative in paths:
                    continue
                subprocess.run(["zstd", "-q", "-1", "-f", "--rm", "--", program], check=True)
                crate = Path(item["manifest_path"]).parent.relative_to(root)
                print(crate, program.relative_to(target), file=tests)
            paths.add(Path("target") / relative if tests is None else relative)
    return sorted(paths)


def archive(directory):
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    listing = directory / "all.txt"
    tests = {line.split(maxsplit=1)[1] + ".zst" for line in listing.read_text().splitlines()}
    with tarfile.open(fileobj=sys.stdout.buffer, mode="w|", bufsize=1 << 20) as tar:
        tar.add(listing, arcname="cross-tests.txt")
        for name in (directory / "files").read_bytes().split(b"\0"):
            if name:
                relative = os.fsdecode(name)
                path = target / relative
                tar.add(path, arcname=relative)
                # Cargo can reuse its companions and generated source after upload.
                if relative in tests:
                    path.unlink()


if __name__ == "__main__":
    if sys.argv[1:2] == ["--archive"]:
        archive(Path(sys.argv[2]))
        sys.exit(0)
    if sys.argv[1:2] == ["--pack-tests"]:
        with open(sys.argv[2], "w", encoding="utf-8") as tests:
            paths = files(sys.stdin, Path.cwd(), tests)
    else:
        paths = files(sys.stdin, Path.cwd())
    for path in paths:
        sys.stdout.buffer.write(bytes(path) + b"\0")
