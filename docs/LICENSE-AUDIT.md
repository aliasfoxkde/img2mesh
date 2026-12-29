# License Audit

This document tracks license compliance for img2mesh dependencies, assets and model packages.

## Project License

img2mesh is licensed under the MIT License. See `LICENSE` file for details.

## Dependency Licenses

### Core Dependencies

| Crate | Version | License | Notes |
|-------|---------|---------|-------|
| serde | 1.x | MIT OR Apache-2.0 | Dual licensed |
| serde_json | 1.x | MIT OR Apache-2.0 | Dual licensed |
| thiserror | 2.x | MIT OR Apache-2.0 | Dual licensed |
| anyhow | 1.x | MIT OR Apache-2.0 | Dual licensed |
| image | 0.25.x | MIT OR Apache-2.0 | Dual licensed |
| clap | 4.x | MIT OR Apache-2.0 | Dual licensed |
| axum | 0.8.x | MIT | |
| tokio | 1.x | MIT OR Apache-2.0 | Dual licensed |
| leptos | 0.8.x | MIT OR Apache-2.0 | Dual licensed |
| rmcp | 3.x | MIT | |
| schemars | 1.x | MIT OR Apache-2.0 | Dual licensed |

### WASM Dependencies

| Crate | Version | License | Notes |
|-------|---------|---------|-------|
| wasm-bindgen | 0.2.x | MIT OR Apache-2.0 | Dual licensed |
| js-sys | 0.3.x | MIT OR Apache-2.0 | Dual licensed |
| web-sys | 0.3.x | MIT OR Apache-2.0 | Dual licensed |
| console_error_panic_hook | 0.1.x | MIT OR Apache-2.0 | Dual licensed |
| pulldown-cmark | 0.13.x | MIT OR Apache-2.0 | Dual licensed |

## Model Package Licenses

### TripoSR

- **Code License:** MIT
- **Weights License:** MIT (per upstream repository)
- **Status:** Research/planned, not yet integrated
- **Notes:** Community ONNX/WebGPU conversion exists (~485 MB INT8). License must be re-verified before redistribution.

### TripoSG

- **Code License:** Stability AI Community License
- **Weights License:** Stability AI Community License
- **Status:** Research/planned, not yet integrated
- **Notes:** USD 1M annual-revenue enterprise threshold. Not ideal for broadly permissive project distribution.

### TRELLIS.2

- **Code License:** MIT (per upstream)
- **Weights License:** MIT (per upstream)
- **Status:** Research/planned, not yet integrated
- **Notes:** 4B parameters, requires 24 GB GPU memory. Not a browser model.

## Asset Licenses

### Test Fixtures

- All fixtures in `fixtures/` are licensed under MIT unless otherwise noted
- Third-party data must include license attribution in fixture README

### Documentation

- All documentation in `docs/` is licensed under MIT
- External references must include proper attribution

## Audit Process

1. **Before adding dependency:** Check license compatibility with MIT
2. **Before adding model:** Verify code, weights and auxiliary asset licenses
3. **Before redistributing:** Confirm all assets can be legally redistributed
4. **Regular audit:** Review dependencies quarterly for license changes

## License Compatibility

img2mesh (MIT) is compatible with:
- MIT
- Apache-2.0
- BSD-2-Clause
- BSD-3-Clause
- ISC
- Unlicense

img2mesh (MIT) is NOT compatible with:
- GPL (any version)
- AGPL
- SSPL
- Proprietary licenses without redistribution rights

## Compliance Checklist

- [ ] All dependencies have compatible licenses
- [ ] All model packages have verified licenses
- [ ] All assets have clear provenance
- [ ] Attribution requirements are met
- [ ] Redistribution rights are confirmed
- [ ] License texts are included where required

## References

- [SPDX License List](https://spdx.org/licenses/)
- [Choose a License](https://choosealicense.com/)
- [OSI Licenses](https://opensource.org/licenses/)