# Hardening Checklist

## Milestone A — Secure shell
- [ ] App signed with valid code signing certificate (per-platform)
- [ ] SQLCipher encryption key stored in OS keychain (never on disk)
- [ ] `cargo audit` passes with no critical/high CVEs
- [ ] `npm audit` passes with no critical/high CVEs
- [ ] `cargo clippy -- -D warnings` passes
- [ ] No hardcoded secrets, tokens, or API keys in source (`gitleaks` clean)
- [ ] CSP header enforced (no remote scripts, no remote fonts, no inline eval)
- [ ] Tauri capabilities file: only required commands exposed
- [ ] `contextIsolation` confirmed active (Tauri v2 default)
- [ ] DevTools disabled in release build
- [ ] Telemetry disabled by default
- [ ] No analytics events fired on startup

## Milestone B — Provider connectivity
- [ ] Gmail OAuth PKCE flow tested (no implicit flow, no client_secret in code)
- [ ] Microsoft Graph OAuth PKCE flow tested
- [ ] IMAP TLS 1.2+ enforced (TLS 1.3 preferred)
- [ ] Cert chain verification cannot be disabled by user
- [ ] Token refresh tested for both providers
- [ ] Revoke/disconnect removes all local tokens from keychain
- [ ] Loopback redirect URI bound on random port, released after auth

## Milestone C — Mail processing
- [ ] Path traversal check on all file write paths (dunce::canonicalize)
- [ ] Attachment filename stripped to basename before saving
- [ ] Unicode normalization applied to filenames
- [ ] Size limit enforced before download (per attachment + per message)
- [ ] .eml content hash computed and stored
- [ ] Classification rules: regex ReDoS mitigation (size limit + input truncation)
- [ ] Email body NOT passed to rule engine (metadata/subject only)
- [ ] HTML not rendered in renderer (body shown from local .eml via asset protocol only)

## Milestone D — Voice reply
- [ ] Audio buffer zeroized after transcription
- [ ] Cloud ASR gated by explicit consent record
- [ ] Consent record written to audit log before cloud call
- [ ] Draft shown in full before any send action
- [ ] `user_confirmed=true` can only be set by explicit UI button click
- [ ] Send action requires `PolicyEngine::authorize(SendEmail, user_approved=true)`
- [ ] Audit log: voice_recording_started → transcription_completed → draft_generated → send_approved → send_succeeded

## Milestone E — Hardening
- [ ] Dependency review enforced in CI (cargo deny, npm audit)
- [ ] SBOM generated at release time (cargo-sbom or syft)
- [ ] Releases signed (code signing + tauri updater signature)
- [ ] Updater rejects package if signature verification fails
- [ ] Security tests: prompt injection corpus (10+ patterns)
- [ ] Security tests: path traversal corpus (10+ patterns)
- [ ] Security tests: oversized attachment DoS
- [ ] Security tests: corrupted DB recovery
- [ ] Security tests: update signature failure
- [ ] Static analysis: `cargo clippy`, `semgrep` rules for Rust
- [ ] IPC surface review: no unintended commands exposed
- [ ] OAuth redirect tampering test: non-localhost redirect rejected

## Ongoing
- [ ] Dependabot PRs reviewed weekly
- [ ] `cargo audit` and `npm audit` run in CI on every PR
- [ ] Gitleaks secret scan on every commit
- [ ] Audit log HMAC key rotation procedure documented
- [ ] DB encryption key rotation procedure documented
