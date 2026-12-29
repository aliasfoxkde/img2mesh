# Benchmark Fixtures

This directory contains benchmark fixtures for performance and quality validation.

## Fixture Categories

### Reconstruction Pipeline

- `capture_qa_small/`: 5 images with known quality issues (blur, exposure, duplicates)
- `sfm_small/`: 10 images with known camera poses for reprojection error validation
- `dense_small/`: 3 images with known depth ground truth
- `mesh_small/`: Point cloud with known surface for quality metrics

### Single-Image-to-3D

- `triposr_baseline/`: Reference images with expected TripoSR output characteristics
- `preprocessing_validation/`: Images for validating preprocessing contracts

### Gaussian Splat

- `splat_ply_small/`: Small PLY splat file for import validation
- `splat_validation/`: Splats with known invalid attributes for validation testing

### Geospatial

- `crs_validation/`: CRS definitions for validation testing
- `gcp_samples/`: Sample ground control points

## Usage

Fixtures are used by:
- Unit tests in `crates/core/tests/`
- Integration tests in `crates/cli/tests/`
- Performance benchmarks in `crates/core/benches/`
- Quality validation scripts in `scripts/`

## Adding Fixtures

1. Create fixture directory under `fixtures/`
2. Add README.md describing the fixture contents and expected results
3. Include ground truth data where applicable
4. Document license and provenance for any third-party data
5. Add fixture to relevant test suites

## License

Fixtures are licensed under the same terms as the img2mesh project (MIT) unless otherwise noted in individual fixture README files.