//! Registers this program as the handler of `pob://` and `pob2://`, and gives
//! the links back to the previous handler on uninstall.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{has_previous_handler, install, installed_binary, is_installed, status, uninstall};
#[cfg(target_os = "macos")]
pub use macos::{has_previous_handler, install, installed_binary, is_installed, status, uninstall};
#[cfg(windows)]
pub use windows::{
    has_previous_handler, install, installed_binary, is_installed, status, uninstall,
};

pub const SCHEMES: [&str; 2] = ["pob", "pob2"];

/// Builds the `scheme=handler` lines that uninstall restores on macOS and Linux.
///
/// A scheme whose current handler belongs to another app (first install, or
/// Path of Building took the links back) records that app; a scheme already
/// handled by us keeps whatever the old state recorded.
#[cfg(any(unix, test))]
pub fn merged_previous_handlers(
    old_state: &str,
    current: impl Fn(&str) -> Option<String>,
    is_ours: impl Fn(&str) -> bool,
) -> String {
    let mut out = String::new();
    for scheme in SCHEMES {
        let recorded = old_state
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{scheme}=")))
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let value = match current(scheme) {
            Some(handler) if !is_ours(&handler) => handler,
            _ => recorded,
        };
        out.push_str(&format!("{scheme}={value}\n"));
    }
    out
}

/// The handler `state` recorded for `scheme`, if any.
#[cfg(any(unix, test))]
pub fn recorded_handler(state: &str, scheme: &str) -> Option<String> {
    state
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{scheme}=")))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

/// Writes `contents` through a sibling temp file and a rename, so a crash or
/// a full disk never leaves a half-written file behind.
#[cfg(unix)]
pub fn write_atomic(path: &std::path::Path, contents: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}.new", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    std::fs::write(&tmp, contents)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("Cannot write {}: {e}", path.display())
        })
}

/// Copies the running binary to `dest` unless it already runs from there.
///
/// Writes a sibling temp file and renames it over `dest`: overwriting a binary
/// in place fails on Linux while it runs (ETXTBSY) and can get a re-signed
/// macOS binary killed by the code-signing cache.
pub fn copy_self(dest: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| format!("Cannot locate this program: {e}"))?;
    let same = match (me.canonicalize(), dest.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return Ok(dest.to_path_buf());
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    }
    let mut tmp_name = dest.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}.new", std::process::id()));
    let tmp = dest.with_file_name(tmp_name);
    let result = (|| {
        std::fs::copy(&me, &tmp).map_err(|e| format!("Cannot copy to {}: {e}", tmp.display()))?;
        // CopyFile keeps the "downloaded from the internet" mark; the
        // installed copy should not trigger SmartScreen on every run.
        #[cfg(windows)]
        {
            let mut stream = tmp.clone().into_os_string();
            stream.push(":Zone.Identifier");
            let _ = std::fs::remove_file(stream);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("Cannot chmod {}: {e}", tmp.display()))?;
        }
        std::fs::rename(&tmp, dest).map_err(|e| format!("Cannot replace {}: {e}", dest.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map(|()| dest.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::{merged_previous_handlers, recorded_handler};

    fn handlers<'a>(
        pob: Option<&'a str>,
        pob2: Option<&'a str>,
    ) -> impl Fn(&str) -> Option<String> + 'a {
        move |s| match s {
            "pob" => pob.map(str::to_string),
            _ => pob2.map(str::to_string),
        }
    }
    const OURS: &str = "pob-se.desktop";

    #[test]
    fn first_install_records_current_handlers() {
        let s = merged_previous_handlers("", handlers(Some("pob1.desktop"), None), |h| h == OURS);
        assert_eq!(s, "pob=pob1.desktop\npob2=\n");
    }

    #[test]
    fn reinstall_keeps_recorded_handlers() {
        let old = "pob=pob1.desktop\npob2=pob2app.desktop\n";
        let s = merged_previous_handlers(old, handlers(Some(OURS), Some(OURS)), |h| h == OURS);
        assert_eq!(s, old);
    }

    #[test]
    fn handler_that_took_links_back_replaces_stale_record() {
        let old = "pob=/old/pob.desktop\npob2=pob2app.desktop\n";
        let s =
            merged_previous_handlers(old, handlers(Some("/new/pob.desktop"), Some(OURS)), |h| {
                h == OURS
            });
        assert_eq!(s, "pob=/new/pob.desktop\npob2=pob2app.desktop\n");
    }

    #[test]
    fn recorded_handler_lookup() {
        let state = "pob=a.desktop\npob2=\n";
        assert_eq!(recorded_handler(state, "pob").as_deref(), Some("a.desktop"));
        assert_eq!(recorded_handler(state, "pob2"), None);
        assert_eq!(recorded_handler("", "pob"), None);
    }
}
