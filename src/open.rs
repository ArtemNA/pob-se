//! Opens a URL in the default browser.
//!
//! Build codes are long (often 10–60 KB once URL-encoded). Windows passes the
//! URL on the browser's command line, which is capped at 32 767 UTF-16 units,
//! so above a per-OS limit the URL goes through a small local HTML page that
//! redirects with `location.replace`.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

#[cfg(windows)]
const DIRECT_LIMIT: usize = 30_000;
#[cfg(target_os = "linux")]
const DIRECT_LIMIT: usize = 100_000; // MAX_ARG_STRLEN is 128 KiB
#[cfg(not(any(windows, target_os = "linux")))]
const DIRECT_LIMIT: usize = 100_000;

pub fn open_url(url: &str) -> Result<(), String> {
    if url.len() <= DIRECT_LIMIT {
        return open_target(url);
    }
    let page = write_trampoline(url)?;
    open_target(&page.to_string_lossy())
}

fn trampoline_dir() -> PathBuf {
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
    // xdg-open may block until the browser exits; detach instead of waiting.
    Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not run xdg-open: {e}"))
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
