use std::process::Command;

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
    let valid_modes = ["scan", "report", "quarantine", "restore", "delete", "stats", "auto-cleanup"];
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

    // Locate the script relative to the executable
    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("cannot resolve exe directory")?
        .to_path_buf();

    // Try multiple possible script locations
    let script_candidates = [
        exe_dir.join("../../../scripts/mail_cleanup.py"),
        exe_dir.join("../../scripts/mail_cleanup.py"),
        exe_dir.join("scripts/mail_cleanup.py"),
        std::path::PathBuf::from("scripts/mail_cleanup.py"),
    ];

    let script_path = script_candidates
        .iter()
        .find(|p| p.exists())
        .ok_or("mail_cleanup.py script not found")?;

    // Build command arguments
    let mut args: Vec<String> = vec![
        script_path.to_string_lossy().to_string(),
        mode.clone(),
    ];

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

    // Find Python executable
    let python = ["python", "python3", "py"]
        .iter()
        .find(|p| Command::new(p).arg("--version").output().is_ok())
        .ok_or("Python not found on PATH")?;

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
