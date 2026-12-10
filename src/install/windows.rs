//! Windows: per-user registration under `HKCU\Software\Classes\<scheme>`.
//!
//! Path of Building registers itself in the same place, so the existing key
//! tree is copied to `HKCU\Software\pob-se\backup\<scheme>` first and copied
//! back on uninstall. Nothing outside HKCU is touched; no admin rights needed.

use super::{SCHEMES, copy_self};
use std::path::PathBuf;
use winreg::RegKey;
use winreg::enums::{
    HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
};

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

/// Where install puts the binary that the links run.
pub fn installed_binary() -> Option<PathBuf> {
    install_path().ok()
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
    remove_moved_leftovers();
    let exe = copy_self(&install_path()?)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut report = vec![format!("Installed to {}", exe.display())];

    for scheme in SCHEMES {
        let path = classes_path(scheme);
        if let Ok(existing) = hkcu.open_subkey_with_flags(&path, KEY_READ) {
            let current = handler_command(&existing).unwrap_or_default();
            // Another program owns the links now (first install, or Path of
            // Building reinstalled itself): its keys become the backup, even if
            // an older backup exists.
            // A key without a command (say, left by an interrupted install) is
            // not worth a backup and must not replace a good one.
            if !current.is_empty() && !is_ours(&current) {
                let _ = hkcu.delete_subkey_all(backup_path(scheme));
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
        // Chrome and Edge show this description in their "Open …?" prompt
        // ("Open URL:pob?" with Path of Building's usual value).
        set(&root, "", crate::APP_NAME)?;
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
    remove_moved_leftovers();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut report = Vec::new();
    let mut failed = false;

    for scheme in SCHEMES {
        let path = classes_path(scheme);
        let current = hkcu
            .open_subkey_with_flags(&path, KEY_READ)
            .ok()
            .and_then(|k| handler_command(&k));
        if !current.as_deref().is_some_and(is_ours) {
            // A run that removed our key but failed to restore the backup
            // left the scheme without a key: finish the restore now.
            let key_missing = hkcu.open_subkey_with_flags(&path, KEY_READ).is_err();
            match hkcu.open_subkey_with_flags(backup_path(scheme), KEY_READ) {
                Ok(backup) if key_missing => {
                    match hkcu
                        .create_subkey(&path)
                        .and_then(|(root, _)| copy_tree(&backup, &root))
                    {
                        Ok(()) => {
                            report.push(format!("{scheme}:// restored from the saved backup."));
                            drop(backup);
                            let _ = hkcu.delete_subkey_all(backup_path(scheme));
                        }
                        Err(e) => {
                            report.push(format!("Cannot restore {scheme}://: {e}"));
                            failed = true;
                        }
                    }
                }
                _ => report.push(format!("{scheme}:// is not handled by pob-se; left as is.")),
            }
            continue;
        }
        if let Err(e) = hkcu.delete_subkey_all(&path) {
            report.push(format!("Cannot remove {path}: {e}"));
            failed = true;
            continue;
        }

        match hkcu.open_subkey_with_flags(backup_path(scheme), KEY_READ) {
            Ok(backup) => {
                let restored = hkcu
                    .create_subkey(&path)
                    .and_then(|(root, _)| copy_tree(&backup, &root).map(|()| root));
                match restored {
                    Ok(root) => {
                        let cmd = handler_command(&root).unwrap_or_default();
                        report.push(format!("{scheme}:// restored: {cmd}"));
                        drop(backup);
                        let _ = hkcu.delete_subkey_all(backup_path(scheme));
                    }
                    Err(e) => {
                        // Keep the backup so a later run can try again.
                        report.push(format!("Cannot restore {scheme}://: {e}"));
                        failed = true;
                    }
                }
            }
            Err(_) if machine_handler(scheme).is_some() => report.push(format!(
                "{scheme}:// removed; the handler installed for all users takes over again."
            )),
            Err(_) => report.push(format!(
                "{scheme}:// removed (no previous handler was saved)."
            )),
        }
    }
    // Only empty keys go: a backup for a scheme we did not touch stays.
    let _ = hkcu.delete_subkey(BACKUP_ROOT);
    let _ = hkcu.delete_subkey(r"Software\pob-se");

    // Keep the exe while a scheme could not be cleaned up: its keys may
    // still point at it.
    if !failed
        && let Ok(installed) = install_path()
        && installed.exists()
    {
        let me = std::env::current_exe()
            .ok()
            .and_then(|p| p.canonicalize().ok());
        if me == installed.canonicalize().ok() {
            // A running exe cannot be deleted, but it can be moved: move it
            // to %TEMP% so the install folder goes now, and let a hidden
            // cmd.exe delete the moved file once this process has exited.
            match move_running_exe_away(&installed) {
                Ok(moved) => {
                    if let Some(dir) = installed.parent() {
                        let _ = std::fs::remove_dir(dir);
                    }
                    delete_when_unlocked(&moved);
                    report.push(format!("Removed {}", installed.display()));
                }
                Err(e) => {
                    report.push(format!(
                        "{} is in use and stays ({e}); delete it after closing this window.",
                        installed.display()
                    ));
                }
            }
        } else {
            let _ = std::fs::remove_file(&installed);
            if let Some(dir) = installed.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
    if failed {
        return Err(report.join("\n"));
    }
    Ok(report.join("\n"))
}

const MOVED_PREFIX: &str = "pob-se-removed-";

/// Moves the running exe to a unique name in %TEMP%.
fn move_running_exe_away(exe: &std::path::Path) -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let moved =
        std::env::temp_dir().join(format!("{MOVED_PREFIX}{}-{stamp}.exe", std::process::id()));
    std::fs::rename(exe, &moved)?;
    Ok(moved)
}

/// Deletes `file` from a hidden cmd.exe that retries every second for two
/// minutes, so it works however long a result dialog keeps this process
/// alive. Anything left is picked up by `remove_moved_leftovers`.
fn delete_when_unlocked(file: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let path = file.display().to_string();
    // cmd expands %VAR% and ^ even inside quotes; such a %TEMP% is rare, and
    // the leftover is then cleaned up on the next run instead.
    if path.contains(['%', '^', '!', '"']) {
        return;
    }
    let script = format!(
        "/d /c for /l %i in (1,1,120) do @(ping -n 2 127.0.0.1 >nul & \
         del /f /q \"{path}\" 2>nul & if not exist \"{path}\" exit)"
    );
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let _ = std::process::Command::new(PathBuf::from(system).join("System32").join("cmd.exe"))
        .raw_arg(script)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Deletes exes moved to %TEMP% by earlier uninstalls that outlived the
/// clean-up window.
fn remove_moved_leftovers() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(MOVED_PREFIX) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The command of a machine-wide (HKLM) handler for `scheme`, if any.
fn machine_handler(scheme: &str) -> Option<String> {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(classes_path(scheme), KEY_READ)
        .ok()
        .and_then(|k| handler_command(&k))
        .filter(|c| !c.is_empty() && !is_ours(c))
}

/// True when uninstall gives the links to another program: a handler install
/// saved, or a machine-wide one (HKLM) that takes over once our per-user keys
/// are gone.
pub fn has_previous_handler() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    SCHEMES.iter().any(|s| {
        let saved = hkcu
            .open_subkey_with_flags(backup_path(s), KEY_READ)
            .ok()
            .and_then(|k| handler_command(&k));
        [saved, machine_handler(s)]
            .into_iter()
            .flatten()
            .any(|c| !c.is_empty() && !is_ours(&c))
    })
}

/// True when both schemes run this program and it is still on disk.
pub fn is_installed() -> bool {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    install_path().is_ok_and(|p| p.exists())
        && SCHEMES.iter().all(|s| {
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

#[cfg(test)]
mod tests {
    use super::{install_path, is_ours};

    /// The command install writes must be recognised as ours, or
    /// is_installed and uninstall would silently stop working.
    #[test]
    fn written_command_is_ours() {
        let exe = install_path().unwrap();
        assert!(is_ours(&format!("\"{}\" \"%1\"", exe.display())));
        assert!(!is_ours("\"C:\\PoB\\Path of Building.exe\" \"%1\""));
    }
}
