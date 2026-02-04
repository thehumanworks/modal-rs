import modal


def main():
    from . import sandbox

    with modal.enable_output():
        sb: modal.Sandbox | None = None
        try:
            sb = sandbox.create(agent="codex", modal_secret_names=["github"])
            p = sb.exec(
                *[
                    "codex",
                    "exec",
                    "--skip-git-repo-check",
                    "--yolo",
                    "--model",
                    "gpt-5.2",
                    "-c",
                    "model_reasoning_effort=low",
                    "--json",
                    "Summarize this repo",
                ],
                workdir="/workdir",
                timeout=3600,
            )
            for line in p.stdout:
                print(line)
            p.wait()
            if p.returncode != 0:
                print(f"Error: {p.stderr.read()}")
        except Exception as e:
            print(f"[ERROR] {e}")
        finally:
            if sb is not None:
                sb.terminate()


if __name__ == "__main__":
    main()
