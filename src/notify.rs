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
    // In a terminal (install.sh, manual commands) the line above is enough;
    // a link opened from the browser has no terminal and gets a dialog.
    #[cfg(not(windows))]
    {
        use std::io::IsTerminal;
        if std::io::stderr().is_terminal() {
            return;
        }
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
    let title = crate::wide(crate::APP_NAME);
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

/// Yes/no question: a dialog on Windows, the terminal elsewhere. `None` when
/// there is nobody to ask.
#[cfg(windows)]
pub fn confirm(question: &str) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
    };
    let text = crate::wide(question);
    let title = crate::wide(crate::APP_NAME);
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    Some(answer == IDYES)
}

/// Reads the answer from the controlling terminal, so it also works under
/// `curl … | sh`, where stdin is the script.
#[cfg(not(windows))]
pub fn confirm(question: &str) -> Option<bool> {
    use std::io::{BufRead, BufReader, Write};
    let tty = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .ok()?;
    let mut out = tty.try_clone().ok()?;
    writeln!(out, "{}\n\n{question}", crate::APP_NAME).ok()?;
    write!(out, "[y/N] ").ok()?;
    out.flush().ok()?;
    let mut line = String::new();
    BufReader::new(tty).read_line(&mut line).ok()?;
    Some(matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

#[cfg(target_os = "macos")]
fn show(msg: &str, is_error: bool) {
    // AppleScript string literal: escape backslashes and quotes.
    let text = msg.replace('\\', "\\\\").replace('"', "\\\"");
    let icon = if is_error { "stop" } else { "note" };
    let script = format!(
        "display dialog \"{text}\" with title \"{app}\" buttons {{\"OK\"}} default button 1 with icon {icon}",
        app = crate::APP_NAME
    );
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show(msg: &str, is_error: bool) {
    use std::process::{Command, Stdio};
    let title = crate::APP_NAME;
    let quiet = |c: &mut Command| {
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    };
    let kind = if is_error { "--error" } else { "--info" };
    let mut c = Command::new("zenity");
    // --no-markup: messages may contain `&` or `<` (URLs, curl errors).
    c.args([kind, "--no-markup", "--title", title, "--text", msg]);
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
