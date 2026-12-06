import os
import runpy
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
SOURCES = runpy.run_path(str(ROOT / "scripts/check-sources.py"))


class HostedTools(unittest.TestCase):
    def test_sibling_clone_matches_origin(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "podcrates"
            sibling = root.parent / "podssh"
            root.mkdir()
            subprocess.run(["git", "init", "-q", str(sibling)], check=True)
            subprocess.run(
                ["git", "-C", str(sibling), "remote", "add", "origin",
                 "https://git-manager.devin.ai/proxy/github.com/PodUtils/podssh"],
                check=True,
            )
            discover = SOURCES["sibling_clone"]
            self.assertEqual(discover("PodUtils/podssh", root), sibling)
            with self.assertRaises(SOURCES["Unreadable"]):
                discover("another/podssh", root)

    def test_job_override_and_cpu_limit(self):
        with tempfile.TemporaryDirectory() as directory:
            mock = Path(directory) / "nproc"
            mock.write_text("#!/bin/sh\necho 1\n")
            mock.chmod(0o755)
            env = dict(os.environ, PATH=f"{directory}:{os.environ['PATH']}")
            env.pop("CARGO_BUILD_JOBS", None)
            cmd = ["sh", "-c", '. ./scripts/cloud-env.sh; echo "$CARGO_BUILD_JOBS"']
            result = subprocess.check_output(cmd, cwd=ROOT, env=env, text=True)
            self.assertEqual(result.strip(), "1")
            result = subprocess.check_output(
                cmd, cwd=ROOT, env=dict(env, CARGO_BUILD_JOBS="7"), text=True,
            )
            self.assertEqual(result.strip(), "7")

    def test_readiness_warns_for_systemd_before_255(self):
        with tempfile.TemporaryDirectory() as directory:
            mock = Path(directory) / "systemd-analyze"
            env = dict(os.environ, PATH=f"{directory}:{os.environ['PATH']}")
            for version in (249, 254, 255):
                with self.subTest(version=version):
                    mock.write_text(f"#!/bin/sh\nprintf '%s\\n' 'systemd {version} (package)' '+PAM'\n")
                    mock.chmod(0o755)
                    result = subprocess.run(
                        ["sh", "scripts/cloud-ready.sh"], cwd=ROOT, env=env,
                        capture_output=True, text=True, check=False,
                    )
                    self.assertIn(f"systemd-analyze: systemd {version}", result.stdout)
                    self.assertEqual(
                        "pod-unit systemd verify test fails here" in result.stdout, version < 255,
                    )


if __name__ == "__main__":
    unittest.main()
