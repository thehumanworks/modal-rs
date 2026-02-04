import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from modalpy import sandbox  # noqa: E402


class TestSandboxSshHelpers(unittest.TestCase):
    def test_split_csv(self):
        self.assertEqual(sandbox._split_csv(None), [])
        self.assertEqual(sandbox._split_csv("a,b , c"), ["a", "b", "c"])
        self.assertEqual(sandbox._split_csv(["a", " ", "b"]), ["a", "b"])

    def test_normalize_pubkeys(self):
        pubkeys = [
            "ssh-ed25519 AAAA user\nssh-rsa BBBB other\n",
            " ssh-ed25519 AAAA user ",
        ]
        self.assertEqual(
            sandbox._normalize_pubkeys(pubkeys),
            ["ssh-ed25519 AAAA user", "ssh-rsa BBBB other"],
        )

    def test_filter_env_keys(self):
        keys = sandbox._filter_env_keys(
            ["FOO_TEST", "INVALID-KEY", "BAR_TEST", "FOO_TEST", "LC_*"]
        )
        self.assertEqual(keys, ["FOO_TEST", "BAR_TEST", "LC_*"])

    def test_read_pubkey_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "id_ed25519.pub"
            path.write_text("ssh-ed25519 AAAA test\n", encoding="utf-8")
            data = sandbox._read_pubkey_paths([str(path)])
            self.assertEqual(data, ["ssh-ed25519 AAAA test\n"])


if __name__ == "__main__":
    unittest.main()
