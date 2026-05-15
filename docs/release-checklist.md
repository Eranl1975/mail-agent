# Release Checklist

## Pre-release
- [ ] All P0 acceptance criteria met (per spec milestones A–E)
- [ ] `cargo test` passes with no failures
- [ ] `npm run test` passes with no failures
- [ ] `cargo audit` — no critical/high CVEs
- [ ] `npm audit` — no critical/high CVEs
- [ ] `cargo clippy -- -D warnings` clean
- [ ] `gitleaks detect` — no secrets found
- [ ] SBOM generated and attached to release
- [ ] Changelog updated
- [ ] Version bumped in `Cargo.toml` and `tauri.conf.json` and `package.json`

## Build
- [ ] Build on all target platforms: Windows, macOS, Linux
- [ ] Tauri build artifacts verified (exe/dmg/AppImage)
- [ ] Binary size within acceptable range
- [ ] Code signing applied (per platform)
  - Windows: Authenticode signature
  - macOS: Developer ID + notarization
  - Linux: GPG signature on AppImage/deb/rpm

## Updater
- [ ] Tauri updater signature generated and attached to release
- [ ] Updater endpoint updated to point to new release
- [ ] Signature verification tested on a fresh install
- [ ] Rollback path documented

## Post-release
- [ ] GitHub release created with assets + SBOM
- [ ] Release notes published
- [ ] Security advisory issued if this release fixes a vulnerability
- [ ] Version tag pushed: `git tag v{version} -s` (signed tag)
