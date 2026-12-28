# Deterministic relief mask example

`rounded-object.json` is a small 5 × 5 binary foreground mask. `true` pixels are extruded into a closed prism-like triangle mesh.

Run:

```bash
cargo run -p img2mesh-cli -- relief --mask examples/masks/rounded-object.json --depth 0.2 --output rounded-object.obj
```

The request wrapper in `rounded-object-request.json` is ready for `POST /api/v1/relief`.

The mask is illustrative, not an image segmentation result. This operation is 2.5D silhouette extrusion and does not reconstruct unseen geometry.
