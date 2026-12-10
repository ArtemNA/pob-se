//! macOS: URL schemes belong to app bundles, so install builds a minimal
//! `~/Applications/<APP_NAME>.app` around this binary, registers it
//! with LaunchServices and makes it the default handler of both schemes.
//!
//! The LS* calls are deprecated in favour of async NSWorkspace APIs (macOS 12+)
//! but still work and cover macOS 10.13+.
#![allow(deprecated)]

use super::{SCHEMES, copy_self};
use objc2_core_foundation::{CFString, CFURL};
use objc2_core_services::{
    LSCopyDefaultHandlerForURLScheme, LSRegisterURL, LSSetDefaultHandlerForURLScheme,
};
use std::path::PathBuf;
use std::process::Command;

pub const BUNDLE_ID: &str = "local.pob-se.handler";
/// Bundle name used by 0.1.0; removed on install and uninstall.
const LEGACY_APP: &str = "PoB to Solved Exile.app";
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

fn legacy_app_path() -> Result<PathBuf, String> {
    Ok(home()?.join("Applications").join(LEGACY_APP))
}

pub fn install() -> Result<String, String> {
    // Same bundle id under the 0.1.0 name: drop it so only one app claims it.
    remove_bundle(&legacy_app_path()?)?;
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
    let state = state_path()?;
    if !state.exists() {
        let lines: Vec<String> = SCHEMES
            .iter()
            .map(|s| {
                let prev = default_handler(s).filter(|h| !h.eq_ignore_ascii_case(BUNDLE_ID));
                format!("{s}={}", prev.unwrap_or_default())
            })
            .collect();
        std::fs::create_dir_all(state.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&state, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    }
    for scheme in SCHEMES {
        set_handler(scheme, BUNDLE_ID)?;
        report.push(format!("{scheme}:// → Solved Exile"));
    }
    Ok(report.join("\n"))
}

pub fn uninstall() -> Result<String, String> {
    let mut report = Vec::new();
    let state = state_path()?;
    let previous = std::fs::read_to_string(&state).unwrap_or_default();
    for scheme in SCHEMES {
        let prev = previous
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{scheme}=")))
            .map(str::trim)
            .filter(|p| !p.is_empty());
        match prev {
            Some(p) => {
                set_handler(scheme, p)?;
                report.push(format!("{scheme}:// restored: {p}"));
            }
            None => report.push(format!("{scheme}:// had no previous handler.")),
        }
    }

    for app in [app_path()?, legacy_app_path()?] {
        if remove_bundle(&app)? {
            report.push(format!("Removed {}", app.display()));
        }
    }
    let _ = std::fs::remove_file(&state);
    if let Some(dir) = state.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(report.join("\n"))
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
            Some(h) if h.eq_ignore_ascii_case(BUNDLE_ID) => format!("{s}:// → Solved Exile ({h})"),
            Some(h) => format!("{s}:// → {h}"),
            None => format!("{s}:// → no handler"),
        })
        .collect();
    Ok(lines.join("\n"))
}
