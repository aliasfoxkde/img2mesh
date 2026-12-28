# Build and Deployment

## Execution and packaging targets

| Target | Output | Current status |
|---|---|---|
| Browser CSR | Static HTML/CSS/JS/WASM | Leptos shell bootstrapped; viewer/compute not complete |
| GitHub Pages | Static CSR site | Workflow configured for `main`; repository Pages setting must use GitHub Actions |
| Cloudflare Pages | Same static output with optional COOP/COEP | Optional headers file prepared; deployment not configured |
| Vercel/SSR | Optional public marketing/docs SSR | Not configured; editor remains CSR |
| CLI | Native executable | Starter `img2mesh` commands |
| HTTP API | Native Axum binary | Loopback health/capability API only |
| MCP | Native stdio executable | Capability and manifest-validation tools |
| Worker | Native CPU/GPU service | Planned |

## Local browser build

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
cd crates/web
trunk build --release --public-url /
```

## GitHub Pages

The Pages workflow builds the CSR app using the repository project path:

```bash
cd crates/web
trunk build --release --public-url /img2mesh/
```

In repository settings, set **Pages → Build and deployment → Source → GitHub Actions**. The workflow deploys the static output on pushes to `main`; it does not deploy from feature branches.

GitHub Pages cannot be assumed to provide arbitrary COOP/COEP response headers. The app must work without cross-origin isolation, threaded WASM or WebGPU. Browser compute needs compatible fallbacks.

## Cloudflare Pages

Build the same static output, then deploy `crates/web/dist` using a configured Cloudflare Pages project. The optional `crates/web/public/_headers` file supplies COOP/COEP and security headers when copied into the static output. Use cross-origin isolation only after verifying every subresource is same-origin or explicitly CORS/CORP compatible.

Example after creating a Pages project:

```bash
npx wrangler pages deploy crates/web/dist --project-name <your-pages-project>
```

No Cloudflare project or credentials are assumed by this repository.

## Vercel and SSR

SSR is optional for marketing/docs discovery only. Do not couple the editor, project state or reconstruction jobs to SSR or short-lived serverless request lifetimes. A later Vercel adapter may render public routes while the application itself remains CSR.

## Native releases

Release builds must eventually include supported target triples, toolchain version, checksum, SBOM, license notices, changelog and schema migration policy. Cross-platform support is not claimed until CI build and smoke-test evidence exists.

## Secrets

No provider API key, signing key or deployment credential belongs in frontend assets or committed configuration. Use repository Actions secrets/OIDC for deployment and server/native credential storage for inference providers.
