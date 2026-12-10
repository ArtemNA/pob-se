//! Opens a URL in the default browser.
//!
//! Build codes are long (often 10–60 KB once URL-encoded). Windows passes the
//! URL on the browser's command line, which is capped at 32 767 UTF-16 units,
//! so above a per-OS limit the URL goes through a small local HTML page that
//! redirects with `location.replace`.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Longest URL passed on a command line. Windows caps a command line at
/// 32 767 characters; on macOS and Linux a running Chromium receives the
/// command line of a second launch over a socket that is reportedly capped
/// near 32 KiB, so the same limit applies everywhere. Longer URLs go through
/// the redirect page.
const DIRECT_LIMIT: usize = 30_000;

pub fn open_url(url: &str) -> Result<(), String> {
    // The installed Solved Exile app gets the build when it fits on its
    // command line; otherwise, or if starting it fails, use the browser.
    if url.len() <= DIRECT_LIMIT
        && let Some(app) = crate::pwa::find()
        && started_ok(app.command(url))
    {
        return Ok(());
    }
    if url.len() <= DIRECT_LIMIT {
        return open_target(url);
    }
    let page = write_trampoline(url)?;
    open_page(&page)
}

/// Starts the app and treats a quick non-zero exit (a wrapper or browser that
/// refused the request, an app entry left behind after uninstalling the app)
/// as failure, so the caller falls back to the browser. A browser that keeps
/// running, or hands the request to its running instance and exits 0, counts
/// as success.
fn started_ok(mut cmd: std::process::Command) -> bool {
    use std::process::Stdio;
    let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    while std::time::Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return launched(status),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return true,
        }
    }
    true
}

/// Whether a finished app launch counts as done. Windows Chromium exits 0
/// after handing the request to a running browser. On macOS and Linux a
/// non-zero code may still mean "handed over" (measured: 0 on macOS; Linux
/// not measured), so only "could not run" (126/127, e.g. a missing Flatpak or
/// wrapper target) falls back, to avoid opening the build twice.
fn launched(status: std::process::ExitStatus) -> bool {
    #[cfg(windows)]
    {
        status.success()
    }
    #[cfg(not(windows))]
    {
        !matches!(status.code(), Some(126 | 127))
    }
}

/// Opens the redirect page in the default *web browser*. Handing the file to
/// the OS would use whatever app owns `.html` (often Edge or an editor), so
/// ask for the `https` handler and start it with the file; fall back to the
/// `.html` handler if that lookup fails.
#[cfg(windows)]
fn open_page(page: &std::path::Path) -> Result<(), String> {
    if let Some(browser) = https_browser()
        && std::process::Command::new(&browser)
            .arg(page)
            .spawn()
            .is_ok()
    {
        return Ok(());
    }
    open_target(&page.to_string_lossy())
}

#[cfg(windows)]
fn https_browser() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCF_NOTRUNCATE, ASSOCSTR_EXECUTABLE, AssocQueryStringW,
    };
    let scheme = crate::wide("https");
    let verb = crate::wide("open");
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL | ASSOCF_NOTRUNCATE,
            ASSOCSTR_EXECUTABLE,
            scheme.as_ptr(),
            verb.as_ptr(),
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if hr != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
    path.is_file().then_some(path)
}

/// macOS: `open -b <https handler>` so the page lands in the default browser.
#[cfg(target_os = "macos")]
fn open_page(page: &std::path::Path) -> Result<(), String> {
    #[allow(deprecated)]
    let browser = {
        let scheme = objc2_core_foundation::CFString::from_str("https");
        unsafe { objc2_core_services::LSCopyDefaultHandlerForURLScheme(&scheme) }
            .map(|h| h.to_string())
    };
    if let Some(id) = browser {
        let ok = std::process::Command::new("/usr/bin/open")
            .arg("-b")
            .arg(&id)
            .arg(page)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return Ok(());
        }
    }
    open_target(&page.to_string_lossy())
}

/// Linux: `xdg-open` on an `.html` file normally starts the web browser.
#[cfg(not(any(windows, target_os = "macos")))]
fn open_page(page: &std::path::Path) -> Result<(), String> {
    open_target(&page.to_string_lossy())
}

/// A per-user folder for redirect pages. Windows `%TEMP%` and the macOS
/// `$TMPDIR` are per user already; on Linux `/tmp` is shared, where another
/// local user could pre-create `pob-se` and swap the page, so use
/// `$XDG_RUNTIME_DIR` (0700) or `~/.cache` instead.
fn trampoline_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let private = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|p| !p.is_empty())
                    .map(|h| PathBuf::from(h).join(".cache"))
            });
        if let Some(dir) = private {
            return dir.join("pob-se");
        }
    }
    std::env::temp_dir().join("pob-se")
}

fn write_trampoline(url: &str) -> Result<PathBuf, String> {
    // The URL is percent-encoded ASCII without quotes or angle brackets, so it
    // can be embedded as-is. Check anyway rather than trust the caller.
    if !url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !b"\"'<>\\`".contains(&b))
    {
        return Err("Refusing to write an unsafe redirect URL.".into());
    }
    let dir = trampoline_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    remove_old_pages(&dir);

    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("open-{stamp}-{}.html", std::process::id()));
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <title>Opening Solved Exile…</title>\
         <script>location.replace(\"{url}\");</script></head>\
         <body><p><a href=\"{url}\">Open the build in Solved Exile</a></p></body></html>"
    );
    fs::write(&path, html).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// Redirect pages are only needed for a moment; drop ones older than a day.
fn remove_old_pages(dir: &PathBuf) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let cutoff = SystemTime::now() - Duration::from_secs(24 * 3600);
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("open-") && name.ends_with(".html")) {
            continue;
        }
        if let Ok(modified) = e.metadata().and_then(|m| m.modified())
            && modified < cutoff
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(windows)]
fn open_target(target: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb = crate::wide("open");
    let file = crate::wide(target);
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc as isize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecute failed with code {}", rc as isize))
    }
}

#[cfg(target_os = "macos")]
fn open_target(target: &str) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(target)
        .status()
        .map_err(|e| format!("Could not run open: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("open failed ({status})"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn open_target(target: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    // xdg-open may block until the browser exits, so do not wait for it; but
    // catch a quick failure (no browser, no handler) instead of staying silent.
    let mut child = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not run xdg-open: {e}"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                return Err(format!(
                    "xdg-open could not open a browser ({status}). Is a default web browser set?"
                ));
            }
            Ok(Some(_)) => return Ok(()),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn trampoline_page_redirects() {
        let url = format!(
            "https://app.solvedexile.com/poe1#build={}",
            "eN_x-".repeat(20_000)
        );
        let page = super::write_trampoline(&url).unwrap();
        let html = std::fs::read_to_string(&page).unwrap();
        std::fs::remove_file(&page).unwrap();
        assert!(html.contains(&format!("location.replace(\"{url}\")")));
    }

    #[test]
    fn trampoline_rejects_quotes() {
        assert!(super::write_trampoline("https://x/\"</script>").is_err());
    }
}
