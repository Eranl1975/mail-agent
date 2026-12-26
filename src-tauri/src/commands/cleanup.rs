use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

/// Find the Python executable on PATH.
fn find_python() -> Result<&'static str, String> {
    ["python", "python3", "py"]
        .iter()
        .find(|p| quiet_command(p).arg("--version").output().is_ok())
        .copied()
        .ok_or_else(|| "Python not found on PATH".to_string())
}

/// Find the mail_cleanup.py script: the bundled copy, or relative to the executable.
fn find_script(resources: Option<PathBuf>) -> Result<PathBuf, String> {
    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("cannot resolve exe directory")?
        .to_path_buf();

    let bundled = resources.map(|dir| dir.join("scripts/mail_cleanup.py"));
    let candidates = [
        exe_dir.join("../../../scripts/mail_cleanup.py"),
        exe_dir.join("../../scripts/mail_cleanup.py"),
        exe_dir.join("scripts/mail_cleanup.py"),
        PathBuf::from("scripts/mail_cleanup.py"),
    ];

    bundled
        .into_iter()
        .chain(candidates)
        .find(|p| p.exists())
        .ok_or_else(|| "mail_cleanup.py script not found".to_string())
}

/// Root of the mail downloaded by `sync_gmail.py`.
pub fn mail_root(mail_dir: &Path) -> PathBuf {
    match std::env::var_os("MAIL_AGENT_BASE_DIR") {
        Some(root) => PathBuf::from(root),
        None => mail_dir.parent().unwrap_or(mail_dir).to_path_buf(),
    }
}

/// A command that opens no console window over the app.
fn quiet_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Folder of an account's mail: `<sender>/*.eml`. The same rule as `account_archive`
/// in the script: a custom base folder has no `accounts` level.
fn account_dir(root: &Path, address: &str) -> PathBuf {
    let path = root.join("accounts").join(address);
    let direct = root.join(address);
    if !path.exists() && direct.exists() {
        direct
    } else {
        path
    }
}

/// Held during a script run, so a background cleanup and a restore started by
/// the user never move the same files together.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static RUNNING: Mutex<()> = Mutex::new(());
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Run the cleanup script. The caller holds `one_at_a_time`.
fn run_script(script: &Path, root: &Path, args: &[String]) -> Result<String, String> {
    let output = quiet_command(find_python()?)
        .arg(script)
        .args(args)
        .env("MAIL_AGENT_BASE_DIR", root)
        .output()
        .map_err(|e| format!("failed to run cleanup script: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() {
        return Err(format!(
            "cleanup script exited with code {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code()
        ));
    }

    Ok(if stderr.is_empty() {
        stdout
    } else {
        format!("{stdout}\n--- stderr ---\n{stderr}")
    })
}

/// Latest change of an account's mail folder. Adding or removing a message
/// changes the time of its sender folder. None: no mail was downloaded.
fn last_change(account_dir: &Path) -> Option<SystemTime> {
    let mut latest = std::fs::metadata(account_dir).ok()?.modified().ok()?;
    for entry in std::fs::read_dir(account_dir).ok()?.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                latest = latest.max(meta.modified().unwrap_or(latest));
            }
        }
    }
    Some(latest)
}

/// Automatic cleanup after a background sync: scan and quarantine. Never
/// deletes: permanent deletion needs the user's approval through `run_cleanup`.
#[derive(Default)]
pub struct BackgroundCleanup {
    cleaned: HashMap<String, SystemTime>,
}

impl BackgroundCleanup {
    /// `address` names the mail folder. `enabled` is asked again right before the
    /// script starts, because the user may have turned cleanup off meanwhile.
    /// Returns None when nothing was run.
    pub fn run(
        &mut self,
        address: &str,
        root: &Path,
        resources: Option<PathBuf>,
        enabled: impl Fn() -> bool,
    ) -> Result<Option<String>, String> {
        // An IMAP user name does not have to be an address; then there is no mail folder
        let Ok(args) = build_args("auto-cleanup", false, Some(address), None, false) else {
            return Ok(None);
        };
        let _guard = one_at_a_time();
        if !enabled() {
            return Ok(None);
        }
        // Taken before the run, so mail that arrives during it is scanned next time
        let Some(changed) = last_change(&account_dir(root, address)) else {
            return Ok(None);
        };
        if self.cleaned.get(address) == Some(&changed) {
            return Ok(None);
        }
        let output = run_script(&find_script(resources)?, root, &args)?;
        self.cleaned.insert(address.to_owned(), changed);
        Ok(Some(output))
    }
}

const VALID_MODES: [&str; 7] = [
    "scan",
    "report",
    "quarantine",
    "restore",
    "delete",
    "stats",
    "auto-cleanup",
];

/// Validate the request and build the script arguments (without the script path).
fn build_args(
    mode: &str,
    dry_run: bool,
    account: Option<&str>,
    limit: Option<u32>,
    user_approved: bool,
) -> Result<Vec<String>, String> {
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};

    if !VALID_MODES.contains(&mode) {
        return Err(format!("invalid mode: {mode}"));
    }

    // Basic check: must contain @, no shell characters, no path parts
    if let Some(acct) = account {
        if !acct.contains('@') || acct.contains([';', '|', '&', '`', '/', '\\', ':']) {
            return Err("invalid account identifier".to_string());
        }
    }

    if mode == "delete" && !dry_run {
        PolicyEngine::authorize(&AuthContext {
            action: Action::DeleteMessageHard,
            triggered_by_ai: false,
            user_approved,
        })
        .map_err(|e| e.to_string())?;
    }

    let mut args = vec![mode.to_owned()];

    match account {
        // `=` keeps a value that starts with '-' from being read as an option
        Some(acct) => args.push(format!("--account={acct}")),
        // These act on the manifest of one account, so there is no safe default
        None if mode == "restore" || mode == "delete" => {
            return Err(format!("{mode} requires an account"));
        }
        None => {}
    }

    if let Some(lim) = limit {
        if mode == "scan" || mode == "quarantine" {
            args.push("--limit".to_string());
            args.push(lim.to_string());
        }
    }

    match mode {
        "quarantine" | "restore" | "delete" => {
            args.push(if dry_run { "--dry-run" } else { "--execute" }.to_string());
        }
        "auto-cleanup" if dry_run => args.push("--dry-run".to_string()),
        _ => {}
    }

    Ok(args)
}

/// Build the arguments, asking `confirm` first when mail would be deleted for good.
fn approved_args(
    mode: &str,
    dry_run: bool,
    account: Option<&str>,
    limit: Option<u32>,
    confirm: impl FnOnce(&str) -> bool,
) -> Result<Vec<String>, String> {
    if mode != "delete" || dry_run {
        return build_args(mode, dry_run, account, limit, false);
    }
    // Refuse a bad request before asking the user about it
    let args = build_args(mode, dry_run, account, limit, true)?;
    if !confirm(account.unwrap_or_default()) {
        return Err("permanent deletion was not approved".to_string());
    }
    Ok(args)
}

/// Ask the user in a native dialog. Must not run on the main thread.
fn confirm_delete(app: &tauri::AppHandle, account: &str) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    app.dialog()
        .message(format!(
            "Permanently delete the quarantined mail of {account} that is past the \
             retention period?\n\nThis cannot be undone."
        ))
        .title("Mail Agent")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Delete permanently".into(),
            "Cancel".into(),
        ))
        .blocking_show()
}

/// Invoke the Python cleanup script from the Tauri UI.
///
/// The `mode` argument is validated against a fixed allowlist.
/// No user-provided strings are passed directly to the shell.
/// `delete` without `dry_run` is approved by the user in a native dialog. The
/// renderer cannot open, answer or skip it.
#[tauri::command]
pub async fn run_cleanup(
    app: tauri::AppHandle,
    mode: String,
    dry_run: bool,
    account: Option<String>,
    limit: Option<u32>,
) -> Result<String, String> {
    use tauri::Manager;

    let script = find_script(app.path().resource_dir().ok())?;
    let args = approved_args(&mode, dry_run, account.as_deref(), limit, |account| {
        confirm_delete(&app, account)
    })?;

    let root = mail_root(&app.state::<crate::MailDataDir>().0);
    tokio::task::spawn_blocking(move || {
        let _guard = one_at_a_time();
        run_script(&script, &root, &args)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::{
        account_dir, approved_args, build_args, find_script, run_script, BackgroundCleanup,
    };

    const ACCT: Option<&str> = Some("a@example.com");

    #[test]
    fn the_interface_may_call_the_cleanup_command() {
        // With permission files present, Tauri rejects a command that has no permission
        let permission = include_str!("../../permissions/cleanup.toml");
        assert!(permission.contains("commands.allow = [\"run_cleanup\"]"));
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/default.json")).unwrap();
        let granted = capability["permissions"].as_array().unwrap();
        assert!(granted.contains(&"allow-run-cleanup".into()));
    }

    /// Runs the real script on synthetic mail in a temporary folder.
    #[test]
    fn background_cleanup_quarantines_the_mail_of_the_account() {
        let root = std::env::temp_dir().join(format!("mail-agent-{}", uuid::Uuid::new_v4()));
        let sender = root.join("accounts/a@example.com/Shop (news@shop.example)");
        std::fs::create_dir_all(&sender).unwrap();
        let promo = "From: n@shop.example\nSubject: hello\nList-Unsubscribe: <u>\nList-ID: <l>\n\
                     Precedence: bulk\n\nunsubscribe\n";
        std::fs::write(sender.join("promo.eml"), promo).unwrap();
        std::fs::write(sender.join("keep.eml"), "From: friend@example.org\n\nhi\n").unwrap();
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut cleanup = BackgroundCleanup::default();
        let mut run = |address: &str| {
            cleanup
                .run(address, &root, Some(repo.clone()), || true)
                .unwrap()
        };
        let quarantine =
            root.join("_cleanup/accounts/a@example.com/quarantine/Shop (news@shop.example)");

        assert!(run("a@example.com").is_some());
        assert!(quarantine.join("promo.eml").exists());
        assert!(!sender.join("promo.eml").exists() && sender.join("keep.eml").exists());

        // The move itself changed the folder; after that there is nothing new to scan
        assert!(run("a@example.com").is_some());
        assert!(run("a@example.com").is_none());
        // No mail folder, or a name that is no address
        assert!(run("other@example.com").is_none() && run("Work").is_none());

        // Restored through the app's command: seen as a change, but not taken again
        let args = build_args("restore", false, ACCT, None, false).unwrap();
        run_script(&repo.join("scripts/mail_cleanup.py"), &root, &args).unwrap();
        assert!(run("a@example.com").is_some());
        assert!(sender.join("promo.eml").exists());

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn background_cleanup_stops_when_turned_off() {
        let root = std::env::temp_dir().join(format!("mail-agent-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("accounts/a@example.com")).unwrap();
        let mut cleanup = BackgroundCleanup::default();
        let off = cleanup.run("a@example.com", &root, None, || false);
        assert!(off.unwrap().is_none() && !root.join("_cleanup").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_custom_base_folder_has_no_accounts_level() {
        let root = std::env::temp_dir().join(format!("mail-agent-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("a@example.com")).unwrap();
        assert_eq!(
            account_dir(&root, "a@example.com"),
            root.join("a@example.com")
        );
        std::fs::create_dir_all(root.join("accounts/a@example.com")).unwrap();
        assert_eq!(
            account_dir(&root, "a@example.com"),
            root.join("accounts/a@example.com")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_bundled_script_is_found_first() {
        let dir = std::env::temp_dir().join(format!("mail-agent-{}", uuid::Uuid::new_v4()));
        let script = dir.join("scripts/mail_cleanup.py");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "").unwrap();
        assert_eq!(find_script(Some(dir.clone())).unwrap(), script);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dry_run_reaches_every_mode_that_moves_or_deletes() {
        for mode in ["quarantine", "restore", "delete", "auto-cleanup"] {
            let args = build_args(mode, true, ACCT, None, false).unwrap();
            assert!(args.contains(&"--dry-run".to_owned()), "{mode}: {args:?}");
            assert!(!args.contains(&"--execute".to_owned()), "{mode}: {args:?}");
        }
    }

    #[test]
    fn restore_and_delete_name_the_account() {
        assert_eq!(
            build_args("restore", false, ACCT, Some(5), false).unwrap(),
            ["restore", "--account=a@example.com", "--execute"]
        );
        assert!(build_args("restore", true, None, None, false).is_err());
        assert!(build_args("delete", true, None, None, true).is_err());
    }

    #[test]
    fn permanent_delete_needs_approval() {
        assert!(build_args("delete", false, ACCT, None, false).is_err());
        assert!(build_args("delete", false, ACCT, None, true).is_ok());
        assert!(build_args("delete", true, ACCT, None, false).is_ok());
    }

    #[test]
    fn only_the_dialog_can_approve_a_permanent_delete() {
        assert!(approved_args("delete", false, ACCT, None, |_| false).is_err());
        let args = approved_args("delete", false, ACCT, None, |a| a == "a@example.com");
        assert!(args.unwrap().contains(&"--execute".to_owned()));
        // Nothing to approve: a preview, another mode, a request that is refused anyway
        let never = |_: &str| -> bool { panic!("asked without need") };
        assert!(approved_args("delete", true, ACCT, None, never).is_ok());
        assert!(approved_args("quarantine", false, ACCT, None, never).is_ok());
        assert!(approved_args("delete", false, None, None, never).is_err());
    }

    #[test]
    fn auto_cleanup_never_asks_for_deletion() {
        let args = build_args("auto-cleanup", false, ACCT, None, true).unwrap();
        assert_eq!(args, ["auto-cleanup", "--account=a@example.com"]);
    }

    #[test]
    fn account_cannot_be_a_path_or_shell_text() {
        for bad in ["../x@y", "a@b;c", "C:\\a@b", "plain"] {
            assert!(build_args("scan", true, Some(bad), None, false).is_err());
        }
    }
}
