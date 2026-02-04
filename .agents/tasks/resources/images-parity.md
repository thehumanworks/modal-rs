# Images Parity Notes (Go + JS)

This file captures the image surface and registry-auth behaviors from libmodal-go and libmodal-js.

## Primary References

- JS: `gh://modal-labs/libmodal/modal-js/src/image.ts`
- Go: `gh://modal-labs/libmodal/modal-go/image.go`
- Docs: `core/002-defining-images.md`, `core/003-existing-images.md`, `core/004-fast-pull-registry.md` (via `modal` skill)

## Surface Area

### ImageService

- `fromId(imageId) -> Image` (not found maps from both `NOT_FOUND` and message-based `FAILED_PRECONDITION`)
- `fromRegistry(tag, secret?) -> Image`
- `fromAwsEcr(tag, secret) -> Image`
- `fromGcpArtifactRegistry(tag, secret) -> Image`
- `delete(imageId)` with not-found mapping

### Image layer builder

Both JS and Rust support:
- `dockerfileCommands(commands, { env?, secrets?, gpu?, forceBuild? }) -> Image`
- `build(app) -> Image` (eagerly build layers and return final image handle)

Validation:
- `COPY` commands that copy from local context are not supported yet.
  - Allowed: `COPY --FROM=...` (copy from another image stage).

## Registry Auth Config

JS uses `ImageRegistryConfig`:
- public pulls: no config
- static creds: `REGISTRY_AUTH_TYPE_STATIC_CREDS` with `secretId`
- AWS ECR: `REGISTRY_AUTH_TYPE_AWS` with `secretId`
- GCP Artifact Registry: `REGISTRY_AUTH_TYPE_GCP` with `secretId`

Rust parity implication:
- expose the same helpers and ensure the correct `registry_auth_type` is passed.

## Builder Version + Force Build

Go/JS pick builder version using:
- `MODAL_IMAGE_BUILDER_VERSION` env var or profile field
- default `"2024.10"`

Force build:
- per-layer `forceBuild` in JS
- "global override" is not a Go/JS feature, but Rust already supports `MODAL_FORCE_BUILD` as an extra knob.

