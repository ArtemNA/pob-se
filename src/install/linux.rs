//! Linux: a hidden `.desktop` entry plus `xdg-mime default` for
//! `x-scheme-handler/pob` and `x-scheme-handler/pob2`. Per user, no root.

use super::{SCHEMES, copy_self, merged_previous_handlers, recorded_handler, write_atomic};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const DESKTOP_FILE: &str = "pob-se.desktop";

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".into())
}

fn data_home() -> Result<PathBuf, String> {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(p) if !p.is_empty() => Ok(PathBuf::from(p)),
        _ => Ok(home()?.join(".local").join("share")),
    }
}

fn bin_path() -> Result<PathBuf, String> {
    Ok(home()?.join(".local").join("bin").join("pob-se"))
}

/// Where install puts the binary that the links run.
pub fn installed_binary() -> Option<PathBuf> {
    bin_path().ok()
}

fn desktop_path() -> Result<PathBuf, String> {
    Ok(data_home()?.join("applications").join(DESKTOP_FILE))
}

fn state_path() -> Result<PathBuf, String> {
    Ok(data_home()?.join("pob-se").join("previous-handlers"))
}

fn query_default(scheme: &str) -> Option<String> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", &format!("x-scheme-handler/{scheme}")])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn set_default(desktop: &str, scheme: &str) -> Result<(), String> {
    let status = Command::new("xdg-mime")
        .args(["default", desktop, &format!("x-scheme-handler/{scheme}")])
        .status()
        .map_err(|e| format!("Could not run xdg-mime: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("xdg-mime default failed for {scheme}:// ({status})"))
}

/// Quotes a path for the Exec key of a desktop entry.
///
/// Per the Desktop Entry spec, `"`, `` ` ``, `$` and `\` are backslash-escaped
/// inside the quotes, and then the string-level escape doubles every
/// backslash; `%` becomes `%%` because Exec reserves field codes.
fn exec_quote(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\").replace('%', "%%")
}

pub fn install() -> Result<String, String> {
    // Fail before writing anything when the association tool is missing.
    let has_xdg_mime = Command::new("xdg-mime")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !has_xdg_mime {
        return Err(
            "xdg-mime was not found. Install xdg-utils from your distribution, then run this again."
                .into(),
        );
    }

    let exe = copy_self(&bin_path()?)?;
    let desktop = desktop_path()?;
    let mut report = vec![format!("Installed to {}", exe.display())];

    // Remember who handles the links now, so uninstall can give them back.
    let state = state_path()?;
    let old = std::fs::read_to_string(&state).unwrap_or_default();
    let merged = merged_previous_handlers(&old, query_default, |h| h == DESKTOP_FILE);
    if merged != old {
        write_atomic(&state, &merged)?;
        report.push(format!("Previous handlers saved to {}", state.display()));
    }

    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={name}\n\
         Comment=Opens pob:// and pob2:// build links in Solved Exile\n\
         Exec={} %u\nTerminal=false\nNoDisplay=true\n\
         MimeType=x-scheme-handler/pob;x-scheme-handler/pob2;\n",
        exec_quote(&exe.to_string_lossy()),
        name = crate::APP_NAME
    );
    write_atomic(&desktop, &entry)?;
    let _ = Command::new("update-desktop-database")
        .arg(desktop.parent().unwrap())
        .stderr(Stdio::null())
        .status();

    for scheme in SCHEMES {
        set_default(DESKTOP_FILE, scheme)?;
        report.push(format!("{scheme}:// → Solved Exile"));
    }
    Ok(report.join("\n"))
}

pub fn uninstall() -> Result<String, String> {
    let mut report = Vec::new();
    let mut failed = false;
    let state = state_path()?;
    let previous = std::fs::read_to_string(&state).unwrap_or_default();

    for scheme in SCHEMES {
        // A failed restore must not stop the clean-up below, or every later
        // run would still find pob-se installed.
        match recorded_handler(&previous, scheme) {
            Some(p) => match set_default(&p, scheme) {
                Ok(()) => report.push(format!("{scheme}:// restored: {p}")),
                Err(e) => {
                    report.push(format!("Could not give {scheme}:// back to {p}: {e}"));
                    failed |= !forget_association(scheme, &mut report);
                }
            },
            None => {
                if forget_association(scheme, &mut report) {
                    report.push(format!("{scheme}:// had no previous handler."));
                } else {
                    failed = true;
                }
            }
        }
    }

    for path in [desktop_path()?, bin_path()?, state.clone()] {
        if path.exists() {
            match std::fs::remove_file(&path) {
                Ok(()) => report.push(format!("Removed {}", path.display())),
                Err(e) => {
                    report.push(format!("Cannot remove {}: {e}", path.display()));
                    failed = true;
                }
            }
        }
    }
    if let Some(dir) = state.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    if let Ok(desktop) = desktop_path() {
        let _ = Command::new("update-desktop-database")
            .arg(desktop.parent().unwrap())
            .stderr(Stdio::null())
            .status();
    }
    if failed {
        return Err(report.join("\n"));
    }
    Ok(report.join("\n"))
}

/// `mimeapps.list` files that `xdg-mime default` may have written to.
fn mimeapps_lists() -> Vec<PathBuf> {
    let config = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => home().ok().map(|h| h.join(".config")),
    };
    let mut lists: Vec<PathBuf> = config
        .into_iter()
        .map(|c| c.join("mimeapps.list"))
        .collect();
    if let Ok(data) = data_home() {
        lists.push(data.join("applications").join("mimeapps.list"));
    }
    lists
}

/// Drops our entry for the scheme so the link does not point at a desktop
/// file that is about to be removed. Returns false if a file could not be
/// rewritten (the reason is added to `report`).
fn forget_association(scheme: &str, report: &mut Vec<String>) -> bool {
    let mut ok = true;
    for list in mimeapps_lists() {
        let Ok(text) = std::fs::read_to_string(&list) else {
            continue;
        };
        let cleaned = remove_handler(&text, &format!("x-scheme-handler/{scheme}"), DESKTOP_FILE);
        if cleaned != text
            && let Err(e) = write_atomic(&list, &cleaned)
        {
            report.push(e);
            ok = false;
        }
    }
    ok
}

/// Removes `desktop` from every `mime=a;b;` line of a mimeapps.list, dropping
/// lines left empty.
fn remove_handler(text: &str, mime: &str, desktop: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if let Some(value) = line.strip_prefix(mime).and_then(|r| r.strip_prefix('=')) {
            let kept: Vec<&str> = value
                .split(';')
                .map(str::trim)
                .filter(|d| !d.is_empty() && *d != desktop)
                .collect();
            if kept.is_empty() {
                continue;
            }
            out.push_str(&format!("{mime}={};", kept.join(";")));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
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

/// True when both schemes open our desktop entry and it still exists.
pub fn is_installed() -> bool {
    desktop_path().is_ok_and(|p| p.exists())
        && bin_path().is_ok_and(|p| p.exists())
        && SCHEMES
            .iter()
            .all(|s| query_default(s).as_deref() == Some(DESKTOP_FILE))
}

pub fn status() -> Result<String, String> {
    let installed = is_installed();
    let lines: Vec<String> = SCHEMES
        .iter()
        .map(|s| match query_default(s) {
            Some(d) if d == DESKTOP_FILE && installed => format!("{s}:// → Solved Exile ({d})"),
            Some(d) if d == DESKTOP_FILE => format!("{s}:// → nothing ({d} removed)"),
            Some(d) => format!("{s}:// → {d}"),
            None => format!("{s}:// → no handler"),
        })
        .collect();
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn removes_only_our_handler() {
        let text = "[Default Applications]\n\
                    x-scheme-handler/pob=pob-se.desktop\n\
                    x-scheme-handler/pob2=pob-se.desktop;other.desktop;\n\
                    x-scheme-handler/pobx=pob-se.desktop\n\
                    text/html=firefox.desktop\n";
        let once = super::remove_handler(text, "x-scheme-handler/pob", "pob-se.desktop");
        let both = super::remove_handler(&once, "x-scheme-handler/pob2", "pob-se.desktop");
        assert_eq!(
            both,
            "[Default Applications]\n\
             x-scheme-handler/pob2=other.desktop;\n\
             x-scheme-handler/pobx=pob-se.desktop\n\
             text/html=firefox.desktop\n"
        );
    }

    #[test]
    fn exec_quoting() {
        // Plain path: only the quotes are added.
        assert_eq!(
            super::exec_quote("/home/a b/pob-se"),
            "\"/home/a b/pob-se\""
        );
        // `$` is quoted as `\$`, then the string escape doubles the backslash.
        assert_eq!(super::exec_quote("/x/$y%z"), "\"/x/\\\\$y%%z\"");
        // A literal backslash needs four backslashes in the file.
        assert_eq!(super::exec_quote("/a\\b"), "\"/a\\\\\\\\b\"");
    }
}
