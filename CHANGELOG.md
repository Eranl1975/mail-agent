# Changelog

All notable changes to Mail Agent are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Added
- Settings > Quarantine: restore quarantined mail, or permanently delete mail quarantined more than 30 days ago
- Mail the user restored is not quarantined again

### Security and data safety
- IMAP move can no longer expunge unrelated messages: `UID MOVE`, or `UID EXPUNGE` of exactly the moved message; never a plain `EXPUNGE`
- Automatic cleanup after a sync only quarantines. Permanent deletion needs explicit approval (or `--delete-this-run` on the command line)
- Dry run reaches every cleanup mode and changes nothing
- A message can be moved or opened only through the account that owns it

### Fixed
- Background cleanup looks in the folder of the account's address (it used an internal id and never found any mail), runs only when mail was added, and can be turned off in Settings > Quarantine
- The app may call its cleanup command (its permission was missing), and installers include the cleanup script
- Gmail sync reads every page, stores a history cursor, and falls back to a full sync when the cursor expired
- Messages, removals and the sync cursor are stored in one transaction
- Long non-ASCII subjects no longer panic in rule matching
- Connecting to an IMAP server no longer panics while setting up TLS

### Changed
- Dependencies updated to releases without known vulnerabilities, including SQLCipher 4.20, Tauri 2.13 and lettre 0.11.27. Building now needs Rust 1.90

---

## [0.3.0] — 2026-08-01

### Added

#### Automated cross-platform installation
- `scripts/setup.ps1` — one-command Windows setup: auto-installs Python 3.12, Git, Node.js 22, Rust, Strawberry Perl, and VS Build Tools via winget; installs pip and npm dependencies; runs health check
- `scripts/setup.sh` — one-command macOS/Linux setup: auto-installs prerequisites via Homebrew (macOS), apt/dnf/pacman (Linux); installs Rust via rustup, Node.js via NodeSource; generates macOS `icon.icns` from `icon.png`; installs pip and npm dependencies; runs health check
- `scripts/setup.bat` — Windows CMD wrapper that launches the PowerShell setup script (double-click friendly)
- macOS `icon.icns` auto-generation from `icon.png` using built-in `sips` + `iconutil` tools

#### Linux support
- Linux added to system requirements table and storage locations in user manual
- Setup script supports Ubuntu/Debian (apt), Fedora/RHEL (dnf), and Arch Linux (pacman)
- Automatic installation of Tauri system libraries (WebKitGTK, GTK3, libsecret, etc.)

### Changed
- User manual Section 3 (Installation) completely rewritten with one-command quick install for all platforms
- User manual Section 8 (Desktop Application) expanded with build instructions, installer locations, and per-platform install steps
- User manual Section 9 (Storage) now includes Linux path
- User manual troubleshooting updated with macOS/Linux scheduler instructions

---

## [0.2.0] — 2026-07-24

### Added

#### macOS support
- Platform-aware mail data directory resolution via `dirs` crate + `#[cfg(target_os)]`
  - Windows: `C:\MailAgentEmails\accounts\` (backward-compatible)
  - macOS: `~/Library/Application Support/MailAgent/emails/accounts/`
  - Linux: `$XDG_DATA_HOME/mailagent/emails/accounts/`
- macOS LaunchAgent scheduler (`--install-scheduler` on macOS creates a launchd plist)
- Cross-platform integration tests: path resolution, keyring roundtrip, loopback listener
- `docs/macos-signing-setup.md` — step-by-step guide for Apple Developer cert + notarization
- `MAIL_AGENT_BASE_DIR` environment variable override for custom storage location

### Changed

- Python scripts (`sync_gmail.py`, `mail_cleanup.py`, `generate_manual_pdf.py`) now auto-detect platform and use the correct default paths
- User manual updated with macOS installation, sync, and scheduling instructions
- `.cargo/config.toml` no longer hardcodes a Windows-specific MSVC linker path
- `resolve_mail_data_dir()` is now public for integration testing

### Fixed

- Hardcoded `C:\MailAgentEmails\accounts` path in `lib.rs` replaced with platform-aware function
- Hardcoded Windows paths in `messages.rs` comment

### Known limitations

- macOS builds use ad-hoc signing (no Apple Developer cert configured yet)
- macOS Gatekeeper will show "unidentified developer" warning until notarization is set up

---

## [0.1.0] — 2026-05-23

### Added

#### Core infrastructure (Milestone A)
- Tauri v2 application skeleton with secure IPC surface
- SQLCipher-encrypted local database with 7-table schema (accounts, messages, attachments, folders, rules, settings, audit_log)
- OS-keychain credential store via `keyring` (Windows DPAPI / macOS Keychain / Linux Secret Service)
- HMAC-signed JSONL audit log — tamper-evident, append-only
- Per-action policy engine: prompt-injection protection + human-in-the-loop approval gate
- AES-256-GCM envelope encryption for sensitive fields

#### Email providers (Milestone B)
- Gmail OAuth2 PKCE flow — loopback redirect, system browser via tauri-plugin-shell
- Microsoft Graph OAuth2 PKCE flow
- IMAP/TLS provider with async-imap + tokio-rustls (rustls-only, no OpenSSL)
- SMTP via lettre with rustls (no native TLS)
- Delta sync: incremental fetch, deduplicated by message-ID

#### Mail processing (Milestone C)
- .eml download with SHA-256 content-hash integrity check
- MIME attachment extraction with safe filename sanitisation (path-traversal prevention)
- 50 MB per-attachment cap
- Taxonomy routing via configurable rule engine

#### Voice drafts (Milestone D)
- Audio recording via cpal (system default device)
- OpenAI Whisper transcription stub (whisper cargo feature, off by default)
- AI draft generation + human approval gate before send

#### Classification engine (Milestone H)
- Rules-first classifier: Sender / Domain / Recipient / SubjectRegex / AttachmentExt / Keyword / Label / Exclusion / Priority rule types
- Priority ordering (lower value wins); first-match semantics
- ReDoS protection: pattern ≤512 chars, subject truncated to 1024 bytes
- AI pass recommended when no rule matches

#### Message body (Milestone G)
- Lazy MIME fetch on message select — on-disk .eml cache
- HTML body rendered in sandboxed `<iframe srcdoc>` (no scripts, no forms, no same-origin)
- Plain-text fallback in `<pre>`
- Attachment panel with in-browser download (Blob URL, no file-path exposure)

#### Sync & export (Milestone F)
- Configurable sync interval (minimum 60 s) with quiet-hours suppression
- TSV export with per-account scoping and human approval gate

#### CI/CD (Milestones E + K)
- GitHub Actions: cargo fmt, clippy (-D warnings), test, cargo-audit (--deny vulnerability), cargo-deny, gitleaks, npm audit
- 3-platform matrix: ubuntu-22.04, windows-latest, macos-latest
- Release pipeline: multi-platform Tauri builds + SBOM (syft/SPDX-JSON)
- 56 unit tests: policy engine (21), classification rules (22), safe_filename (13)

### Security

- All sensitive logic in Rust core; renderer has no FS/network/secret access
- CSP: `default-src 'self'`; `frame-src 'none'`; `object-src 'none'`; `form-action 'none'`
- AI content never triggers irreversible actions (policy engine blocks at middleware layer)
- rustls throughout — no native TLS, no OpenSSL (enforced by cargo-deny)
- Known CVEs RUSTSEC-2026-0049/0098/0099/0104 in `rustls-webpki 0.101` (lettre transitive dep, no fix available upstream); documented in `deny.toml`

### Known limitations

- Voice ASR requires opt-in `whisper` cargo feature (off by default)
- Gmail and Microsoft providers require OAuth app registration by the operator
- Tauri updater not yet activated — see `docs/updater-setup.md` for one-time key generation

[Unreleased]: https://github.com/Eranl1975/mail-agent/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/Eranl1975/mail-agent/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Eranl1975/mail-agent/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Eranl1975/mail-agent/releases/tag/v0.1.0
