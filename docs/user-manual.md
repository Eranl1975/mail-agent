# Mail Agent --User Manual

**Version 0.3.0** | Last updated: July 2026

---

## Table of Contents

1. [What Is Mail Agent?](#1-what-is-mail-agent)
2. [System Requirements](#2-system-requirements)
3. [Installation](#3-installation)
4. [Setting Up Your Email Account](#4-setting-up-your-email-account)
   - [Gmail](#41-gmail)
   - [Outlook / Hotmail](#42-outlook--hotmail)
   - [Yahoo Mail](#43-yahoo-mail)
5. [Your First Email Sync](#5-your-first-email-sync)
6. [How the Agent Works](#6-how-the-agent-works)
   - [Email Download & Organization](#61-email-download--organization)
   - [Automatic Cleanup](#62-automatic-cleanup)
   - [Incremental Sync](#63-incremental-sync)
7. [Scheduling Automatic Monthly Sync](#7-scheduling-automatic-monthly-sync)
8. [Using the Desktop Application](#8-using-the-desktop-application)
9. [Where Are My Emails Stored?](#9-where-are-my-emails-stored)
10. [Troubleshooting](#10-troubleshooting)
11. [Frequently Asked Questions](#11-frequently-asked-questions)
12. [Glossary](#12-glossary)

---

## 1. What Is Mail Agent?

Mail Agent is a **free, open-source desktop tool** that downloads all your emails from Gmail (and other email providers) to your computer. It:

- **Downloads** every email in your account, organized by sender
- **Saves** emails as readable HTML files you can open in any web browser
- **Extracts** attachments (PDFs, images, documents) into their own folder
- **Cleans up** commercial and promotional emails automatically
- **Runs monthly** to keep your local archive up to date

**Why use it?**
- You own your data --emails are stored on your computer, not just in the cloud
- Free up space in your email account by identifying and removing junk
- Search and browse your email archive offline, without an internet connection
- Works with Gmail, Outlook, Yahoo, and any IMAP-compatible email provider

---

## 2. System Requirements

| Requirement | Windows | macOS |
|-------------|---------|-------|
| **Operating system** | Windows 10 or 11 | macOS 10.15 (Catalina) or newer |
| **Python** | 3.10+ ([download](https://www.python.org/downloads/)) | 3.10+ (pre-installed on macOS or via Homebrew) |
| **Git** | [download](https://git-scm.com/downloads) | Pre-installed with Xcode CLI tools |
| **Disk space** | 1 GB per 10,000 emails (approximate) | Same |
| **Internet** | Required during sync; not needed after download | Same |
| **RAM** | 4 GB minimum (8 GB recommended) | Same |

### How to check if Python is installed

**Windows:**
1. Press `Win + R`, type `cmd`, press Enter
2. Type: `python --version`
3. If you see `Python 3.10.x` or higher, you're ready
4. If not, download Python from https://www.python.org/downloads/
   - **Important:** During installation, check the box **"Add Python to PATH"**

**macOS:**
1. Open **Terminal** (Spotlight -> type "Terminal")
2. Type: `python3 --version`
3. If you see `Python 3.10.x` or higher, you're ready
4. If not, install via Homebrew: `brew install python`
   - Or download from https://www.python.org/downloads/

### How to check if Git is installed

**Windows:**
1. In the same command prompt, type: `git --version`
2. If you see a version number, you're ready
3. If not, download Git from https://git-scm.com/downloads

**macOS:**
1. In Terminal, type: `git --version`
2. If prompted to install Xcode Command Line Tools, click **Install**
3. After installation, Git will be available

---

## 3. Installation

### Step 1: Download the project

**Windows:** Open a command prompt (`Win + R` -> `cmd` -> Enter):
```
git clone https://github.com/Eranl1975/mail-agent.git
cd mail-agent
```

**macOS:** Open Terminal:
```
git clone https://github.com/Eranl1975/mail-agent.git
cd mail-agent
```

This creates a folder called `mail-agent` with all the project files.

### Step 2: Verify installation

**Windows:**
```
dir scripts\sync_gmail.py
dir scripts\mail_cleanup.py
```

**macOS:**
```
ls scripts/sync_gmail.py scripts/mail_cleanup.py
```

You should see both files listed. If you do, installation is complete.

### Updating to a newer version

When a new version is released, open a command prompt in the `mail-agent` folder and run:

```
cd mail-agent
git pull
```

This downloads the latest changes.

---

## 4. Setting Up Your Email Account

Before the agent can download your emails, you need to enable **IMAP access** and create an **App Password** for your email account. This is a one-time setup.

### 4.1 Gmail

#### Step A: Enable IMAP

1. Open Gmail in your web browser (https://mail.google.com)
2. Click the **gear icon** (top right) → **See all settings**
3. Click the **"Forwarding and POP/IMAP"** tab
4. Under "IMAP Access", select **Enable IMAP**
5. Click **Save Changes**

#### Step B: Enable 2-Step Verification (required for App Passwords)

1. Go to https://myaccount.google.com/security
2. Under "How you sign in to Google", click **2-Step Verification**
3. Follow the prompts to enable it (you can use your phone number)

#### Step C: Create an App Password

1. Go to https://myaccount.google.com/apppasswords
2. You may need to sign in again
3. In the "App name" field, type **Mail Agent**
4. Click **Create**
5. Google will show you a **16-character password** (like `abcd efgh ijkl mnop`)
6. **Copy this password** --you will need it in the next step
7. **Important:** This is NOT your regular Gmail password. This special password is only for Mail Agent.

> **Note:** If you don't see "App Passwords" in your Google Account, make sure 2-Step Verification is enabled first.

### 4.2 Outlook / Hotmail

#### Step A: Enable IMAP (enabled by default)

Outlook.com has IMAP enabled by default. No action needed.

#### Step B: Create an App Password

1. Go to https://account.microsoft.com/security
2. Click **Advanced security options**
3. Under "App passwords", click **Create a new app password**
4. Copy the generated password

#### IMAP Settings for Outlook

- **Server:** `imap-mail.outlook.com`
- **Port:** 993
- **Encryption:** SSL/TLS

> **Note:** The current version of Mail Agent is optimized for Gmail. For Outlook, you may need to modify the IMAP server setting in `sync_gmail.py` (line with `imap.gmail.com`). Full Outlook support is planned for a future version.

### 4.3 Yahoo Mail

#### Step A: Enable IMAP

1. Open Yahoo Mail → click your **profile icon** → **Account Info**
2. Click **Account Security**
3. Enable **Allow apps that use less secure sign in**

#### Step B: Generate an App Password

1. In Account Security, click **Generate app password**
2. Select **Other App**, name it **Mail Agent**
3. Copy the generated password

#### IMAP Settings for Yahoo

- **Server:** `imap.mail.yahoo.com`
- **Port:** 993
- **Encryption:** SSL/TLS

> **Note:** Like Outlook, Yahoo requires a small change to the IMAP server setting. Full multi-provider support is planned for a future version.

---

## 5. Your First Email Sync

### Quick Start (Interactive Mode)

1. Open a terminal (Command Prompt on Windows, Terminal on macOS)
2. Navigate to the mail-agent folder:
   ```
   cd path/to/mail-agent
   ```
3. Run the sync script:
   - **Windows:** `python scripts\sync_gmail.py`
   - **macOS:** `python3 scripts/sync_gmail.py`
4. When prompted, enter:
   - Your email address (e.g., `you@gmail.com`)
   - Your **App Password** (the 16-character one from Step 4, NOT your regular password)

The agent will start downloading your emails. This may take a long time for the first run depending on how many emails you have:

| Number of emails | Estimated time |
|-----------------|----------------|
| 1,000 | ~10 minutes |
| 10,000 | ~1-2 hours |
| 50,000 | ~5-10 hours |
| 100,000+ | ~12-24 hours |

> **Tip:** You can safely stop the sync at any time by pressing `Ctrl + C`. When you run it again, it will continue from where it left off --no emails will be downloaded twice.

### Command Line Mode (for automation)

You can also pass your credentials directly:

```
python scripts\sync_gmail.py --email you@gmail.com --password YOUR_APP_PASSWORD
```

### Using a Credentials File (recommended for automation)

1. Create a file called `credentials.json`:
   ```json
   {
     "email": "you@gmail.com",
     "password": "YOUR_APP_PASSWORD"
   }
   ```
2. Run with:
   ```
   python scripts\sync_gmail.py --credentials C:\path\to\credentials.json
   ```

> **Security:** Keep your credentials file in a safe location. Never share it or upload it to the internet.

---

## 6. How the Agent Works

### 6.1 Email Download & Organization

When the agent runs, it connects to your email account via IMAP (a standard email protocol) and downloads each email. The emails are organized into folders like this:

**Windows:**
```
C:\MailAgentEmails\accounts\
  you@gmail.com\
    John Smith (john@example.com)\
      2024-01-15_Meeting notes.eml       ← raw email file
      2024-01-15_Meeting notes.html      ← open in your web browser
      attachments\
        2024-01-15_report.pdf            ← extracted attachment
        2024-01-15_photo.jpg             ← extracted image
```

**macOS:**
```
~/Library/Application Support/MailAgent/emails/accounts/
  you@gmail.com/
    John Smith (john@example.com)/
      2024-01-15_Meeting notes.eml
      2024-01-15_Meeting notes.html
      attachments/
        2024-01-15_report.pdf
        2024-01-15_photo.jpg
```

- **`.eml` files** --The original email in standard format
- **`.html` files** --A readable version you can open in Chrome, Safari, Edge, or Firefox
- **`attachments/`** --Any PDFs, images, or documents that were attached to emails

### 6.2 Automatic Cleanup

After downloading, the agent automatically identifies and removes commercial/promotional emails. It uses a scoring system that analyzes:

- **Email headers** --List-Unsubscribe, bulk mail markers, spam flags
- **Subject line** --Promotional keywords like "sale", "coupon", "unsubscribe" (in English and Hebrew)
- **Sender patterns** --Known commercial senders (eBay, AliExpress, newsletters, etc.)
- **Volume** --Senders who sent you hundreds of emails (likely automated)

**How it classifies emails:**

| Classification | What it means |
|---------------|---------------|
| **Keep** | Personal or important email --never deleted |
| **Review** | Possibly commercial --scored between 4 and 8 |
| **Candidate Delete** | Very likely commercial --scored 8 or higher |

**Safety features:**
- Emails containing words like "invoice", "receipt", "order confirmation", or "password reset" are **never deleted** (even from commercial senders)
- Government and banking domains are **always protected**
- Self-sent emails are **always kept**
- Known commercial domains (eBay, AliExpress, job sites, newsletters) are **automatically removed**

### 6.3 Incremental Sync

After the first full download, subsequent runs only download **new emails** that arrived since the last sync. This makes follow-up syncs much faster (minutes instead of hours).

The agent remembers the last sync date in a file called `_sync_progress.json` inside your account folder.

---

## 7. Scheduling Automatic Monthly Sync

You can set up automatic monthly sync on both platforms:

**Windows:**
```
python scripts\sync_gmail.py --install-scheduler --email you@gmail.com --credentials C:\path\to\credentials.json
```
This creates a **Windows Task Scheduler** job.

**macOS:**
```
python3 scripts/sync_gmail.py --install-scheduler --email you@gmail.com --credentials ~/credentials.json
```
This creates a **macOS LaunchAgent** plist.

Both run on the **1st of every month at 3:00 AM**. Your computer must be on at that time.

### To verify / remove the scheduled task:

**Windows:**
1. Press `Win + R`, type `taskschd.msc`, press Enter
2. Look for `MailAgent_Sync_you@gmail.com`
3. Right-click → **Delete** to remove

**macOS:**
1. Run: `launchctl list | grep mailagent`
2. To remove: `launchctl unload ~/Library/LaunchAgents/com.mailagent.sync.*.plist`

---

## 8. Using the Desktop Application

Mail Agent also includes a desktop application with a graphical interface (GUI). This is currently in early development.

### Building the Desktop App

If you want to try the desktop app:

1. Install Node.js (https://nodejs.org/) --version 18 or newer
2. Install Rust (https://rustup.rs/)
3. Open a command prompt in the `mail-agent` folder:
   ```
   npm install
   npm run build
   ```
4. The built application will be in `src-tauri/target/release/`

> **Note:** The desktop app is in active development. For now, the command-line scripts (`sync_gmail.py` and `mail_cleanup.py`) are the most reliable way to use Mail Agent.

---

## 9. Where Are My Emails Stored?

All emails are stored locally on your computer at:

| Platform | Location |
|----------|----------|
| **Windows** | `C:\MailAgentEmails\accounts\your@email.com\` |
| **macOS** | `~/Library/Application Support/MailAgent/emails/accounts/your@email.com/` |

Each sender gets their own folder. Inside each folder you'll find:
- `.eml` files (raw email)
- `.html` files (readable in browser)
- `attachments/` folder (PDFs, images, etc.)

### Special files:

| File | Purpose |
|------|---------|
| `_sync_progress.json` | Tracks which emails have been downloaded and the last sync date |

### Cleanup files:

| File | Purpose |
|------|---------|
| `_scan_results.jsonl` | Results from the last cleanup scan |
| `_cleanup_report.csv` | Human-readable report of email classifications |
| `_manifest.jsonl` | Log of all quarantined/deleted emails |

---

## 10. Troubleshooting

### "Python not found" error

**Problem:** Running `python` shows an error or opens the Microsoft Store.

**Solution:**
1. Download Python from https://www.python.org/downloads/
2. **During installation, check "Add Python to PATH"**
3. Close and reopen your command prompt
4. Try again: `python --version`

If Python is installed but not found, try `python3` or `py` instead of `python`.

---

### "Authentication failed" or "Invalid credentials"

**Problem:** The agent cannot log in to your email account.

**Solution:**
1. Make sure you're using an **App Password**, not your regular email password
2. For Gmail: verify that IMAP is enabled (see Section 4.1, Step A)
3. For Gmail: verify that 2-Step Verification is enabled (required for App Passwords)
4. Try generating a new App Password and using that one
5. Make sure you're typing the password without any spaces

---

### "Connection timed out" or "Network error"

**Problem:** The agent cannot connect to the email server.

**Solution:**
1. Check your internet connection
2. Make sure no firewall or antivirus is blocking Python
3. Try again in a few minutes (the email server may be temporarily busy)
4. If you're on a corporate network, check with your IT department --IMAP port 993 may be blocked

---

### Sync interrupted / stopped halfway

**Problem:** The download was interrupted (computer went to sleep, internet dropped, etc.)

**Solution:** Simply run the sync command again. The agent remembers where it left off and will continue from that point. No emails will be downloaded twice.

---

### "UnicodeEncodeError" or strange characters

**Problem:** Error messages about encoding, especially with non-English email subjects.

**Solution:** This should be handled automatically. If you still see errors:
1. Set your command prompt to UTF-8:
   ```
   chcp 65001
   ```
2. Run the sync again

---

### Emails are missing after cleanup

**Problem:** The cleanup removed emails you wanted to keep.

**Solution:**
- If the cleanup just ran, check the quarantine folder inside the `_cleanup` directory under your mail data root (see Section 9 for your platform's location).
- To restore quarantined emails, run the restore command with the manifest path:
  ```
  python scripts/mail_cleanup.py restore --manifest /path/to/_manifest.jsonl --execute
  ```

---

### "IMAP not enabled" error

**Problem:** The email server rejects the connection because IMAP is disabled.

**Solution:** Enable IMAP in your email settings:
- **Gmail:** Settings → See all settings → Forwarding and POP/IMAP → Enable IMAP
- **Outlook:** IMAP is enabled by default
- **Yahoo:** Account Info → Account Security → Allow apps that use less secure sign in

---

### The scheduled task doesn't run

**Problem:** The monthly sync isn't running automatically.

**Solution:**
1. Your computer must be **turned on** at the scheduled time (default: 1st of month, 3:00 AM)
2. Open Task Scheduler (`Win + R` → `taskschd.msc`) and check the task status
3. Right-click the task → **Run** to test it manually
4. Check that the credentials file path in the task is correct

---

### Not enough disk space

**Problem:** The download fails because your disk is full.

**Solution:**
1. Check available space: right-click your C: drive → Properties
2. Expect approximately 1 GB per 10,000 emails
3. Consider using a different drive by changing the `ARCHIVE_BASE` path in `sync_gmail.py`

---

## 11. Frequently Asked Questions

**Q: Is this safe? Will it delete my emails from Gmail?**
A: No. Mail Agent only **downloads copies** of your emails. It never modifies or deletes anything in your Gmail account. The cleanup feature only removes files from your local computer.

**Q: Can I use this with multiple email accounts?**
A: Yes. Run the sync for each account separately:
```
python scripts/sync_gmail.py --email first@gmail.com --password PASSWORD1
python scripts/sync_gmail.py --email second@gmail.com --password PASSWORD2
```
Each account gets its own folder under the mail data directory (see Section 9).

**Q: How much disk space do I need?**
A: It depends on your email volume and attachments. As a rough guide, 10,000 emails typically use about 1 GB. After cleanup, commercial/promotional emails are removed, which can reduce storage by 50-80%.

**Q: Can I move the email storage to a different location?**
A: Yes. Set the `MAIL_AGENT_BASE_DIR` environment variable to your preferred path before running the scripts. Both `sync_gmail.py` and `mail_cleanup.py` will use it automatically.

**Q: Do I need to keep my computer running for sync?**
A: Only during the actual sync process. For the scheduled monthly sync, your computer needs to be on at the scheduled time (default: 1st of month, 3:00 AM).

**Q: What happens if I lose my App Password?**
A: You can generate a new one at any time from your email provider's security settings. The old one will stop working, so update your credentials file or re-enter the new password.

**Q: Can I view downloaded emails without internet?**
A: Yes! Open the `.html` files in any web browser (Chrome, Edge, Firefox). They work completely offline.

**Q: Is my data private?**
A: Yes. All emails are stored only on your local computer. Nothing is uploaded to any cloud service. The agent connects directly to your email provider's server to download, and that's it.

---

## 12. Glossary

| Term | Definition |
|------|-----------|
| **IMAP** | Internet Message Access Protocol --a standard way for programs to access email from a server |
| **App Password** | A special password generated by your email provider, used instead of your regular password for third-party apps |
| **Sync** | The process of downloading new emails from your email account to your computer |
| **Incremental sync** | Only downloading emails that arrived since the last sync, instead of re-downloading everything |
| **.eml file** | Standard email file format --contains the full email with headers and content |
| **Quarantine** | A temporary holding area for emails flagged for deletion --allows you to review and restore if needed |
| **CLI** | Command Line Interface --running programs by typing commands in a text window |
| **2-Step Verification** | An extra security layer requiring both a password and a phone confirmation to sign in |
| **Task Scheduler** | A built-in Windows tool that runs programs automatically at set times |
| **LaunchAgent** | The macOS equivalent of Task Scheduler --runs programs on a schedule |
| **Keychain** | The macOS credential store (equivalent to Windows DPAPI) |

---

*This manual is automatically updated with each new version of Mail Agent.*
*For the latest version, visit: https://github.com/Eranl1975/mail-agent*
