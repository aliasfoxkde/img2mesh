# Runtime and Deployment

## Execution profiles

| Profile | Runtime | Best fit | Constraints |
|---|---|---|---|
| Browser CSR | WASM + Web Workers + WebGL2/WebGPU | Projects, intake, previews, import/export and bounded processing/inference | Browser memory/GPU, codecs, storage quota and isolation |
| Native local | CLI and optional local service | Larger CPU jobs, batch processing and local acceleration | User installs binary and optional native/GPU dependencies |
| Remote worker | API controller + queued CPU/GPU workers | Heavy MVS, splat optimization and high-end image-to-3D | Explicit transfer/consent, cost, auth, queue and retention |

## Browser deployment

Canonical frontend is static CSR built with Rust/WASM on GitHub Pages. Use path-safe assets, client-side routing, immutable cache versions and tested service-worker updates.

Cloudflare Pages can host the same build and add COOP/COEP using a _headers file. Cross-origin isolation may enable SharedArrayBuffer-backed WASM threading when every resource complies. This is optional, not a baseline assumption.

GitHub Pages is the baseline without arbitrary response headers. Normal build must work without SharedArrayBuffer and WebGPU.

## GPU and threading

WebGL2 is the baseline viewer target where available. WebGPU is optional; feature-detect browser, GPU and exact operators. Use workers; never run long jobs on UI thread. SharedArrayBuffer requires secure cross-origin isolation; threaded WASM has a fallback. SIMD, threads and GPU paths each need independent detection. Splat rendering and AI inference may need more capable hardware than mesh viewing.

## ONNX/browser AI

Evaluate ONNX Runtime Web with WebGPU first for image-to-3D, and WASM CPU only where performance is viable. Model files are lazy-loaded, version/hash checked and cached. Do not bundle hundreds of MB in initial app. Show exact download size, support and resource use before load. Validate exact model graph and browser/operator matrix; silent provider fallback is not assumed.

## CSR versus SSR

SSR is optional for marketing/docs discovery, not required for editor. Future Vercel may SSR public routes while editor remains CSR. Do not base reconstruction on server-rendered requests.

## Remote jobs

Long jobs do not fit short-lived serverless request lifetimes. API validates/queues, returns job ID, emits/polls progress, cancels where possible and provides artifacts under retention rules. Dedicated workers execute heavy jobs.

## Native packaging and secrets

Build reproducible per-target binaries with checksums. Local service binds loopback by default; LAN exposure is explicit/authenticated. Public CSR config contains public URLs/non-secret settings only. Provider keys remain on server/native side, never frontend bundles.
