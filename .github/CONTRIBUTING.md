# Contributing

img2mesh is early-stage; clear scope and reproducible evidence matter.

## Before starting
- Read root AGENTS.md.
- Review relevant requirements, architecture and roadmap.
- Check implementation tracker and active branch.
- Propose an ADR for substantial design changes.

## Workflow
1. Open/reference an issue with requirement IDs and acceptance criteria.
2. Keep changes focused and atomic.
3. Add/update tests alongside implementation.
4. Run formatting, lint, tests and relevant native/WASM builds.
5. For algorithm/renderer work, attach fixture and benchmark evidence.
6. Update user docs, Wiki source, changelog and tracker.
7. Open PR with scope, validation, limitations and screenshots where relevant.

## Engineering expectations

Rust owns domain/core. Mesh/cloud/splat remain distinct. Preserve raw capture metadata and provenance. Do not silently upload media or treat GPS as ground truth. No secrets/private capture sets/unlicensed assets in commits. Avoid placeholders and unsupported claims.

## Dependency and asset review

Record upstream URL/version/license, transitive/bundled terms, target compatibility, binary/WASM size, security, model/data rights and exit strategy. Do not copy source from reference repositories.

## Pull requests

State changes, requirement IDs, tests, benchmark/quality evidence, migration impact and known gaps. A successful compile alone is insufficient.
