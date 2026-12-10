// A protocol handler must not flash a console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

/// Shown by browsers ("Open Solved Exile build opener (unofficial)?"), dialogs,
/// the macOS app bundle, the Linux desktop entry and the Windows file details.
pub const APP_NAME: &str = env!("POB_SE_APP_NAME");

mod fetch;
mod install;
mod link;
#[cfg(target_os = "macos")]
mod macos_app;
mod notify;
mod open;

use std::process::ExitCode;

const USAGE: &str = "\
pob-se: opens Path of Building links (pob://, pob2://) in Solved Exile

Usage:
  pob-se                   Ask, then install or uninstall (whichever applies)
  pob-se install           Handle pob:// and pob2:// links (current user only)
  pob-se uninstall         Give the links back to the previous handler
  pob-se status            Show who handles the links now
  pob-se resolve <link>    Print the Solved Exile URL for a link, open nothing
  pob-se <link>            Open a link, e.g. pob://pobbin/Y6jHZomP3qPi";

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
        Some("status") => report(install::status()),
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

/// One file for both directions: asks to install when the links are not ours
/// yet, and to give them back when they are.
fn toggle() -> ExitCode {
    let installed = install::is_installed();
    let question = if installed {
        "pob:// and pob2:// build links open in Solved Exile now.\n\n\
         Give them back to Path of Building?"
    } else {
        "Open Path of Building links (pob://, pob2://) from pobb.in, poe.ninja, \
         Maxroll and other build sites in Solved Exile?\n\n\
         Run this again any time to undo it."
    };
    match notify::confirm(question) {
        Some(true) if installed => report(install::uninstall()),
        Some(true) => report(install::install()),
        Some(false) => ExitCode::SUCCESS,
        None => {
            eprintln!("{USAGE}");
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
    use super::{NamedAction, action_from_name};
    use std::path::Path;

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
