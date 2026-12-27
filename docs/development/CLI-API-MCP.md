# CLI, HTTP API and MCP Design

These interfaces are planned, not implemented. They share project schema and application use cases.

## CLI

Candidate commands:
- img2mesh project create|inspect|validate|migrate
- img2mesh images inspect|metadata|qa
- img2mesh reconstruct with outputs/backend/resource profile
- img2mesh job status|cancel|resume
- img2mesh cloud inspect|filter|export
- img2mesh mesh inspect|clean|decimate|export
- img2mesh splat inspect|convert|export
- img2mesh image3d generate|inspect
- img2mesh georef inspect|validate

Provide stable exit codes, structured JSON progress, explicit paths, predictable overwrite policy, no implicit network access, and useful dry-run/config inspection.

## HTTP API

Versioned project/job endpoints: project create/inspect/upload/download; job submit/status/events/cancel/resume; artifact metadata/download; backend capabilities; health/readiness. Use bounded uploads, auth, idempotency, retention and progress streaming. Heavy tasks go to durable workers.

## MCP

Expose narrow tools for project inspection, capture QA, job submission/status, artifact summaries and export. Require explicit allowed project roots, canonical path checks, input limits, budgets and consent for remote transfer. Do not expose arbitrary shell execution or unbounded file reads.

## Configuration

Separate public browser settings, local config and server secrets. Never expose AI provider credentials in CSR. Document env names, defaults, precedence and redaction.
