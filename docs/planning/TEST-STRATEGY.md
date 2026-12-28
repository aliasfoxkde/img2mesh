# Test Strategy

## Layers

1. Unit: coordinate conversions, schemas, metadata normalization, geometry validation, algorithms and errors.
2. Property-based: transforms, serialization, mesh indices, cloud attributes, splat parameters and numeric edge cases.
3. Golden fixtures: capture sets with expected camera/point/mesh/splat statistics and tolerances.
4. Integration: import → QA → stages → save → reopen → export.
5. Native/WASM parity: shared algorithms agree within documented numeric tolerance.
6. Browser E2E: routes/path prefixes, IndexedDB, file handling, worker progress/cancel and viewer interactions.
7. Security: malformed files, archive traversal/bombs, parser fuzzing, exhaustion and MCP confinement.
8. Performance: runtime, peak memory, CPU/GPU, WASM size, first load, frame time and storage throughput.

## Dataset classes

Maintain redistributable fixtures for: known-pose textured object; low-texture/repeated-pattern object; detailed object; room/interior; outdoor wide-depth scene; aerial nadir/oblique with telemetry; mixed camera/lens; reflective/transparent/dynamic failure cases; large point cloud; textured mesh; Gaussian splat scene; and single-image generation cases with ground truth where licensed.

Each fixture records source, license, size, image count, expected result, known limits and benchmark metadata.

## Metrics

- Camera: registered image ratio, pose error where ground truth exists, reprojection error and component connectivity.
- Cloud: completeness, accuracy, density, outlier fraction, normal consistency and color validity.
- Mesh: surface distance, completeness, topology, triangle count, texture coverage and seam quality.
- Splat: held-out view quality (PSNR/SSIM or specified perceptual measure), primitive count, render time and memory.
- Single-image: visible-view agreement, shape similarity to hidden ground truth where available, plausibility, texture and topology; report inferred-surface uncertainty separately.
- Geospatial: horizontal/vertical residuals, CRS/unit validation, GCP residuals and independent checkpoint error.

No aggregate score replaces representation-specific metrics.

## Browser matrix

Test Chromium, Firefox and WebKit/Safari where possible, WebGL2-only and WebGPU devices, memory-constrained hardware, plus cross-origin-isolated and non-isolated hosting. GitHub Pages must not depend on COOP/COEP.
