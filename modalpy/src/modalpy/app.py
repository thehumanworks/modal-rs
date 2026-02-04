from concurrent.futures.thread import ThreadPoolExecutor
import os
import modal
from . import image as img

app = modal.App.lookup("agi", create_if_missing=True)
image = img.get_codex_image()


def _create_codex_sandbox(name: str | None = None):
    with modal.enable_output():
        sandbox = modal.Sandbox.create(
            app=app,
            image=image,
            secrets=[
                modal.Secret.from_local_environ(["GITHUB_TOKEN"]),
                modal.Secret.from_dotenv(),
            ],
            workdir="/workdir",
            timeout=86400,
            idle_timeout=86400,
            encrypted_ports=[3000, 4096, 5173, 8000, 8080, 8081],
            unencrypted_ports=[22],
            name=name,
        )
        with ThreadPoolExecutor(max_workers=64) as executor:

            def _copy_auth_to_sandbox():
                sandbox.mkdir("/root/.codex", parents=True)
                with sandbox.open("/root/.codex/auth.json", "w+") as f:
                    f.write(open(os.path.expanduser("~/.codex/auth.json")).read())

            def _setup_git():
                p = sandbox.exec(*["gh", "auth", "setup-git"])
                for line in p.stdout:
                    print(line)
                p.wait()

            futures = []
            futures.append(executor.submit(_copy_auth_to_sandbox))
            futures.append(executor.submit(_setup_git))
            for future in futures:
                future.result()

        return sandbox


def create_codex_sandbox(name: str | None = None):
    sandbox = _create_codex_sandbox(name)
    return {"sandbox_id": sandbox.object_id}


def terminate_codex_sandbox(sandbox_id: str):
    sandbox = modal.Sandbox.from_id(sandbox_id)
    sandbox.terminate()
    return {"sandbox_id": sandbox.object_id}


def create_n_sandboxes(n: int, name_prefix: str | None = None):
    with ThreadPoolExecutor(max_workers=64) as executor:
        futures = [
            executor.submit(lambda i=i: _create_codex_sandbox(f"{name_prefix}-{i}"))
            for i in range(n)
        ]
        results = [future.result() for future in futures]
        print(list(map(lambda x: x.object_id, results)))
        return results


def exec_codex(
    sandbox_id: str,
    prompt: str,
    model: str = "gpt-5.2",
    reasoning_effort: str = "low",
    resume: str | None = "--last",
):
    with modal.enable_output():
        sandbox = modal.Sandbox.from_id(sandbox_id.strip())
        p = sandbox.exec(
            *[
                "codex",
                "exec",
                "--skip-git-repo-check",
                "--yolo",
                "--model",
                f"{model}",
                "-c",
                f"model_reasoning_effort={reasoning_effort}",
                "--json",
                prompt,
                *(["resume", resume] if resume else []),
            ],
            text=True,
        )
        p.wait()

        if p.returncode == 0:
            return p.stdout.read()
        else:
            return p.stderr.read()


if __name__ == "__main__":
    # import asyncio
    # from argparse import ArgumentParser

    # parser = ArgumentParser()
    # parser.add_argument("--n", type=int, default=1)
    # parser.add_argument("--name-prefix", type=str, default="codex-sandbox")
    # args = parser.parse_args()
    # asyncio.run(create_n_sandboxes(args.n, args.name_prefix))

    print(exec_codex("sb-RbstCLpVy2resrRPX5HFeF", "What what my last question?"))
