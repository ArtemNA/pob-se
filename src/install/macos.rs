//! macOS: URL schemes belong to app bundles, so install builds a minimal
//! `~/Applications/<APP_NAME>.app` around this binary, registers it
//! with LaunchServices and makes it the default handler of both schemes.
//!
//! The LS* calls are deprecated in favour of async NSWorkspace APIs (macOS 12+)
//! but still work and cover macOS 10.13+.
#![allow(deprecated)]

use super::{SCHEMES, copy_self, merged_previous_handlers, recorded_handler, write_atomic};
use objc2_core_foundation::{CFString, CFURL};
use objc2_core_services::{
    LSCopyDefaultHandlerForURLScheme, LSRegisterURL, LSSetDefaultHandlerForURLScheme,
};
use std::path::PathBuf;
use std::process::Command;

pub const BUNDLE_ID: &str = "local.pob-se.handler";
/// Bundle names of earlier builds; removed on install and uninstall.
const LEGACY_APPS: [&str; 2] = [
    "PoB to Solved Exile.app",
    "Solved Exile build opener (unofficial).app",
];
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".into())
}

fn app_path() -> Result<PathBuf, String> {
    Ok(home()?
        .join("Applications")
        .join(format!("{}.app", crate::APP_NAME)))
}

/// Where install puts the binary that the links run.
pub fn installed_binary() -> Option<PathBuf> {
    app_path()
        .ok()
        .map(|app| app.join("Contents").join("MacOS").join("pob-se"))
}

fn state_path() -> Result<PathBuf, String> {
    Ok(home()?.join("Library/Application Support/pob-se/previous-handlers"))
}

fn info_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
    <key>CFBundleName</key><string>{name}</string>
    <key>CFBundleDisplayName</key><string>{name}</string>
    <key>CFBundleExecutable</key><string>pob-se</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>{version}</string>
    <key>CFBundleVersion</key><string>{version}</string>
    <key>LSMinimumSystemVersion</key><string>10.13</string>
    <key>LSUIElement</key><true/>
    <key>CFBundleURLTypes</key>
    <array>
        <dict>
            <key>CFBundleURLName</key><string>Path of Building build link</string>
            <key>CFBundleURLSchemes</key>
            <array><string>pob</string><string>pob2</string></array>
        </dict>
    </array>
</dict>
</plist>
"#,
        version = env!("CARGO_PKG_VERSION"),
        name = crate::APP_NAME
    )
}

fn default_handler(scheme: &str) -> Option<String> {
    let s = CFString::from_str(scheme);
    unsafe { LSCopyDefaultHandlerForURLScheme(&s) }.map(|h| h.to_string())
}

fn set_handler(scheme: &str, bundle_id: &str) -> Result<(), String> {
    let s = CFString::from_str(scheme);
    let id = CFString::from_str(bundle_id);
    let rc = unsafe { LSSetDefaultHandlerForURLScheme(&s, &id) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "LSSetDefaultHandlerForURLScheme({scheme}) failed: {rc}"
        ))
    }
}

/// Unregisters and deletes an app bundle; returns whether one was there.
fn remove_bundle(app: &std::path::Path) -> Result<bool, String> {
    if !app.exists() {
        return Ok(false);
    }
    let _ = Command::new(LSREGISTER).arg("-u").arg(app).status();
    std::fs::remove_dir_all(app).map_err(|e| format!("Cannot remove {}: {e}", app.display()))?;
    Ok(true)
}

fn legacy_app_paths() -> Result<Vec<PathBuf>, String> {
    let apps = home()?.join("Applications");
    Ok(LEGACY_APPS.iter().map(|name| apps.join(name)).collect())
}

pub fn install() -> Result<String, String> {
    // Earlier builds used the same bundle id under another name: drop them so
    // only one app claims it.
    for old in legacy_app_paths()? {
        remove_bundle(&old)?;
    }
    let app = app_path()?;
    let contents = app.join("Contents");
    std::fs::create_dir_all(contents.join("MacOS")).map_err(|e| e.to_string())?;
    std::fs::write(contents.join("Info.plist"), info_plist()).map_err(|e| e.to_string())?;
    copy_self(&contents.join("MacOS").join("pob-se"))?;

    // A downloaded binary carries the quarantine flag; an unsigned bundle is
    // refused on Apple Silicon. Both steps are best effort.
    let _ = Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&app)
        .status();
    let _ = Command::new("/usr/bin/codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(&app)
        .status();

    let url = CFURL::from_directory_path(&app).ok_or("Cannot build a URL for the app bundle")?;
    let rc = unsafe { LSRegisterURL(&url, true) };
    if rc != 0 {
        return Err(format!("LSRegisterURL failed: {rc}"));
    }

    let mut report = vec![format!("Installed {}", app.display())];
    // Remember who handles the links now, so uninstall can give them back.
    let state = state_path()?;
    let old = std::fs::read_to_string(&state).unwrap_or_default();
    let merged =
        merged_previous_handlers(&old, default_handler, |h| h.eq_ignore_ascii_case(BUNDLE_ID));
    if merged != old {
        write_atomic(&state, &merged)?;
    }
    for scheme in SCHEMES {
        set_handler(scheme, BUNDLE_ID)?;
        report.push(format!("{scheme}:// → Solved Exile"));
    }
    Ok(report.join("\n"))
}

pub fn uninstall() -> Result<String, String> {
    let mut report = Vec::new();
    let mut failed = false;
    let state = state_path()?;
    let previous = std::fs::read_to_string(&state).unwrap_or_default();
    // A failed restore (say, the previous app was deleted) must not stop the
    // clean-up, or every later run would still find pob-se installed.
    for scheme in SCHEMES {
        match recorded_handler(&previous, scheme) {
            Some(p) => match set_handler(scheme, &p) {
                Ok(()) => report.push(format!("{scheme}:// restored: {p}")),
                Err(e) => {
                    report.push(format!("Could not give {scheme}:// back to {p}: {e}"));
                    failed = true;
                }
            },
            None => report.push(format!("{scheme}:// had no previous handler.")),
        }
    }

    let mut apps = legacy_app_paths()?;
    apps.push(app_path()?);
    for app in apps {
        match remove_bundle(&app) {
            Ok(true) => report.push(format!("Removed {}", app.display())),
            Ok(false) => {}
            Err(e) => {
                report.push(e);
                failed = true;
            }
        }
    }
    let _ = std::fs::remove_file(&state);
    if let Some(dir) = state.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    if failed {
        return Err(report.join("\n"));
    }
    Ok(report.join("\n"))
}

/// True when install saved another app's handler that uninstall would bring
/// back.
pub fn has_previous_handler() -> bool {
    let state = state_path()
        .and_then(|p| std::fs::read_to_string(p).map_err(|e| e.to_string()))
        .unwrap_or_default();
    SCHEMES
        .iter()
        .any(|s| recorded_handler(&state, s).is_some())
}

/// True when both schemes open our bundle and it is still on disk.
pub fn is_installed() -> bool {
    let ours = SCHEMES
        .iter()
        .all(|s| default_handler(s).is_some_and(|h| h.eq_ignore_ascii_case(BUNDLE_ID)));
    ours && app_path().is_ok_and(|p| p.exists())
}

pub fn status() -> Result<String, String> {
    let lines: Vec<String> = SCHEMES
        .iter()
        .map(|s| match default_handler(s) {
            Some(h) if h.eq_ignore_ascii_case(BUNDLE_ID) && is_installed() => {
                format!("{s}:// → Solved Exile ({h})")
            }
            Some(h) if h.eq_ignore_ascii_case(BUNDLE_ID) => {
                format!("{s}:// → nothing (app removed)")
            }
            Some(h) => format!("{s}:// → {h}"),
            None => format!("{s}:// → no handler"),
        })
        .collect();
    Ok(lines.join("\n"))
}
