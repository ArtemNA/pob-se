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
            // Ignore ~/.curlrc and %APPDATA%\\_curlrc: must be the first argument.
            "-q",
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
        return Err(explain(&err, out.status));
    }
    String::from_utf8(out.stdout).map_err(|_| "The site returned non-text data.".to_string())
}

/// Turns curl's error text into a sentence a player can act on; the raw
/// text stays at the end for bug reports.
fn explain(err: &str, status: std::process::ExitStatus) -> String {
    let http = |codes: &[&str]| {
        codes
            .iter()
            .any(|c| err.contains(&format!("returned error: {c}")))
    };
    let hint = if http(&["404", "410"]) {
        "The build was not found. It may have been deleted, or the link is wrong."
    } else if http(&["429", "500", "502", "503", "504"]) {
        "The build site is busy or down. Try again in a minute."
    } else if err.contains("Could not resolve host") || err.contains("Failed to connect") {
        "Could not reach the build site. Check your internet connection."
    } else if err.contains("timed out") {
        "The build site did not answer in time. Try again."
    } else {
        "The download failed."
    };
    if err.is_empty() {
        format!("{hint} (curl {status})")
    } else {
        format!("{hint}\n\n{err}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn explains_common_failures() {
        let ok = std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" })
            .args(if cfg!(windows) {
                &["/c", "exit 0"][..]
            } else {
                &[][..]
            })
            .status()
            .unwrap();
        let e = |t: &str| super::explain(t, ok);
        assert!(
            e("curl: (22) The requested URL returned error: 404")
                .starts_with("The build was not found")
        );
        assert!(
            e("curl: (22) The requested URL returned error: 429")
                .starts_with("The build site is busy")
        );
        assert!(e("curl: (6) Could not resolve host: pobb.in").starts_with("Could not reach"));
        assert!(e("curl: (28) Operation timed out").starts_with("The build site did not answer"));
        assert!(e("something else").starts_with("The download failed."));
    }
}
