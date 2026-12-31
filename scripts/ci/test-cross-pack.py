"""Check the files and the disk use of the archive before upload."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import yaml

workflow = yaml.safe_load(Path(".github/workflows/nightly-cross.yml").read_text())
steps = workflow["jobs"]["build"]["steps"]
pack = next(step["run"] for step in steps if step.get("name") == "Pack the tests and their files")
with TemporaryDirectory() as tmp:
    root = Path(tmp)
    program = root / "target/test.zst"
    program.parent.mkdir()
    data = os.urandom(4 << 20)
    program.write_bytes(data)
    (root / "all.txt").write_text("crate target/test\n")
    (root / "files").write_bytes(b"target/test.zst\0")
    subprocess.run(["bash", "-ec", pack], cwd=root, env=dict(os.environ, RUNNER_TEMP=tmp), check=True)
    archive = root / "tests.tar.zst"
    used = sum(path.stat().st_blocks * 512 for path in root.rglob("*") if path.is_file())
    print(f"{used} bytes before upload")
    assert used < len(data) + (1 << 20), "the runner still holds two copies"
    for name, contents in [("cross-tests.txt", (root / "all.txt").read_bytes()), ("target/test.zst", data)]:
        assert subprocess.check_output(["tar", "--zstd", "-xOf", archive, name]) == contents
