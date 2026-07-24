//! Cross-platform integration tests for mail-agent.
//!
//! Validates that platform-aware path resolution, credential storage, and
//! network binding work correctly on all supported operating systems.

use std::path::PathBuf;

// ── Path resolution tests ───────────────────────────────────────────────────

#[test]
fn mail_data_dir_resolves_to_valid_path() {
    let dir = mail_agent_lib::resolve_mail_data_dir();
    assert!(
        !dir.as_os_str().is_empty(),
        "resolve_mail_data_dir() must return a non-empty path"
    );
    // Path must be absolute
    assert!(
        dir.is_absolute(),
        "mail data dir must be absolute, got: {}",
        dir.display()
    );
}

#[cfg(target_os = "windows")]
#[test]
fn mail_data_dir_is_windows_legacy_path() {
    let dir = mail_agent_lib::resolve_mail_data_dir();
    assert_eq!(
        dir,
        PathBuf::from(r"C:\MailAgentEmails\accounts"),
        "Windows must use the legacy C:\\MailAgentEmails\\accounts path"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn mail_data_dir_is_macos_app_support() {
    let dir = mail_agent_lib::resolve_mail_data_dir();
    let expected_suffix = "MailAgent/emails/accounts";
    assert!(
        dir.to_string_lossy().contains(expected_suffix),
        "macOS path must contain '{expected_suffix}', got: {}",
        dir.display()
    );
    // Should be under ~/Library/Application Support/
    assert!(
        dir.to_string_lossy().contains("Library/Application Support"),
        "macOS path must be under Library/Application Support, got: {}",
        dir.display()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn mail_data_dir_is_linux_xdg_path() {
    let dir = mail_agent_lib::resolve_mail_data_dir();
    let expected_suffix = "mailagent/emails/accounts";
    assert!(
        dir.to_string_lossy().contains(expected_suffix),
        "Linux path must contain '{expected_suffix}', got: {}",
        dir.display()
    );
}

// ── Keyring (OS credential store) tests ─────────────────────────────────────

#[test]
fn keyring_roundtrip() {
    // This exercises macOS Keychain, Windows DPAPI, or Linux Secret Service
    // depending on the platform.
    let service = "mail-agent-test";
    let user = "cross-platform-test";
    let secret = "test-secret-value-12345";

    let entry =
        keyring::Entry::new(service, user).expect("failed to create keyring entry");

    // Store
    entry
        .set_password(secret)
        .expect("failed to store credential in OS keyring");

    // Retrieve
    let retrieved = entry
        .get_password()
        .expect("failed to retrieve credential from OS keyring");
    assert_eq!(retrieved, secret, "keyring roundtrip value mismatch");

    // Cleanup
    let _ = entry.delete_credential();
}

// ── Network binding test ────────────────────────────────────────────────────

#[tokio::test]
async fn loopback_listener_binds_on_ephemeral_port() {
    // This is the same pattern used by the OAuth PKCE loopback redirect.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("failed to bind loopback listener on ephemeral port");

    let addr = listener
        .local_addr()
        .expect("failed to get local address");

    assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);
    assert!(addr.port() > 0, "ephemeral port must be > 0");

    // Verify we can connect to ourselves
    let _stream = tokio::net::TcpStream::connect(addr)
        .await
        .expect("failed to connect to loopback listener");
}

// ── Path safety tests ───────────────────────────────────────────────────────

#[test]
fn mail_data_dir_uses_forward_or_native_separators() {
    let dir = mail_agent_lib::resolve_mail_data_dir();
    let path_str = dir.to_string_lossy();

    // On any platform, PathBuf should use the native separator
    #[cfg(target_os = "windows")]
    assert!(
        path_str.contains('\\'),
        "Windows paths must use backslash separator"
    );

    #[cfg(not(target_os = "windows"))]
    assert!(
        !path_str.contains('\\'),
        "Unix paths must not contain backslash"
    );
}
