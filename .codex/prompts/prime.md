# Prime: Image Builder Parity (modal-rs)

## Task
Prime knowledge across modal-client (Python) and local modal-rs to plan a Rust Image builder API with Python-like chaining.

## Confidence Metrics (CM)
- CM1: Identify Python Image builder entrypoints and chaining methods (run_commands, apt_install, env, workdir, entrypoint/cmd/shell, pip_install family, add_local_*, from_dockerfile, registry auth helpers). (status: met)
- CM2: Identify modal-rs Image capabilities and gaps vs Python. (status: met)
- CM3: Understand modal-rs API/proto constraints for Image build (context_files, build_args, image_registry_config, volume_mounts). (status: met)
- CM4: Define a minimal, decision-complete Rust builder design and example usage. (status: met)

## Knowledge Required (KR)
- KR1: Python Image surface area and chaining patterns.
- KR2: Rust Image implementation + CLI usage and limitations.
- KR3: Modal API image proto fields relevant to builder features.
- KR4: Expected user-facing chaining semantics and error cases.

## Knowledge Gaps (KG)
- None remaining for phase-1 builder design.

## Stop Condition
Stop priming and move to planning once: |KG|/|KR| < 10%.

Current: 0/4 = 0% (stop condition met).
