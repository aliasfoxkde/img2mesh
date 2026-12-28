# Repository Structure

Initial intended layout. Add source directories when working code is introduced; do not create empty/non-compiling crate placeholders.

~~~text
img2mesh/
├── .github/                 # CI, issue forms, policies, contribution
├── docs/
│   ├── architecture/ADR/
│   ├── development/
│   ├── planning/
│   ├── product/
│   ├── research/
│   ├── security/
│   └── wiki/
├── crates/                  # added with compiling workspace
│   ├── domain/
│   ├── core/
│   ├── formats/
│   ├── web/
│   ├── cli/
│   ├── server/
│   └── mcp/
├── samples/                 # only redistributable fixtures
├── scripts/
└── README.md
~~~

## Crate policy

Start with few workspace members; split on proven dependency/target boundaries. SfM, MVS, point-cloud, mesh, splat, image3d, geospatial, runtime and viewer are candidate module/crate boundaries. Do not split prematurely.

Domain crates cannot depend on UI/server/protocol/vendor model libraries. Native-only dependencies are behind adapters and target gates. Shared target-neutral code compiles to wasm32 when intended for browser.

## Assets and datasets

Keep large binaries/models out of git unless intentionally small and legally redistributable. Consider release assets or Git LFS only after quota/UX review. Record provenance, license and checksums.
