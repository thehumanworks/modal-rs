import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from modalpy import fire_utils  # noqa: E402


def test_kebab_case_flag_maps_to_snake_case():
    def sample(resume_session_id=None):
        return resume_session_id

    result = fire_utils.Fire(sample, command=["--resume-session-id", "abc123"])
    assert result == "abc123"


def test_short_flag_boolean_before_positional():
    def sample(prompt, continue_last=False):
        return continue_last, prompt

    result = fire_utils.Fire(sample, command=["-c", "hello"])
    assert result == (True, "hello")


def test_no_prefix_kebab_sets_false():
    def sample(continue_last=True):
        return continue_last

    result = fire_utils.Fire(sample, command=["--no-continue-last"])
    assert result is False
