# AI Integration Architecture

## Principle

Photogrammetry/geometric validation remain deterministic evidence-based baseline. AI is optional, user-invoked, non-destructive and provenance-aware. No provider is required for normal projects.

## Assistance categories

1. Capture QA: blur/exposure/duplicate/coverage classification.
2. Segmentation/masks: foreground isolation, dynamic-object removal and background masks.
3. Image derivatives: optional denoise/deblur/inpainting as new assets; never overwrite sources.
4. Geometry: semantic labels, hole classification and proposed repairs.
5. Splats: semantic tagging, culling/pruning suggestions and image-space cleanup.
6. Single-image generation: synthesize plausible hidden geometry using learned priors.
7. Workflow assistance: explain diagnostics or produce CLI manifests from chosen settings.

## Provider boundary

Use capability-oriented providers, not vendor-specific domain types. Provider declares operation, input/output schema, limits, model/version, execution location and known data retention. Candidate paths: local browser inference, native runtime and user-configured remote endpoints.

No provider configured means AI controls are disabled; deterministic workflows remain usable.

## Data handling

Before remote action, disclose media/derived files sent, destination and known retention. Require explicit confirmation. Never upload on startup or project open. Credentials never enter CSR bundle/localStorage. Use server secret storage or OS credentials. Redact tokens, signed URLs, paths and sensitive metadata from logs.

## Geometry provenance

Record provider/model/version, operation, inputs, settings, approval and timestamp. Keep original/inferred geometry separable. Label synthetic/inferred content and support undo/revert. Use sidecar provenance where formats cannot store it.
