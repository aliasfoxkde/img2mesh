# ADR 0003: Three Distinct Output Representations

- Status: Accepted.
- Date: 2026-12-27

## Context

Meshes, point clouds and Gaussian splats have different primitives, operations and render pipelines.

## Decision

Model each as separate typed artifact with representation-specific validation, processors, viewer modes and format adapters. Shared project, coordinate, camera and provenance concepts remain common. Point cloud is a valid final result. Gaussian splats are optimized from calibrated views, not created by relabeling a mesh.

## Consequences

The UI exposes modes only when artifact exists. Format loss is representation-specific. Tests use separate fixtures and quality metrics.
