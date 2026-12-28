# CLI, HTTP API and MCP

These interfaces currently expose starter project/capability operations. Reconstruction commands, durable jobs and artifact endpoints are planned.

## CLI

Package and binary: `img2mesh-cli` / `img2mesh`.

Current commands:

```bash
img2mesh capabilities
img2mesh init --name "Project name" --output project.img2mesh.json
img2mesh validate project.img2mesh.json
```

Future commands should cover project migration, capture inspection/QA, reconstruction, job status/cancel/resume, cloud/mesh/splat operations, image-to-3D and export. Preserve stable exit codes, structured progress, explicit overwrite behavior, bounded memory and no implicit network use.

## HTTP API

Package and binary: `img2mesh-server`.

Current endpoints:

| Method | Path | Purpose |
|---|---|---|
| GET | `/health` | Health response |
| GET | `/api/v1/capabilities` | Runtime capabilities |
| GET | `/` | Service identity/status |

The starter server binds to `127.0.0.1:8787` only. It is not intended for public exposure.

Future API: versioned project and artifact endpoints, job submit/status/events/cancel/resume, resource limits, authentication, idempotency, retention and durable worker dispatch. Heavy compute must not rely on a single long-running HTTP request.

## MCP

Package and binary: `img2mesh-mcp`; transport: stdio using the official Rust `rmcp` SDK.

Current tools:
- `capabilities`: implemented and planned runtime capability list.
- `validate_project_manifest`: validates a JSON project manifest supplied by the MCP caller.

Future tools may expose project inspection, capture QA, safe job submission/status, artifact summaries and export. Require an explicit allowed project root, canonical path checks, bounded input sizes, resource budgets and user consent for remote data transfer. Do not expose arbitrary shell execution or unrestricted filesystem access.

## Configuration and secrets

Separate public browser settings, native/local config and server-side secrets. Never put inference-provider credentials in CSR bundles. Document env names, defaults, precedence and redaction when provider adapters are implemented.
