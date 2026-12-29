# Release Packaging

This document describes the release packaging process for img2mesh.

## Release Artifacts

### Native Binaries

- **Linux x86_64:** `img2mesh-linux-x86_64.tar.gz`
- **Linux ARM64:** `img2mesh-linux-arm64.tar.gz`
- **macOS x86_64:** `img2mesh-macos-x86_64.tar.gz`
- **macOS ARM64 (Apple Silicon):** `img2mesh-macos-arm64.tar.gz`
- **Windows x86_64:** `img2mesh-windows-x86_64.zip`

### WASM Bundle

- **Browser bundle:** `img2mesh-wasm.tar.gz` (includes WASM, JS, HTML, CSS)

### Source

- **Source tarball:** `img2mesh-X.Y.Z-src.tar.gz`
- **Git tag:** `vX.Y.Z`

## Build Process

### Prerequisites

```bash
# Install Rust toolchain
rustup toolchain install stable
rustup component add rustfmt clippy
rustup target add wasm32-unknown-unknown

# Install Trunk (for WASM builds)
cargo install trunk --locked
```

### Native Builds

```bash
# Linux x86_64
cargo build --release --target x86_64-unknown-linux-gnu

# Linux ARM64
cargo build --release --target aarch64-unknown-linux-gnu

# macOS x86_64
cargo build --release --target x86_64-apple-darwin

# macOS ARM64
cargo build --release --target aarch64-apple-darwin

# Windows x86_64
cargo build --release --target x86_64-pc-windows-msvc
```

### WASM Build

```bash
cd crates/web
trunk build --release --public-url /img2mesh/
```

## Packaging Steps

### 1. Version Bump

Update version in `Cargo.toml`:

```toml
[workspace.package]
version = "X.Y.Z"
```

### 2. Changelog Update

Update `CHANGELOG.md` with:
- New features
- Bug fixes
- Breaking changes
- Dependency updates
- License changes

### 3. Build Artifacts

```bash
# Build all targets
./scripts/build-release.sh

# Create WASM bundle
cd crates/web && trunk build --release
```

### 4. Create Archives

```bash
# Native binaries
tar -czf img2mesh-X.Y.Z-linux-x86_64.tar.gz -C target/x86_64-unknown-linux-gnu/release img2mesh
tar -czf img2mesh-X.Y.Z-macos-arm64.tar.gz -C target/aarch64-apple-darwin/release img2mesh

# WASM bundle
tar -czf img2mesh-X.Y.Z-wasm.tar.gz -C crates/web/dist .

# Source
git archive --format=tar.gz --prefix=img2mesh-X.Y.Z/ v${X.Y.Z} > img2mesh-X.Y.Z-src.tar.gz
```

### 5. Checksums

```bash
sha256sum img2mesh-X.Y.Z-* > checksums.txt
```

### 6. SBOM (Software Bill of Materials)

```bash
cargo cyclone > sbom.cdx.json
```

### 7. License Audit

Run license audit:

```bash
cargo license > licenses.txt
```

Verify all licenses are compatible with MIT.

## Release Checklist

- [ ] Version bumped in `Cargo.toml`
- [ ] `CHANGELOG.md` updated
- [ ] All tests passing (`cargo test --workspace`)
- [ ] Clippy clean (`cargo clippy --workspace -- -D warnings`)
- [ ] Formatting clean (`cargo fmt --all -- --check`)
- [ ] WASM build successful
- [ ] All target builds successful
- [ ] Archives created
- [ ] Checksums generated
- [ ] SBOM generated
- [ ] License audit completed
- [ ] Git tag created (`vX.Y.Z`)
- [ ] Release notes written
- [ ] GitHub release created
- [ ] Documentation updated

## Distribution

### GitHub Releases

1. Create new release from tag `vX.Y.Z`
2. Upload all artifacts
3. Include release notes
4. Attach checksums

### Package Managers

- **crates.io:** `cargo publish` (if publishing as library)
- **Homebrew:** Create formula for macOS/Linux
- **Snap:** Create snap package for Linux
- **WinGet:** Create manifest for Windows

## Reproducible Builds

To ensure reproducible builds:

1. Use locked dependencies (`Cargo.lock` committed)
2. Pin toolchain versions (`rust-toolchain.toml`)
3. Use consistent build environment (Docker)
4. Verify checksums match expected values
5. Document build environment in release notes

## Security

- Sign releases with GPG key
- Verify signatures before distribution
- Document security policy in `SECURITY.md`
- Report security vulnerabilities responsibly

## References

- [Rust Cross-Compilation](https://rust-lang.github.io/rustup/cross-compilation.html)
- [Trunk Documentation](https://trunkrs.dev/)
- [GitHub Releases](https://docs.github.com/en/repositories/releasing-projects-on-github)