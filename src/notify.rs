//! User-facing messages. A protocol handler runs without a terminal, so errors
//! go to a native dialog where one exists.

use std::sync::atomic::{AtomicBool, Ordering};

/// Windows only: set when output reaches a terminal or a pipe. Then messages
/// are printed, and a dialog is shown only when nobody could see the output
/// (a double click, or a link opened from the browser).
static HAS_OUTPUT: AtomicBool = AtomicBool::new(false);

#[allow(dead_code)]
pub fn set_has_output(value: bool) {
    HAS_OUTPUT.store(value, Ordering::Relaxed);
}

pub fn error(msg: &str) {
    eprintln!("pob-se: {msg}");
    #[cfg(windows)]
    if HAS_OUTPUT.load(Ordering::Relaxed) {
        return;
    }
    show(msg, true);
}

/// Result of install/uninstall/status: stdout, plus a dialog on Windows when
/// there is no console to print to.
pub fn info(msg: &str) {
    println!("{msg}");
    #[cfg(windows)]
    if !HAS_OUTPUT.load(Ordering::Relaxed) {
        show(msg, false);
    }
}

#[cfg(windows)]
fn show(msg: &str, is_error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MessageBoxW,
    };
    let text = crate::wide(msg);
    let title = crate::wide("PoB links → Solved Exile");
    let icon = if is_error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | icon,
        )
    };
}

#[cfg(windows)]
pub fn ask_install() -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDNO, IDYES, MB_ICONQUESTION, MB_YESNOCANCEL, MessageBoxW,
    };
    let text = crate::wide(
        "Open pob:// and pob2:// build links in Solved Exile instead of Path of Building?\n\n\
         Yes: register this program for the links.\n\
         No: give the links back to Path of Building.\n\
         Cancel: change nothing.",
    );
    let title = crate::wide("PoB links → Solved Exile");
    match unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNOCANCEL | MB_ICONQUESTION,
        )
    } {
        IDYES => Some(true),
        IDNO => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn show(msg: &str, is_error: bool) {
    // AppleScript string literal: escape backslashes and quotes.
    let text = msg.replace('\\', "\\\\").replace('"', "\\\"");
    let icon = if is_error { "stop" } else { "note" };
    let script = format!(
        "display dialog \"{text}\" with title \"PoB links → Solved Exile\" buttons {{\"OK\"}} default button 1 with icon {icon}"
    );
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show(msg: &str, is_error: bool) {
    use std::process::{Command, Stdio};
    let title = "PoB links → Solved Exile";
    let quiet = |c: &mut Command| {
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    };
    let kind = if is_error { "--error" } else { "--info" };
    let mut c = Command::new("zenity");
    c.args([kind, "--title", title, "--text", msg]);
    quiet(&mut c);
    if c.status().is_ok_and(|s| s.success()) {
        return;
    }
    let kind = if is_error { "--error" } else { "--msgbox" };
    let mut c = Command::new("kdialog");
    c.args(["--title", title, kind, msg]);
    quiet(&mut c);
    if c.status().is_ok_and(|s| s.success()) {
        return;
    }
    let mut c = Command::new("notify-send");
    c.args([title, msg]);
    quiet(&mut c);
    let _ = c.status();
}
