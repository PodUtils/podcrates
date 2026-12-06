#!/usr/bin/env python3
"""Check startup and resume without access to the checkout's Git settings."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
HOOK = json.loads((ROOT / ".devin/hooks.v1.json").read_text())["SessionStart"][0]["hooks"][0]["command"]


class SessionStart(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "test checkout"
        agent = self.root / "scripts" / "agent"
        agent.mkdir(parents=True)
        (self.root / ".git").mkdir()
        shutil.copyfile(ROOT / "scripts/session-start.sh", agent.parent / "session-start.sh")
        (agent.parent / "cloud-env.sh").touch()
        for name in ("watch.py", "runs.py"):
            (agent / name).touch()
        bindir = self.root / "bin"
        bindir.mkdir()
        git = bindir / "git"
        git.write_text(
            "#!/bin/sh\n"
            "printf '%s\\n' \"$*\" >> \"$GIT_CALLS\"\n"
            "case \"$*\" in\n"
            "  'rev-parse --git-dir'|'rev-parse --git-common-dir') echo .git ;;\n"
            "  'symbolic-ref --short -q HEAD') echo main ;;\n"
            "esac\n"
        )
        git.chmod(0o700)
        self.calls = self.root / "git.calls"
        self.env = dict(
            os.environ,
            PATH=f"{bindir}:{os.environ['PATH']}",
            DEVIN_PROJECT_DIR=str(self.root),
            GIT_CALLS=str(self.calls),
            PODCRATES_NO_WATCHERS="1",
        )

    def hook(self, source, env=None):
        return subprocess.run(
            ["sh", "-c", HOOK],
            input=json.dumps({"source": source}),
            text=True,
            env=self.env if env is None else env,
            cwd=self.root.parent,
            capture_output=True,
            check=False,
        )

    def test_startup(self):
        env = self.env.copy()
        del env["DEVIN_PROJECT_DIR"]
        env.pop("DEVIN_DIR", None)
        result = subprocess.run(
            ["sh", "scripts/session-start.sh", "--hook"],
            input=json.dumps({"source": "startup"}),
            text=True, env=env, cwd=self.root, capture_output=True, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls.read_text()
        self.assertIn("config --local user.name ", calls)
        self.assertIn("fetch -q origin ", calls)

    def test_devin_startup_reads_the_identity_without_config_writes(self):
        host = self.root / "host"
        host.mkdir()
        author = host / "git_author"
        for name in ("Other", "Azathothas"):
            with self.subTest(name=name):
                author.write_text(
                    f"GIT_AUTHOR_NAME={name}\nGIT_COMMITTER_NAME={name}\n"
                    "GIT_AUTHOR_EMAIL=ajamx101@gmail.com\n"
                    "GIT_COMMITTER_EMAIL=ajamx101@gmail.com\n"
                )
                result = self.hook("startup", dict(self.env, DEVIN_DIR=str(host)))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual("set Git commit author" in result.stderr, name == "Other")
                calls = self.calls.read_text()
                self.assertNotIn("config --local", calls)
                self.assertIn("fetch -q origin ", calls)

    def test_resume(self):
        result = self.hook("resume")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            self.calls.read_text().splitlines(),
            [
                "rev-parse --is-inside-work-tree",
                "rev-parse --git-dir",
                "rev-parse --git-common-dir",
            ],
        )
        self.assertTrue((self.root / ".work/watchers-self-test.log").is_file())

    def test_claude_hook_does_not_start_a_second_time(self):
        result = subprocess.run(
            ["sh", str(ROOT / ".claude/session-start.sh")],
            env=dict(self.env, CLAUDE_PROJECT_DIR=str(self.root)),
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(self.calls.exists())

    def test_unknown_source(self):
        self.assertEqual(self.hook("unknown").returncode, 64)
        self.assertFalse(self.calls.exists())


if __name__ == "__main__":
    unittest.main()
