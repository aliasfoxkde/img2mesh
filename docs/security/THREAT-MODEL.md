# Threat Model

## Assets and trust boundaries

Assets include source photos/video, GPS/flight telemetry, GCP coordinates, projects, geometry outputs, API tokens, AI credentials, jobs and local filesystem. Boundaries include browser file selection, untrusted image/archive/PLY/mesh/splat/project parsers, WASM workers, JS/viewer bridge, CLI filesystem, MCP, remote API/worker/storage and AI providers.

## Threats and mitigations

| Threat | Mitigation |
|---|---|
| Archive traversal/decompression bomb | Entry/size/ratio caps; canonical paths; reject traversal/absolute paths |
| Malformed geometry file | Bounds-checked parsers, count limits, fuzzing and finite-value validation |
| Memory exhaustion | Stage budgets, chunking, cancellation and input caps |
| XSS/imported metadata | Render as text, sanitize HTML, never execute imported content |
| MCP arbitrary file access | Explicit roots, canonical path checks, deny by default |
| Credential leak | Server/native secret stores, redaction, no secrets in CSR/logs |
| Silent upload | Explicit consent and visible remote-job state |
| Geolocation leak | Metadata review/redaction, no telemetry in logs |
| Malicious AI output | Preview, non-destructive apply, provenance and geometry validation |
| Supply-chain compromise | Pin dependencies/actions, review licenses, SBOM and update automation |

## Required security tests

Parser fuzzing, archive traversal fixtures, oversized headers/counts, symlink escape, HTML sanitization, MCP root confinement, token redaction and remote-upload consent tests.
