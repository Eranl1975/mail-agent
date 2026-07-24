# macOS Code Signing & Notarization Setup

This guide documents the steps required to configure production code signing and
notarization for Mail Agent on macOS. Until these steps are completed, macOS
builds will use **ad-hoc signing** (works for local development but not for
distribution).

---

## Prerequisites

1. An active [Apple Developer Program](https://developer.apple.com/programs/)
   membership ($99/year).
2. Xcode installed on a Mac (needed to manage certificates).

---

## Step 1: Create a Developer ID Application Certificate

1. Open **Xcode** -> **Settings** -> **Accounts** -> select your team.
2. Click **Manage Certificates** -> **+** -> **Developer ID Application**.
3. Alternatively, use the [Apple Developer portal](https://developer.apple.com/account/resources/certificates/list):
   - Create a **Developer ID Application** certificate.
   - Download and install the `.cer` file into your Keychain.

---

## Step 2: Export the Certificate as .p12

1. Open **Keychain Access** (`/Applications/Utilities/Keychain Access.app`).
2. Find the **Developer ID Application** certificate (under "My Certificates").
3. Right-click -> **Export** -> choose `.p12` format.
4. Set a strong password (you will need it for GitHub Secrets).
5. Base64-encode the file:
   ```bash
   base64 -i ~/Desktop/certificate.p12 | pbcopy
   ```

---

## Step 3: Generate an App-Specific Password

Apple requires an app-specific password for notarization (not your Apple ID login password).

1. Go to [appleid.apple.com](https://appleid.apple.com) -> **Sign-In and Security** -> **App-Specific Passwords**.
2. Click **Generate** -> name it `mail-agent-notarize`.
3. Copy the generated password.

---

## Step 4: Find Your Team ID

1. Visit [developer.apple.com/account](https://developer.apple.com/account).
2. Your Team ID is the 10-character alphanumeric string shown in the top-right
   or under Membership details.

---

## Step 5: Configure GitHub Secrets

Add the following secrets in your repository
(**Settings** -> **Secrets and variables** -> **Actions**):

| Secret Name                   | Value                                                    |
|-------------------------------|----------------------------------------------------------|
| `APPLE_CERTIFICATE`           | Base64-encoded `.p12` file contents (from Step 2)        |
| `APPLE_CERTIFICATE_PASSWORD`  | The password you set when exporting the `.p12`           |
| `APPLE_SIGNING_IDENTITY`      | `Developer ID Application: Your Name (TEAM_ID)`         |
| `APPLE_ID`                    | Your Apple ID email (e.g., `dev@example.com`)            |
| `APPLE_PASSWORD`              | App-specific password (from Step 3)                      |
| `APPLE_TEAM_ID`               | 10-character Team ID (from Step 4)                       |

These secrets are already referenced in `.github/workflows/release.yml` (lines
134-146). Once set, the release workflow will automatically sign and notarize
macOS builds.

---

## Step 6: Verify Entitlements

The `src-tauri/entitlements.plist` file already includes the required
entitlements:

- `com.apple.security.app-sandbox` (required for notarization)
- `com.apple.security.network.client` (IMAP, SMTP, OAuth, API calls)
- `com.apple.security.files.user-selected.read-write` (email cache, DB)
- `com.apple.security.device.audio-input` (voice recording, Milestone D)
- `keychain-access-groups` (OS keychain credential storage)

No changes needed.

---

## Step 7: Test a Signed Build

After configuring secrets, create a tag to trigger the release workflow:

```bash
git tag v0.2.0
git push origin v0.2.0
```

Check the **Actions** tab for the release workflow. The macOS build steps should
show:

1. Certificate imported into build keychain
2. Code signed with Developer ID
3. Notarization submitted to Apple
4. Notarization stapled to the `.dmg`

---

## Current Status (v0.2.0)

- macOS builds: **ad-hoc signed** (no Apple Developer cert configured)
- The app will run on macOS but Gatekeeper will show an "unidentified developer" warning
- Users can bypass via: right-click the app -> **Open** -> **Open**
- Once the secrets above are configured, builds will be fully signed and notarized

---

## Troubleshooting

### "Mail Agent is damaged and can't be opened"
This happens when the app is downloaded via a browser and macOS quarantine
attributes are set. Run:
```bash
xattr -cr /Applications/Mail\ Agent.app
```

### Notarization fails with "The signature of the binary is invalid"
Ensure the entitlements.plist is correctly referenced in `tauri.conf.json`:
```json
"macOS": {
  "entitlements": "entitlements.plist"
}
```

### Build succeeds but app crashes on launch
Check Console.app for crash logs. Common causes:
- Missing entitlement for network access
- Sandbox blocking file access outside app container
