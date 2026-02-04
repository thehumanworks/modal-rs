from pathlib import Path
import threading

from modalpy import sandbox


def test_filter_out_gitignore_respects_patterns_and_includes_git(tmp_path: Path):
    (tmp_path / ".gitignore").write_text("ignored.txt\nsubdir/\n", encoding="utf-8")
    (tmp_path / "ignored.txt").write_text("no", encoding="utf-8")
    (tmp_path / "kept.txt").write_text("yes", encoding="utf-8")
    (tmp_path / "subdir").mkdir()
    (tmp_path / "subdir" / "keep.txt").write_text("no", encoding="utf-8")
    (tmp_path / ".git").mkdir()
    (tmp_path / ".git" / "config").write_text("data", encoding="utf-8")

    files = sandbox.filter_out_gitignore(tmp_path)
    rels = {path.as_posix() for path in files}

    assert "kept.txt" in rels
    assert "ignored.txt" not in rels
    assert "subdir/keep.txt" not in rels
    assert ".git/config" in rels


def test_filter_out_gitignore_without_gitignore_includes_all(tmp_path: Path):
    (tmp_path / "a.txt").write_text("yes", encoding="utf-8")
    (tmp_path / "nested").mkdir()
    (tmp_path / "nested" / "b.txt").write_text("yes", encoding="utf-8")

    files = sandbox.filter_out_gitignore(tmp_path)
    rels = {path.as_posix() for path in files}

    assert "a.txt" in rels
    assert "nested/b.txt" in rels


def test_copy_files_to_sandbox_uses_relative_remote_paths(
    tmp_path: Path, monkeypatch
):
    (tmp_path / ".gitignore").write_text("ignored.txt\nsubdir/\n", encoding="utf-8")
    (tmp_path / "ignored.txt").write_text("no", encoding="utf-8")
    (tmp_path / "kept.txt").write_text("yes", encoding="utf-8")
    (tmp_path / "subdir").mkdir()
    (tmp_path / "subdir" / "keep.txt").write_text("no", encoding="utf-8")
    (tmp_path / ".git").mkdir()
    (tmp_path / ".git" / "config").write_text("data", encoding="utf-8")

    recorded: list[tuple[Path, str]] = []
    lock = threading.Lock()

    def fake_copy_file_to_sandbox(sb, local_path: str, remote_path: str):
        with lock:
            recorded.append((Path(local_path), remote_path))

    monkeypatch.setattr(sandbox, "copy_file_to_sandbox", fake_copy_file_to_sandbox)

    sandbox.copy_files_to_sandbox(object(), tmp_path, "/workdir")

    rels = {path.relative_to(tmp_path).as_posix() for path, _ in recorded}
    remote_paths = {remote for _, remote in recorded}

    assert "kept.txt" in rels
    assert "ignored.txt" not in rels
    assert "subdir/keep.txt" not in rels
    assert ".git/config" in rels
    assert "/workdir/kept.txt" in remote_paths
    assert all(remote.startswith("/workdir/") for remote in remote_paths)
