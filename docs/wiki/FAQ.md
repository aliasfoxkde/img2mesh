# FAQ

## Is img2mesh available now?

No. The repository is establishing architecture, requirements and roadmap first.

## Does it run entirely in browser?

The target is browser-first CSR. Some processing/inference runs in WASM. Large MVS and Gaussian training may need native or optional remote compute.

## Can one image produce a complete object?

The AI mode predicts plausible hidden surfaces including back/sides/top/bottom. These are generated estimates, not observations. Deterministic relief mode does not infer hidden sides.

## Will images be uploaded?

The default browser-only workflow is intended to remain local. Remote processing/AI calls require explicit action and data-transfer disclosure.

## Which outputs?

Three first-class outputs: mesh, point cloud and Gaussian splat. Format support will be versioned.

## Can it use drone GPS/RTK?

Planned. GPS/IMU are pose priors with accuracy/source. GCP/RTK/PPK require declared coordinate systems and QA.

## Is AI required?

No. AI is optional. Normal photogrammetry and deterministic 2.5D do not require it.
