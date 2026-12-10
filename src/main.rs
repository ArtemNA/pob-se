// A protocol handler must not flash a console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

/// Shown by browsers ("Open Solved Exile build opener?"), dialogs,
/// the macOS app bundle, the Linux desktop entry and the Windows file details.
pub const APP_NAME: &str = env!("POB_SE_APP_NAME");

mod fetch;
mod install;
mod link;
#[cfg(target_os = "macos")]
mod macos_app;
mod notify;
mod open;
mod pwa;

use std::process::ExitCode;

const USAGE: &str = "\
pob-se: opens Path of Building links (pob://, pob2://) in Solved Exile

Usage:
  pob-se                   Ask, then install, update or uninstall (whichever applies)
  pob-se install           Handle pob:// and pob2:// links (current user only)
  pob-se uninstall         Give the links back to the previous handler
  pob-se status            Show who handles the links now
  pob-se resolve <link>    Print the Solved Exile URL for a link, open nothing
  pob-se <link>            Open a link, e.g. pob://pobbin/Y6jHZomP3qPi
  pob-se --version         Print the version";

const VERSION_LINE: &str = concat!("pob-se ", env!("CARGO_PKG_VERSION"));

#[cfg(windows)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Lets `println!` reach the terminal when started from one on Windows, and
/// records whether any output is visible (terminal or redirected stdout).
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    let out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let redirected = !out.is_null() && out != INVALID_HANDLE_VALUE;
    let attached = !redirected && unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    notify::set_has_output(redirected || attached);
}

fn resolve(uri: &str) -> Result<(link::BuildLink, String), String> {
    let build = link::parse(uri).map_err(|e| e.to_string())?;
    let body = fetch::get(&build.download_url).map_err(|e| {
        format!(
            "Could not download the build from {}:\n{e}",
            build.site_label
        )
    })?;
    let code = link::clean_code(&body).ok_or_else(|| {
        format!(
            "{} did not return a build code for \"{}\". The build may have been deleted.",
            build.site_label, build.build_id
        )
    })?;
    let url = link::solved_exile_url(build.game, &code);
    Ok((build, url))
}

/// Resolves a link and opens it in the browser. Reports errors in a dialog.
pub fn handle_link(uri: &str) -> bool {
    match resolve(uri).and_then(|(_, url)| open::open_url(&url)) {
        Ok(()) => true,
        Err(e) => {
            notify::error(&e);
            false
        }
    }
}

fn report(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(msg) => {
            notify::info(&msg);
            ExitCode::SUCCESS
        }
        Err(e) => {
            notify::error(&e);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    #[cfg(windows)]
    attach_console();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("install") => report(install::install()),
        Some("uninstall") => report(install::uninstall()),
        Some("status") => report(install::status().map(|links| {
            let app = match pwa::find() {
                Some(p) => format!(
                    "Solved Exile app: installed, builds open in it ({})",
                    p.browser.display()
                ),
                None => "Solved Exile app: not installed, builds open in the browser".to_string(),
            };
            format!("{links}\n{app}")
        })),
        Some("resolve") => match args.get(1).map(|a| resolve(a)) {
            Some(Ok((build, url))) => {
                eprintln!(
                    "{} {} → {} chars",
                    build.site_label,
                    build.build_id,
                    url.len()
                );
                println!("{url}");
                ExitCode::SUCCESS
            }
            Some(Err(e)) => {
                eprintln!("pob-se: {e}");
                ExitCode::FAILURE
            }
            None => {
                eprintln!("{USAGE}");
                ExitCode::FAILURE
            }
        },
        Some("-V" | "--version") => {
            println!("{VERSION_LINE}");
            ExitCode::SUCCESS
        }
        Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(uri) if uri.contains(':') => {
            if handle_link(uri) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some(_) => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
        None => no_args(),
    }
}

/// What a double click does, from the file name: release builds ship the same
/// binary as `pob-se-install` and `pob-se-uninstall`.
#[derive(Debug, PartialEq, Eq)]
enum NamedAction {
    Install,
    Uninstall,
}

fn action_from_name(path: &std::path::Path) -> Option<NamedAction> {
    let stem = path.file_stem()?.to_string_lossy().to_ascii_lowercase();
    // Browsers name repeated downloads "pob-se-install (1).exe".
    let stem = stem.split(" (").next().unwrap_or(&stem).trim();
    if stem.ends_with("-uninstall") || stem.ends_with("_uninstall") {
        Some(NamedAction::Uninstall)
    } else if stem.ends_with("-install") || stem.ends_with("_install") {
        Some(NamedAction::Install)
    } else {
        None
    }
}

/// What running the file without arguments offers.
#[derive(Debug, PartialEq, Eq)]
enum Offer {
    /// Not installed: take over the links.
    Install,
    /// Installed, but another version: replace it with this one.
    Update,
    /// Installed: give the links back to the app that had them before.
    Restore,
    /// Installed, nothing to give back: remove and leave the links unhandled.
    Remove,
}

fn choose_offer(installed: bool, same_version: bool, has_previous: bool) -> Offer {
    match (installed, same_version, has_previous) {
        (false, _, _) => Offer::Install,
        (true, false, _) => Offer::Update,
        (true, true, true) => Offer::Restore,
        (true, true, false) => Offer::Remove,
    }
}

/// The version the installed copy reports, or `None` if it is missing or too
/// old to answer `--version` (0.1.0 printed usage instead).
fn installed_version() -> Option<String> {
    let path = install::installed_binary()?;
    if !path.exists() {
        return None;
    }
    let mut cmd = std::process::Command::new(&path);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdout(std::process::Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    // Whatever sits at that path, never let it hold up the question.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let line = out.trim().to_string();
    line.starts_with("pob-se ").then_some(line)
}

/// True when the running file is the installed copy itself.
fn running_installed_copy() -> bool {
    let me = std::env::current_exe().and_then(|p| p.canonicalize());
    let installed = install::installed_binary().map(|p| p.canonicalize());
    matches!((me, installed), (Ok(me), Some(Ok(installed))) if me == installed)
}

/// `X.Y.Z` from a `pob-se X.Y.Z` line, as numbers for comparing.
fn version_triple(line: &str) -> Option<(u32, u32, u32)> {
    let mut parts = line.strip_prefix("pob-se ")?.trim().split('.');
    let mut next = || parts.next()?.split(['-', '+']).next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

/// The update question, telling an update from a downgrade. An installed
/// copy that cannot report its version is older than `--version` (0.1.0).
fn update_question(installed: Option<&str>) -> String {
    let ours = env!("CARGO_PKG_VERSION");
    match installed.and_then(version_triple) {
        Some(theirs) if Some(theirs) > version_triple(VERSION_LINE) => format!(
            "A newer version of {APP_NAME} ({}) is installed.\n\n\
             Replace it with this older version {ours}?",
            installed.unwrap_or_default().trim_start_matches("pob-se ")
        ),
        _ => format!(
            "An older version of {APP_NAME} is installed.\n\n\
             Update it to version {ours}?"
        ),
    }
}

/// One file for every direction: installs when the links are not ours yet,
/// updates an installed copy of another version, and otherwise offers to
/// give the links back.
fn toggle() -> ExitCode {
    let installed = install::is_installed();
    let installed_ver = if installed && !running_installed_copy() {
        installed_version()
    } else {
        None
    };
    let same_version =
        installed && (running_installed_copy() || installed_ver.as_deref() == Some(VERSION_LINE));
    let offer = choose_offer(
        installed,
        same_version,
        installed && install::has_previous_handler(),
    );
    let question = match offer {
        Offer::Install => "Open Path of Building links (pob://, pob2://) from pobb.in, \
             poe.ninja, Maxroll and other build sites in Solved Exile?\n\n\
             Run this again any time to undo it."
            .to_string(),
        Offer::Update => update_question(installed_ver.as_deref()),
        Offer::Restore => "pob:// and pob2:// build links open in Solved Exile now.\n\n\
             Give them back to the app that opened them before (usually Path of Building)?"
            .to_string(),
        Offer::Remove => "pob:// and pob2:// build links open in Solved Exile now.\n\n\
             Uninstall? The links will no longer open anything."
            .to_string(),
    };
    match notify::confirm(&question) {
        Some(true) => match offer {
            Offer::Install | Offer::Update => report(install::install().map(|details| {
                format!(
                    "Done. \"Open in Path of Building\" buttons on build sites now open \
                     the build in Solved Exile.\n\n{details}"
                )
            })),
            Offer::Restore | Offer::Remove => report(
                install::uninstall()
                    .map(|details| format!("Done. {APP_NAME} is removed.\n\n{details}")),
            ),
        },
        Some(false) => {
            println!("Nothing changed.");
            ExitCode::SUCCESS
        }
        None => {
            notify::error(
                "There is no terminal to ask in. Run it from a terminal, or use \
                 `pob-se install` or `pob-se uninstall`.",
            );
            ExitCode::FAILURE
        }
    }
}

/// Started without arguments: `*-install` / `*-uninstall` binaries do that;
/// the macOS app bundle waits for the URL Apple Event; otherwise toggle.
fn no_args() -> ExitCode {
    match std::env::current_exe()
        .ok()
        .and_then(|p| action_from_name(&p))
    {
        Some(NamedAction::Install) => return report(install::install()),
        Some(NamedAction::Uninstall) => return report(install::uninstall()),
        None => {}
    }
    #[cfg(target_os = "macos")]
    {
        let in_bundle = std::env::current_exe()
            .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
            .unwrap_or(false);
        if in_bundle {
            macos_app::run();
            return ExitCode::SUCCESS;
        }
    }
    toggle()
}

#[cfg(test)]
mod tests {
    use super::{NamedAction, Offer, action_from_name, choose_offer};
    use std::path::Path;

    #[test]
    fn update_question_tells_update_from_downgrade() {
        use super::{update_question, version_triple};
        assert_eq!(version_triple("pob-se 0.2.0"), Some((0, 2, 0)));
        assert_eq!(version_triple("pob-se 1.10.3-beta"), Some((1, 10, 3)));
        assert_eq!(version_triple("usage text"), None);
        assert!(update_question(None).starts_with("An older version"));
        assert!(update_question(Some("pob-se 0.0.1")).starts_with("An older version"));
        assert!(update_question(Some("pob-se 99.0.0")).starts_with("A newer version"));
        assert!(update_question(Some("pob-se 99.0.0")).contains("(99.0.0)"));
    }

    #[test]
    fn offers_follow_install_state() {
        assert_eq!(choose_offer(false, false, false), Offer::Install);
        assert_eq!(choose_offer(false, true, true), Offer::Install);
        assert_eq!(choose_offer(true, false, true), Offer::Update);
        assert_eq!(choose_offer(true, false, false), Offer::Update);
        assert_eq!(choose_offer(true, true, true), Offer::Restore);
        assert_eq!(choose_offer(true, true, false), Offer::Remove);
    }

    #[test]
    fn action_from_file_name() {
        let a = |p: &str| action_from_name(Path::new(p));
        assert_eq!(a("C:/dl/pob-se-install.exe"), Some(NamedAction::Install));
        assert_eq!(
            a("C:/dl/pob-se-uninstall.exe"),
            Some(NamedAction::Uninstall)
        );
        assert_eq!(
            a("C:/dl/POB-SE-Uninstall (2).exe"),
            Some(NamedAction::Uninstall)
        );
        assert_eq!(a("/home/u/pob-se_install"), Some(NamedAction::Install));
        assert_eq!(a("C:/dl/pob-se.exe"), None);
        assert_eq!(a("C:/dl/installer.exe"), None);
    }
}
