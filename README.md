# Mail Agent

Secure, local-first desktop email agent.

**Status:** Active development — skeleton + P0 stubs (Milestone A in progress)

## Principles

- Local-first by default
- No telemetry by default
- No cloud AI by default
- Least privilege at every layer
- Human-in-the-loop for all irreversible actions
- No remote content rendered inside the app window

## Tech stack

| Layer | Technology |
|-------|-----------|
| Framework | Tauri v2 |
| Core | Rust 1.80+ |
| Frontend | React 18 + TypeScript 5 |
| Database | SQLite + SQLCipher (AES-256) |
| Secrets | OS keychain (keyring crate) |
| HTTP | reqwest + rustls (no OpenSSL) |
| Auth | OAuth2 PKCE (browser-based, loopback) |
| ASR | Whisper local (feature-gated) |
| CI | GitHub Actions |

## Supported providers (planned)

| Provider | Status |
|----------|--------|
| Gmail | Stub (P0) |
| Microsoft 365 / Outlook | Stub (P0) |
| Generic IMAP/SMTP | Stub (P0) |
| Yahoo / AOL | P2 |
| iCloud | P2 |

## Development setup

### Prerequisites
- Rust 1.80+ (`rustup`)
- Node.js 22+
- Tauri v2 CLI: `cargo install tauri-cli`
- Platform dependencies: see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

### Run

```bash
npm install
npm run dev
```

### Build

```bash
npm run build
```

### Tests

```bash
# Rust
cd src-tauri && cargo test

# Frontend
npm run test
```

### Security checks

```bash
cd src-tauri && cargo audit
npm audit
cd src-tauri && cargo clippy -- -D warnings
```

## Documentation

- [Architecture](docs/architecture.md)
- [Threat Model](docs/threat-model.md)
- [Audit Log Schema](docs/audit-log-schema.md)
- [Consent Screens](docs/consent-screens.md)
- [Hardening Checklist](docs/hardening-checklist.md)
- [Release Checklist](docs/release-checklist.md)

## Milestones

| Milestone | Description | Status |
|-----------|-------------|--------|
| A | Secure shell (encrypted DB, keychain, no telemetry) | In progress |
| B | Provider connectivity (Gmail, Microsoft, IMAP) | Planned |
| C | Mail processing (sync, .eml, taxonomy, notifications) | Planned |
| D | Voice reply (record → transcribe → draft → approve → send) | Planned |
| E | Hardening (signed releases, security tests) | Planned |

## License

AGPL-3.0 — see [LICENSE](LICENSE).
