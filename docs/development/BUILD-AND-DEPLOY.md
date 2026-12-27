# Build and Deployment

## Targets

| Target | Output | Hosting |
|---|---|---|
| Browser CSR | Static assets + WASM | GitHub Pages canonical; Cloudflare optional |
| Marketing/docs SSR | Optional server bundle | Vercel or similar if justified |
| CLI | Native executable | GitHub Releases |
| HTTP API | Native binary/container | User-hosted/optional control plane |
| MCP | Native stdio executable | MCP client |
| Worker | Native process/container | Local or managed CPU/GPU infrastructure |

## GitHub Pages

App must be static CSR, path-aware and independent of response headers not configurable on Pages. Threaded WASM is optional; non-threaded fallback is mandatory.

## Cloudflare Pages

Deploy same static bundle. Optional _headers config may add COOP/COEP. Verify all fonts, scripts, models and external resources before enabling isolation. Pages Functions/SSR must set headers in responses separately.

## Vercel/SSR

Adopt SSR only for a specific marketing/docs requirement. Editor remains client-side. Do not tie reconstruction to serverless timeouts.

## Releases

Build supported native targets, WASM/CSR, checksums, SBOM and license notices. Record toolchain/dependency versions, release notes and project-schema migration policy.

## Secrets

No provider secret or signing key in source/frontend assets. Use Actions OIDC or encrypted secrets for deployment. Public endpoints are config, not secrets.
