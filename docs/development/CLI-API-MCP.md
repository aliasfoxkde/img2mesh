# CLI, HTTP API and MCP

These interfaces expose project operations, the full reconstruction command set (capture QA, SfM, dense reconstruction, mesh generation, artifact export), georeferencing, validation and a durable job queue. MCP job tools are planned.

## CLI

Package and binary: `img2mesh-cli` / `img2mesh`.

Current commands:

```bash
img2mesh capabilities
img2mesh init --name "Project name" --output project.img2mesh.json
img2mesh validate project.img2mesh.json
img2mesh relief --mask examples/masks/rounded-object.json --depth 0.2 --output relief.obj
img2mesh segment --image <image> --output <mask.json> [--tolerance 60] [--min-component 16] [--max-dimension 512]
img2mesh capture-qa --input <image-dir> --output capture_qa_report.json
img2mesh sfm --input <image-dir> --output sfm_result.json   # alias: sf-m
img2mesh dense-reconstruction --sfm-result sfm_result.json --input <image-dir> --output dense_cloud.json
img2mesh mesh-generation --point-cloud dense_cloud.json --method poisson --output mesh.obj
img2mesh export-artifact --input <path> --kind point-cloud|mesh --format ply|xyz|obj|stl --output <path>
img2mesh validate-splat <splat.ply>
img2mesh las-info <survey.las> [--json]
img2mesh decimate --input <mesh.obj|mesh.stl|mesh.glb> (--target N | --ratio 0.5) --output <out.obj|out.stl|out.glb> [--json]
img2mesh validate-crs --name <name> [--epsg <code>] --crs-type geographic|projected|local
img2mesh georeference --input <cloud.ply|cloud.xyz|cloud.json> --transform <transform.json> [--gcps <gcps.json>] --output <out.ply|out.xyz|out.json>
img2mesh fit-transform --gcps <gcps.json> [--type affine|helmert] [--source-crs-name <name>] [--source-epsg <code>] [--target-crs-name <name>] [--target-epsg <code>] --output <transform.json>
img2mesh validate-model-package <manifest.json> --package-dir <dir> [--strict]
img2mesh evaluate-model <manifest.json> [--json]
img2mesh bench [--fixtures examples] [--iterations 100] [--output bench_report.json] [--json]
img2mesh worker [--tick-ms 50]
img2mesh jobs submit --kind relief (--params JSON | --params-file FILE) [--json]
img2mesh jobs list [--state queued|running|completed|failed|cancelled] [--json]
img2mesh jobs status <job-id> [--json]
img2mesh jobs cancel <job-id>
img2mesh jobs resume <job-id> [--json]
img2mesh jobs artifact <job-id> --output FILE
```

`capture-qa`, `sfm`, `bench`, `validate-splat`, `las-info`, `decimate`, `evaluate-model` and the `jobs` subcommands accept `--json` to print the full report as JSON on stdout (file reports are still written where applicable); every subcommand `--help` carries copy-pasteable examples. `sfm` is an alias of the kebab-cased `sf-m`.

Future commands should cover project migration, cloud/mesh/splat operations, image-to-3D and export. Preserve stable exit codes, structured progress, explicit overwrite behavior, bounded memory and no implicit network use.

## HTTP API

Package and binary: `img2mesh-server`.

Current endpoints:

| Method | Path | Purpose |
|---|---|---|
| GET | `/health` | Health response |
| GET | `/api/v1/capabilities` | Runtime capabilities |
| GET | `/` | Service identity/status |
| POST | `/api/v1/relief` | Synchronous deterministic relief extrusion |
| POST | `/api/v1/splats/validate` | Gaussian splat PLY validation |
| POST | `/api/v1/crs/validate` | CRS validation |
| POST | `/api/v1/jobs` | Submit a durable job (`kind` + `params`) |
| GET | `/api/v1/jobs` | List jobs ordered by creation time |
| GET | `/api/v1/jobs/{id}` | Job status, progress and artifact reference |
| POST | `/api/v1/jobs/{id}/cancel` | Request cancellation (queued or running only) |
| GET | `/api/v1/jobs/{id}/artifact` | Download the completed job artifact |

Job submission example:

```bash
curl -X POST http://127.0.0.1:8787/api/v1/jobs \
  -H 'content-type: application/json' \
  -d '{"kind":"relief","params":{"mask":{"width":2,"height":2,"pixels":[true,false,false,true]},"depth":0.3}}'
```

The response is `202 Accepted` with the queued job record. Job state is one of `queued`, `running`, `completed`, `failed` or `cancelled`; `progress` is a 0.0–1.0 value. Jobs persist as JSON under the jobs directory (`IMG2MESH_JOBS_DIR`, default `jobs`) and survive server restarts; a job that was running at shutdown is marked failed on recovery because mid-execution checkpoints are not implemented. Cancellation is honored at stage boundaries: a queued job is cancelled before starting, while a running single-stage job completes once started.

The job store lives in `img2mesh-core` (`jobs` module) and is disk-first: the HTTP API server and the MCP interface run as separate processes but share one store through the same `IMG2MESH_JOBS_DIR`, so a job submitted through MCP is executed by the server's worker and vice versa.

The server runs a single in-process worker polling every 50 ms by default. Set `IMG2MESH_API_NO_WORKER=1` to run the API without an in-process worker and instead drive the store with a dedicated worker process (`img2mesh worker`). Terminal jobs (`completed`, `failed`, `cancelled`) are pruned on startup and every 60 s by a retention policy configured with `IMG2MESH_JOB_RETENTION_MS` (max age, default 7 days) and `IMG2MESH_JOB_RETENTION_MAX` (max terminal jobs kept, default 1000); queued and running jobs are never pruned.

The starter server binds to `127.0.0.1:8787` only (`IMG2MESH_API_PORT` overrides the port for environments where the default is occupied). It is not intended for public exposure.

Future API: versioned project and artifact endpoints, job events/resume, resource limits, authentication and idempotency. Heavy compute must not rely on a single long-running HTTP request.

## MCP

Package and binary: `img2mesh-mcp`; transport: stdio using the official Rust `rmcp` SDK.

Current tools:
- `capabilities`: implemented and planned runtime capability list.
- `validate_project_manifest`: validates a JSON project manifest supplied by the MCP caller.
- `validate_crs`: validates a CRS definition (name, optional EPSG code, type).
- `extrude_mask`: extrudes a user-confirmed binary silhouette into a deterministic 2.5D OBJ mesh.
- `submit_job`: submits a durable job (`kind` + `params`) to the shared job store.
- `job_status`: returns a job's state, progress and artifact reference as JSON.
- `list_jobs`: lists all jobs in the shared store ordered by creation time.
- `cancel_job`: requests cancellation of a queued or running job.
- `job_artifact`: returns the artifact contents of a completed job.
- `inspect_project`: validates a project manifest inside the allowed project root and reports project, capture and artifact summaries as JSON. Read-only.
- `export_project`: writes a bounded ZIP project archive (manifest plus every referenced capture and artifact file) to a path inside the allowed project root.

The MCP interface reads the same `IMG2MESH_JOBS_DIR` as the HTTP API server, so job tools operate on the shared store. Job execution still requires a running worker (the API server spawns one).

The project tools are sandboxed: `IMG2MESH_PROJECT_ROOT` must be set explicitly (no implicit filesystem access), every path is canonicalized and must resolve inside the root, the manifest is capped at 10 MiB, and archive export is bounded to 4096 files / 512 MiB total. Future tools may expose capture QA and mid-execution checkpoints. Require explicit allowed roots, canonical path checks, bounded input sizes, resource budgets and user consent for remote data transfer. Do not expose arbitrary shell execution or unrestricted filesystem access.

## Configuration and secrets

Separate public browser settings, native/local config and server-side secrets. Never put inference-provider credentials in CSR bundles. Document env names, defaults, precedence and redaction when provider adapters are implemented.


## Deterministic silhouette relief

The core now includes `extrude_binary_mask`, a bounded pure-Rust operation that converts a user-confirmed boolean foreground mask into a closed prism-like triangle mesh and a single-file OBJ representation. This is **2.5D relief**, not AI hidden-surface inference or photogrammetry.

- Maximum input: 262,144 pixels (512 × 512).
- The mask is row-major; `true` means foreground.
- Extrusion depth must be finite and greater than zero.
- Empty, oversized, malformed and dimension-mismatched masks are rejected.
- Source image segmentation/masking is not yet implemented; the mask must be supplied by the user or another tool.

CLI example:

```bash
cargo run -p img2mesh-cli -- relief --mask examples/masks/rounded-object.json --depth 0.2 --output relief.obj
```

HTTP example (loopback API):

```bash
curl -X POST http://127.0.0.1:8787/api/v1/relief \
  -H 'content-type: application/json' \
  --data-binary @examples/masks/rounded-object-request.json
```

The response includes OBJ content, vertex/triangle counts and `geometry_origin: derived`. MCP exposes the same operation as `extrude_mask`, returning OBJ text. None of these interfaces upload or infer image content.
