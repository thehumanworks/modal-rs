# Reference Index (For tasks/ROADMAP.md)

This folder contains notes distilled from Modal's official docs and the reference SDKs
we use for parity:

- Go SDK: `gh://modal-labs/libmodal/modal-go`
- JS SDK: `gh://modal-labs/libmodal/modal-js`
- Python SDK (semantic reference, broader surface area): `gh://modal-labs/modal-client`
- Modal docs (via `modal` skill): `/Users/mish/.codex/skills/modal/references`

## Reference IDs Used In ROADMAP

Each ID below is referenced from `tasks/ROADMAP.md` tasks as `[ref: <ID>]`.

### SDK Overviews

- `R-JS-EXPORTS` — JS public exports and module map. See `tasks/resources/libmodal-js.md`
- `R-GO-OVERVIEW` — Go client/services overview and module map. See `tasks/resources/libmodal-go.md`
- `R-PY-NOTES` — Python notes used when Go/JS omit details (e.g., Volume v1 vs v2 behavior). See `tasks/resources/modal-python-notes.md`

### Subsystem Parity Notes (Go + JS, plus Python where needed)

- `R-CLIENT-PARITY` — Client/config/auth/retry/header parity notes. See `tasks/resources/client-parity.md`
- `R-ERRORS-PARITY` — Typed errors + mapping notes. See `tasks/resources/errors-parity.md`
- `R-DICTS-PARITY` — Dict API + encoding + timeout semantics. See `tasks/resources/dicts-parity.md`
- `R-QUEUES-PARITY` — Queue API + encoding + timeout semantics. See `tasks/resources/queues-parity.md`
- `R-VOLUMES-PARITY` — Volume API + ephemeral/readOnly + mount semantics. See `tasks/resources/volumes-parity.md`
- `R-RETRIES-PARITY` — Function/Cls retry policy object parity (`Retries`). See `tasks/resources/retries-parity.md`
- `R-CLS-PARITY` — Cls binding + overrides parity notes. See `tasks/resources/cls-parity.md`
- `R-IMAGES-PARITY` — Image registry/auth/delete parity notes. See `tasks/resources/images-parity.md`
- `R-SANDBOX-PARITY` — Sandbox create/exec/streams/filesystem parity notes. See `tasks/resources/sandbox-parity.md`
- `R-FUNCTIONS-PARITY` — Function/Invocation/FunctionCall parity notes. See `tasks/resources/functions-parity.md`

### Modal Docs (via modal skill)

- `R-DOC-SDK-JS-GO` — JS/Go SDK overview doc. See `modal/references/core/062-sdk-javascript-go.md` and `tasks/resources/modal-docs.md`
- `R-DOC-IMAGES` — Images docs: `core/002-defining-images.md`, `core/003-existing-images.md`, `core/004-fast-pull-registry.md`
- `R-DOC-SECRETS` — Secrets docs: `core/025-secrets.md`
- `R-DOC-VOLUMES` — Volumes docs: `core/037-volumes.md`
- `R-DOC-CLOUD-BUCKETS` — Cloud bucket mounts docs: `core/039-cloud-bucket-mounts.md`
- `R-DOC-DICTS` — Dicts docs: `core/040-dicts.md`
- `R-DOC-QUEUES` — Queues docs: `core/041-queues.md`
- `R-DOC-SANDBOX` — Sandboxes docs: `core/019-sandboxes.md`, `core/020-sandbox-spawn.md`, `core/021-sandbox-networking.md`, `core/022-sandbox-files.md`, `core/023-sandbox-snapshots.md`
- `R-DOC-TUNNELS-PROXY` — Tunnels + proxies docs: `core/033-tunnels.md`, `core/034-proxy-ips.md`, `core/035-private-networking.md`
- `R-DOC-WEB` — Web endpoints docs: `core/028-webhooks.md`, `core/029-streaming-endpoints.md`, `core/030-webhook-urls.md`, `core/031-webhook-timeouts.md`
- `R-DOC-DEPLOY` — Deployments docs: `core/015-managing-deployments.md`, `core/016-trigger-functions.md`, `core/017-continuous-deployment.md`
- `R-DOC-RETRIES` — Retries docs: `core/046-retries.md`
