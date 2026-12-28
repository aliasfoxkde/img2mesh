# Troubleshooting

Expand as the implementation/backend matrix becomes available.

| Symptom | Likely cause | Diagnostic direction |
|---|---|---|
| WASM app will not load | Pages base path, stale cache or WASM MIME/build issue | Inspect network and deployment path |
| Threaded processing unavailable | Not cross-origin isolated | Use no-thread fallback or compatible Cloudflare deployment |
| WebGPU unavailable | Browser/device/driver/secure-context | Show capability report; use fallback/local compute |
| Camera solve fails | Low overlap, blur, motion, weak baseline or repeated patterns | Inspect QA, matches and component connectivity |
| GPS alignment poor | Accuracy/datum, timestamp or gimbal-frame mismatch | Inspect raw metadata, join report, CRS and residuals |
| Single-image result distorted | Bad mask/crop/background preprocessing or model limit | Review conditioning and model-specific requirements |
| Viewer slow | Too many primitives, no LOD or GPU memory pressure | Reduce density, stream chunks and inspect backend |
| Export lost fields | Target format cannot represent them | Read compatibility report and choose richer format |
| Storage quota reached | Browser storage limit | Export backup, clear derived cache or use local runtime |

Collect app version, browser, backend, format and anonymized diagnostics. Do not ask for private images unless essential and explicitly approved.
