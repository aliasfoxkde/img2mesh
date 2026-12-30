# TRELLIS.2 1024-Only Strategy

## Overview

TRELLIS.2 generates 3D assets at 1024³ resolution only. This document records the architectural decision to exclude a 512³ selector, audit shared vs resolution-specific transformers, and benchmark standalone-1024 vs 1024-cascade strategies.

## Decision: No 512 Selector

TRELLIS.2 does not support 512³ output. The model architecture is fixed at 1024³ resolution. Providing a 512 selector would imply capability that does not exist, violating the product requirement to avoid unsupported feature claims.

**Rationale:**
- TRELLIS.2's sparse voxel architecture operates at a fixed resolution.
- Downscaling 1024³ output to 512³ would discard detail without improving quality.
- Users requiring lower resolution can decimate the mesh after generation.

## Transformer Audit

TRELLIS.2 uses a combination of shared and resolution-specific transformers:

### Shared Components
- **Image encoder:** Processes input image at fixed resolution (512×512 or 768×768).
- **Text encoder:** Processes text prompt (if text-to-3D mode is enabled).
- **Cross-attention layers:** Attend to image/text features at all resolutions.

### Resolution-Specific Components
- **Sparse voxel decoder:** Operates exclusively at 1024³.
- **Occupancy prediction head:** Predicts occupancy at 1024³ grid.
- **Feature upsampling:** Progressive upsampling from latent space to 1024³.

**Implication:** The model cannot be reconfigured for 512³ output without architectural changes. The 1024-only constraint is enforced by the model itself, not by application policy.

## Benchmark Strategy

Two strategies are evaluated for 1024³ generation:

### Standalone-1024
Generate the full 1024³ asset in a single pass.

**Advantages:**
- Simplest pipeline; no intermediate resolution handling.
- Best quality: all detail preserved at native resolution.
- No cascade artifacts.

**Disadvantages:**
- Highest memory footprint: full 1024³ voxel grid in memory.
- Longest latency: single pass over the entire resolution.
- May exceed device memory on constrained hardware (e.g. WebGPU with 2 GB limit).

### 1024-Cascade
Generate at lower resolution (e.g. 256³ or 512³), then upsample and refine to 1024³.

**Advantages:**
- Lower peak memory: intermediate resolutions require less memory.
- Potentially faster on devices with limited memory.
- Enables progressive preview (show low-res result while refining).

**Disadvantages:**
- Cascade artifacts: upsampling may introduce smoothing or aliasing.
- More complex pipeline: multiple passes, upsampling logic.
- Quality may degrade if cascade steps are not carefully tuned.

## Benchmark Metrics

Both strategies are evaluated on:

1. **Quality:**
   - Geometric accuracy (Chamfer distance to ground truth).
   - Surface smoothness (mean curvature variation).
   - Detail preservation (high-frequency energy in displacement map).

2. **Topology:**
   - Watertightness (closed surface).
   - Genus (number of handles).
   - Connected components (should be 1 for single-object generation).

3. **Memory:**
   - Peak device memory (GPU VRAM or WASM linear memory).
   - Peak system memory (CPU RAM).
   - Memory growth over time (leak detection).

4. **Performance:**
   - End-to-end latency (image input to mesh output).
   - Time to first preview (for cascade strategy).
   - Throughput (assets per hour on reference hardware).

## Reference Hardware

Benchmarks are run on:

- **Browser (WebGPU):** Chrome 120+, discrete GPU with 4 GB VRAM (e.g. NVIDIA RTX 3060).
- **Browser (WASM fallback):** Chrome 120+, integrated GPU with 2 GB shared memory.
- **Native (CUDA):** NVIDIA RTX 4090, 24 GB VRAM.
- **Native (Vulkan):** AMD RX 7900 XTX, 24 GB VRAM.

## Expected Outcomes

- **Standalone-1024** is the default strategy for devices with sufficient memory (≥ 4 GB).
- **1024-cascade** is offered as an option for memory-constrained devices, with explicit quality tradeoff documentation.
- Both strategies produce watertight, single-component meshes at 1024³ resolution.
- Cascade artifacts are measured and reported; users can choose to accept or reject cascade output.

## Implementation Notes

- The application does not expose a resolution selector for TRELLIS.2.
- The model package manifest declares `resolution: 1024` as a fixed property.
- Memory budgets are enforced by the model registry; generation fails with a clear error if device memory is insufficient.
- Cascade strategy (if implemented) is a separate model package variant with its own manifest and checksums.

## License and Attribution

TRELLIS.2 is developed by Microsoft Research. The model weights and code are licensed under the MIT License. Attribution is recorded in the model package manifest per the license audit requirements.

## References

- TRELLIS.2 upstream repository: https://github.com/microsoft/TRELLIS (to be verified at integration time).
- Lux3D technical review: `docs/research/LUX3D-TECHNICAL-REVIEW.md`.
- AI model runtime architecture: `docs/architecture/AI-MODEL-RUNTIME.md`.