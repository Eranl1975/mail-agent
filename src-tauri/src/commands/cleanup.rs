use std::process::Command;

/// Find the Python executable on PATH.
fn find_python() -> Result<&'static str, String> {
    ["python", "python3", "py"]
        .iter()
        .find(|p| Command::new(p).arg("--version").output().is_ok())
        .copied()
        .ok_or_else(|| "Python not found on PATH".to_string())
}

/// Find the mail_cleanup.py script relative to the executable.
fn find_script() -> Result<std::path::PathBuf, String> {
    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("cannot resolve exe directory")?
        .to_path_buf();

    let candidates = [
        exe_dir.join("../../../scripts/mail_cleanup.py"),
        exe_dir.join("../../scripts/mail_cleanup.py"),
        exe_dir.join("scripts/mail_cleanup.py"),
        std::path::PathBuf::from("scripts/mail_cleanup.py"),
    ];

    candidates
        .iter()
        .find(|p| p.exists())
        .cloned()
        .ok_or_else(|| "mail_cleanup.py script not found".to_string())
}

/// Run automatic post-sync cleanup for an account.
/// Called by the background scheduler after each sync cycle.
/// Runs: auto-cleanup (scan → quarantine → delete, no confirmation).
pub fn run_post_sync_cleanup(account: &str) -> Result<String, String> {
    let python = find_python()?;
    let script = find_script()?;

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

/// Invoke the Python cleanup script from the Tauri UI.
///
/// The `mode` argument is validated against a fixed allowlist.
/// No user-provided strings are passed directly to the shell.
#[tauri::command]
pub async fn run_cleanup(
    mode: String,
    dry_run: bool,
    account: Option<String>,
    limit: Option<u32>,
) -> Result<String, String> {
    // Validate mode to prevent injection
    let valid_modes = [
        "scan",
        "report",
        "quarantine",
        "restore",
        "delete",
        "stats",
        "auto-cleanup",
    ];
    if !valid_modes.contains(&mode.as_str()) {
        return Err(format!("invalid mode: {mode}"));
    }

    // Validate account if provided (basic check: must contain @ and no shell chars)
    if let Some(ref acct) = account {
        if !acct.contains('@')
            || acct.contains(';')
            || acct.contains('|')
            || acct.contains('&')
            || acct.contains('`')
        {
            return Err("invalid account identifier".to_string());
        }
    }

    let script_path = find_script()?;

    // Build command arguments
    let mut args: Vec<String> = vec![script_path.to_string_lossy().to_string(), mode.clone()];

    if let Some(ref acct) = account {
        args.push("--account".to_string());
        args.push(acct.clone());
    }

    if let Some(lim) = limit {
        if mode == "scan" || mode == "quarantine" {
            args.push("--limit".to_string());
            args.push(lim.to_string());
        }
    }

    if mode == "quarantine" || mode == "restore" || mode == "delete" {
        if dry_run {
            args.push("--dry-run".to_string());
        } else {
            args.push("--execute".to_string());
        }
    }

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
