# Updater Setup (one-time)

Mail Agent uses the [Tauri updater plugin](https://v2.tauri.app/plugin/updater/) to deliver
in-app updates. Before publishing the first release you must generate a signing keypair and
configure the GitHub Actions secrets.

---

## 1. Generate the signing keypair

```bash
# Requires cargo-tauri CLI
cargo install tauri-cli --version "^2"

# Generate an Ed25519 keypair
cargo tauri signer generate -w ~/.tauri/mail-agent.key
```

Output example:
```
Public key:  dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk…
Private key: <written to ~/.tauri/mail-agent.key>
```

---

## 2. Set the public key in `tauri.conf.json`

Replace the placeholder in `src-tauri/tauri.conf.json`:

```json
"plugins": {
  "updater": {
    "active": true,
    "pubkey": "<paste public key here>",
    ...
  }
}
```

Change `"active": false` → `"active": true` at the same time.

---

## 3. Add GitHub Actions secrets

Go to **Settings → Secrets and variables → Actions** in the GitHub repository and add:

| Secret name                          | Value |
|--------------------------------------|-------|
| `TAURI_SIGNING_PRIVATE_KEY`          | Contents of `~/.tauri/mail-agent.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Passphrase chosen during generation (leave blank if none) |

---

## 4. macOS code signing & notarization

Additional secrets required for macOS:

| Secret name                  | How to obtain |
|------------------------------|---------------|
| `APPLE_CERTIFICATE`          | Export your **Developer ID Application** cert from Keychain as `.p12`, then `base64 -i cert.p12` |
| `APPLE_CERTIFICATE_PASSWORD` | Password chosen during `.p12` export |
| `APPLE_SIGNING_IDENTITY`     | Run `security find-identity -v -p codesigning` — copy the full string, e.g. `Developer ID Application: ACME Corp (AB12CD34EF)` |
| `APPLE_ID`                   | Your Apple ID email used to log in to developer.apple.com |
| `APPLE_PASSWORD`             | App-specific password from [appleid.apple.com](https://appleid.apple.com) → Security → App-Specific Passwords |
| `APPLE_TEAM_ID`              | 10-character Team ID from [developer.apple.com/account](https://developer.apple.com/account) → Membership |

---

## 5. Tag and release

```bash
# Bump all manifests to the new version
./scripts/bump-version.sh 0.2.0

# Update CHANGELOG.md (move Unreleased entries to [0.2.0])
$EDITOR CHANGELOG.md

# Commit, sign the tag, and push
git add package.json src-tauri/Cargo.toml src-tauri/tauri.conf.json CHANGELOG.md
git commit -m "chore: release v0.2.0"
git tag v0.2.0 -s -m "v0.2.0"
git push && git push --tags
```

The `release.yml` workflow fires on the tag push, runs validation, builds on all
three platforms, creates a draft GitHub release, and uploads the SBOM. Promote the
draft to a published release after reviewing the artifacts.

---

## Updater endpoint

The update manifest is served from GitHub Releases at:

```
https://github.com/Eranl1975/mail-agent/releases/latest/download/latest.json
```

`tauri-apps/tauri-action` generates this file automatically for each release.

---

## Rollback

If a release is defective:
1. Delete (or yank) the GitHub release — existing installs will not auto-update.
2. Re-publish the previous release as `latest`.
3. The updater will offer the rollback version on next check-in.
