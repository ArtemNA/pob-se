//! Windows: per-user registration under `HKCU\Software\Classes\<scheme>`.
//!
//! Path of Building registers itself in the same place, so the existing key
//! tree is copied to `HKCU\Software\pob-se\backup\<scheme>` first and copied
//! back on uninstall. Nothing outside HKCU is touched; no admin rights needed.

use super::{SCHEMES, copy_self};
use std::path::PathBuf;
use winreg::RegKey;
use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

const BACKUP_ROOT: &str = r"Software\pob-se\backup";

fn classes_path(scheme: &str) -> String {
    format!(r"Software\Classes\{scheme}")
}

fn backup_path(scheme: &str) -> String {
    format!(r"{BACKUP_ROOT}\{scheme}")
}

fn install_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("pob-se").join("pob-se.exe"))
}

fn handler_command(scheme_root: &RegKey) -> Option<String> {
    scheme_root
        .open_subkey_with_flags(r"shell\open\command", KEY_READ)
        .ok()?
        .get_value::<String, _>("")
        .ok()
}

fn is_ours(cmd: &str) -> bool {
    cmd.to_ascii_lowercase().contains(r"\pob-se\pob-se.exe")
}

/// Recursively copies all values and subkeys of `src` into `dst`.
fn copy_tree(src: &RegKey, dst: &RegKey) -> std::io::Result<()> {
    for item in src.enum_values() {
        let (name, value) = item?;
        dst.set_raw_value(&name, &value)?;
    }
    for name in src.enum_keys() {
        let name = name?;
        let child = src.open_subkey_with_flags(&name, KEY_READ)?;
        let (target, _) = dst.create_subkey(&name)?;
        copy_tree(&child, &target)?;
    }
    Ok(())
}

pub fn install() -> Result<String, String> {
    let exe = copy_self(&install_path()?)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut report = vec![format!("Installed to {}", exe.display())];

    for scheme in SCHEMES {
        let path = classes_path(scheme);
        if let Ok(existing) = hkcu.open_subkey_with_flags(&path, KEY_READ) {
            let current = handler_command(&existing).unwrap_or_default();
            let backed_up = hkcu
                .open_subkey_with_flags(backup_path(scheme), KEY_READ)
                .is_ok();
            if !is_ours(&current) && !backed_up {
                let (backup, _) = hkcu
                    .create_subkey(backup_path(scheme))
                    .map_err(|e| format!("Cannot create backup key: {e}"))?;
                copy_tree(&existing, &backup)
                    .map_err(|e| format!("Cannot back up {scheme}://: {e}"))?;
                report.push(format!("{scheme}:// previous handler saved: {current}"));
            }
            hkcu.delete_subkey_all(&path)
                .map_err(|e| format!("Cannot replace {scheme}:// key: {e}"))?;
        }

        let (root, _) = hkcu
            .create_subkey(&path)
            .map_err(|e| format!("Cannot create {path}: {e}"))?;
        let set = |key: &RegKey, name: &str, value: &str| {
            key.set_value(name, &value)
                .map_err(|e| format!("Cannot write {path}: {e}"))
        };
        set(&root, "", &format!("URL:{scheme}"))?;
        set(&root, "URL Protocol", "")?;
        let (icon, _) = root
            .create_subkey("DefaultIcon")
            .map_err(|e| e.to_string())?;
        set(&icon, "", &format!("\"{}\",0", exe.display()))?;
        let (cmd, _) = root
            .create_subkey(r"shell\open\command")
            .map_err(|e| e.to_string())?;
        set(&cmd, "", &format!("\"{}\" \"%1\"", exe.display()))?;
        report.push(format!("{scheme}:// → Solved Exile"));
    }
    forget_cached_name(&hkcu, &exe);
    Ok(report.join("\n"))
}

/// Windows caches an exe's display name by path. After an update from a build
/// without a version resource, browsers would keep showing "pob-se.exe", so
/// drop the cached entries for our own path; Windows re-reads them on demand.
fn forget_cached_name(hkcu: &RegKey, exe: &std::path::Path) {
    const MUI_CACHE: &str =
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
    let Ok(cache) = hkcu.open_subkey_with_flags(MUI_CACHE, KEY_SET_VALUE) else {
        return;
    };
    for suffix in ["FriendlyAppName", "ApplicationCompany"] {
        let _ = cache.delete_value(format!("{}.{suffix}", exe.display()));
    }
}

pub fn uninstall() -> Result<String, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut report = Vec::new();

    for scheme in SCHEMES {
        let path = classes_path(scheme);
        let current = hkcu
            .open_subkey_with_flags(&path, KEY_READ)
            .ok()
            .and_then(|k| handler_command(&k));
        if !current.as_deref().is_some_and(is_ours) {
            report.push(format!("{scheme}:// is not handled by pob-se; left as is."));
            continue;
        }
        hkcu.delete_subkey_all(&path)
            .map_err(|e| format!("Cannot remove {path}: {e}"))?;

        match hkcu.open_subkey_with_flags(backup_path(scheme), KEY_READ) {
            Ok(backup) => {
                let (root, _) = hkcu.create_subkey(&path).map_err(|e| e.to_string())?;
                copy_tree(&backup, &root)
                    .map_err(|e| format!("Cannot restore {scheme}://: {e}"))?;
                let restored = handler_command(&root).unwrap_or_default();
                report.push(format!("{scheme}:// restored: {restored}"));
            }
            Err(_) => report.push(format!(
                "{scheme}:// removed (no previous handler was saved)."
            )),
        }
    }
    let _ = hkcu.delete_subkey_all(r"Software\pob-se");

    // The running copy cannot delete itself; remove it only when run from elsewhere.
    if let Ok(installed) = install_path() {
        let me = std::env::current_exe()
            .ok()
            .and_then(|p| p.canonicalize().ok());
        if installed.exists() && me != installed.canonicalize().ok() {
            let _ = std::fs::remove_file(&installed);
            if let Some(dir) = installed.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
    Ok(report.join("\n"))
}

/// True when both schemes run this program.
pub fn is_installed() -> bool {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    SCHEMES.iter().all(|s| {
        hkcr.open_subkey_with_flags(s, KEY_READ)
            .ok()
            .and_then(|k| handler_command(&k))
            .is_some_and(|c| is_ours(&c))
    })
}

pub fn status() -> Result<String, String> {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    let lines: Vec<String> = SCHEMES
        .iter()
        .map(|scheme| {
            let cmd = hkcr
                .open_subkey_with_flags(scheme, KEY_READ)
                .ok()
                .and_then(|k| handler_command(&k));
            match cmd {
                Some(c) if is_ours(&c) => format!("{scheme}:// → Solved Exile ({c})"),
                Some(c) => format!("{scheme}:// → {c}"),
                None => format!("{scheme}:// → no handler"),
            }
        })
        .collect();
    Ok(lines.join("\n"))
}
