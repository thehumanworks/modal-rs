import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from modalpy import app  # noqa: E402


class TestAppUtils(unittest.TestCase):
    def test_normalize_remote_path(self):
        self.assertEqual(app._normalize_remote_path(None), app.DEFAULT_WORKDIR)
        self.assertEqual(app._normalize_remote_path("."), app.DEFAULT_WORKDIR)
        self.assertEqual(app._normalize_remote_path("foo"), f"{app.DEFAULT_WORKDIR}/foo")
        self.assertEqual(app._normalize_remote_path("/tmp/data"), "/tmp/data")

    def test_format_alias(self):
        self.assertEqual(app._format_alias("demo", "sb-123"), "demo-sb-123")

    def test_build_codex_command(self):
        cmd = app._build_codex_command("hello", "gpt-test", "low", "last")
        self.assertIn("--resume", cmd)
        self.assertIn("last", cmd)
        cmd_no_resume = app._build_codex_command("hello", "gpt-test", "low", None)
        self.assertNotIn("--resume", cmd_no_resume)

    def test_collect_local_files_respects_gitignore(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / ".gitignore").write_text("ignored.txt\nsubdir/\n", encoding="utf-8")
            (root / "ignored.txt").write_text("no", encoding="utf-8")
            (root / "kept.txt").write_text("yes", encoding="utf-8")
            (root / "subdir").mkdir()
            (root / "subdir" / "keep.txt").write_text("no", encoding="utf-8")
            (root / ".git").mkdir()
            (root / ".git" / "config").write_text("data", encoding="utf-8")

            files = app._collect_local_files(
                root,
                include_git=True,
                respect_gitignore=True,
                use_git=False,
            )
            rels = {p.relative_to(root).as_posix() for p in files}
            self.assertIn("kept.txt", rels)
            self.assertNotIn("ignored.txt", rels)
            self.assertNotIn("subdir/keep.txt", rels)
            self.assertIn(".git/config", rels)


if __name__ == "__main__":
    unittest.main()
