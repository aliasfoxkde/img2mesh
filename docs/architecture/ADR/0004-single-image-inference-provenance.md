# ADR 0004: Single-Image 3D Is Inferred Geometry

- Status: Accepted.
- Date: 2026-12-27

## Context

A single 2D view cannot uniquely determine hidden geometry. Generative models predict unseen surfaces and can hallucinate plausible but incorrect completions.

## Decision

Provide deterministic 2.5D and optional learned full-object generation. AI-generated hidden surfaces are recorded and labeled as inferred. Preserve source image, model/weight version, preprocessing, prompts/constraints, settings and runtime provenance. Do not present single-image generation as photogrammetric measurement.

## Consequences

UI discloses that unseen sides are synthesized. Quality separates visible-view agreement from hidden-surface plausibility. Review model licensing separately. Remote inference requires transfer consent.
