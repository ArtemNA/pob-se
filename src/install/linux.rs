//! Linux: a hidden `.desktop` entry plus `xdg-mime default` for
//! `x-scheme-handler/pob` and `x-scheme-handler/pob2`. Per user, no root.

use super::{SCHEMES, copy_self};
use std::path::PathBuf;
use std::process::Command;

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

fn desktop_path() -> Result<PathBuf, String> {
    Ok(data_home()?.join("applications").join(DESKTOP_FILE))
}

fn state_path() -> Result<PathBuf, String> {
    Ok(data_home()?.join("pob-se").join("previous-handlers"))
}

fn query_default(scheme: &str) -> Option<String> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", &format!("x-scheme-handler/{scheme}")])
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
fn exec_quote(path: &str) -> String {
    let mut s = String::from("\"");
    for c in path.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('"');
    s.replace('%', "%%")
}

pub fn install() -> Result<String, String> {
    let exe = copy_self(&bin_path()?)?;
    let desktop = desktop_path()?;
    let mut report = vec![format!("Installed to {}", exe.display())];

    // Remember who handled the links before, unless we already did.
    let state = state_path()?;
    if !state.exists() {
        let lines: Vec<String> = SCHEMES
            .iter()
            .map(|s| {
                format!(
                    "{s}={}",
                    query_default(s)
                        .filter(|d| d != DESKTOP_FILE)
                        .unwrap_or_default()
                )
            })
            .collect();
        std::fs::create_dir_all(state.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&state, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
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
    std::fs::create_dir_all(desktop.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&desktop, entry)
        .map_err(|e| format!("Cannot write {}: {e}", desktop.display()))?;
    let _ = Command::new("update-desktop-database")
        .arg(desktop.parent().unwrap())
        .status();

    for scheme in SCHEMES {
        set_default(DESKTOP_FILE, scheme)?;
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
                set_default(p, scheme)?;
                report.push(format!("{scheme}:// restored: {p}"));
            }
            None => report.push(format!("{scheme}:// had no previous handler.")),
        }
    }

    for path in [desktop_path()?, bin_path()?, state.clone()] {
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("Cannot remove {}: {e}", path.display()))?;
            report.push(format!("Removed {}", path.display()));
        }
    }
    if let Some(dir) = state.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    if let Ok(desktop) = desktop_path() {
        let _ = Command::new("update-desktop-database")
            .arg(desktop.parent().unwrap())
            .status();
    }
    Ok(report.join("\n"))
}

/// True when both schemes open our desktop entry.
pub fn is_installed() -> bool {
    SCHEMES
        .iter()
        .all(|s| query_default(s).as_deref() == Some(DESKTOP_FILE))
}

pub fn status() -> Result<String, String> {
    let lines: Vec<String> = SCHEMES
        .iter()
        .map(|s| match query_default(s) {
            Some(d) if d == DESKTOP_FILE => format!("{s}:// → Solved Exile ({d})"),
            Some(d) => format!("{s}:// → {d}"),
            None => format!("{s}:// → no handler"),
        })
        .collect();
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn exec_quoting() {
        assert_eq!(
            super::exec_quote("/home/a b/pob-se"),
            "\"/home/a b/pob-se\""
        );
        assert_eq!(super::exec_quote("/x/$y%z"), "\"/x/\\$y%%z\"");
    }
}
