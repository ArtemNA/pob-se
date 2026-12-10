//! Downloads a build code with the system `curl`.
//!
//! curl ships with Windows 10 1803+, macOS and nearly every Linux desktop, so
//! the binary needs no TLS stack of its own.

use std::process::{Command, Stdio};

const USER_AGENT: &str = concat!("pob-se/", env!("CARGO_PKG_VERSION"));
const MAX_BYTES: &str = "5000000";
const TIMEOUT_SECS: &str = "30";

fn curl_command() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut cmd = Command::new(
            std::path::Path::new(&root)
                .join("System32")
                .join("curl.exe"),
        );
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/curl")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Command::new("curl")
    }
}

pub fn get(url: &str) -> Result<String, String> {
    let out = curl_command()
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--fail",
            "--compressed",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            TIMEOUT_SECS,
            "--max-filesize",
            MAX_BYTES,
            "--user-agent",
            USER_AGENT,
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("curl failed ({})", out.status)
        } else {
            err
        });
    }
    String::from_utf8(out.stdout).map_err(|_| "The site returned non-text data.".to_string())
}
