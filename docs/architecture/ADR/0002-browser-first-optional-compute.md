# ADR 0002: Browser-First with Optional Compute Backends

- Status: Accepted.
- Date: 2026-12-27

## Context

MVS, meshing, splat optimization and single-image inference can be compute/memory intensive. Browser capabilities vary and GitHub Pages cannot be assumed to provide cross-origin isolation.

## Decision

Browser CSR is default and works without backend. Use WASM/workers for supported tasks and previews. Offer local native and remote workers for heavier jobs. Detect capability and show execution mode explicitly.

GitHub Pages is compatibility baseline without custom response headers. Cloudflare Pages may enable COOP/COEP if resources comply. SSR is optional.

## Consequences

Jobs need resource estimates, backend choice and fallback. Browser/native projects remain compatible. Remote processing needs consent, transfer disclosure, auth, cancellation and retention policy.
