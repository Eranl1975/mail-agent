use std::process::Command;

/// Find the Python executable on PATH.
fn find_python() -> Result<&'static str, String> {
    ["python", "python3", "py"]
        .iter()
        .find(|p| Command::new(p).arg("--version").output().is_ok())
        .copied()
        .ok_or_else(|| "Python not found on PATH".to_string())
}

/// Find the mail_cleanup.py script: the bundled copy, or relative to the executable.
fn find_script(resources: Option<std::path::PathBuf>) -> Result<std::path::PathBuf, String> {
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
        std::path::PathBuf::from("scripts/mail_cleanup.py"),
    ];

    bundled
        .into_iter()
        .chain(candidates)
        .find(|p| p.exists())
        .ok_or_else(|| "mail_cleanup.py script not found".to_string())
}

/// Run automatic post-sync cleanup for an account.
/// Called by the background scheduler after each sync cycle.
/// Runs: auto-cleanup (scan → quarantine). Never deletes: permanent deletion
/// always needs explicit user approval through `run_cleanup`.
pub fn run_post_sync_cleanup(account: &str) -> Result<String, String> {
    let python = find_python()?;
    let script = find_script(None)?;

    let output = Command::new(python)
        .args([
            script.to_string_lossy().as_ref(),
            "auto-cleanup",
            "--account",
            account,
        ])
        .output()
        .map_err(|e| format!("cleanup script failed: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cleanup exited {:?}: {stderr}",
            output.status.code()
        ));
    }
    Ok(stdout)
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
    let mut args = vec![script.to_string_lossy().to_string()];
    args.extend(approved_args(
        &mode,
        dry_run,
        account.as_deref(),
        limit,
        |account| confirm_delete(&app, account),
    )?);

    let python = find_python()?;

    // Run the script
    let output = Command::new(python)
        .args(&args)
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

#[cfg(test)]
mod tests {
    use super::{approved_args, build_args, find_script};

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
