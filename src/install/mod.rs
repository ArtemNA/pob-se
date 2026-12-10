//! Registers this program as the handler of `pob://` and `pob2://`, and gives
//! the links back to the previous handler on uninstall.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{install, is_installed, status, uninstall};
#[cfg(target_os = "macos")]
pub use macos::{install, is_installed, status, uninstall};
#[cfg(windows)]
pub use windows::{install, is_installed, status, uninstall};

pub const SCHEMES: [&str; 2] = ["pob", "pob2"];

/// Copies the running binary to `dest` unless it already runs from there.
#[allow(dead_code)]
pub fn copy_self(dest: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| format!("Cannot locate this program: {e}"))?;
    let same = match (me.canonicalize(), dest.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
        }
        std::fs::copy(&me, dest).map_err(|e| format!("Cannot copy to {}: {e}", dest.display()))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Cannot chmod {}: {e}", dest.display()))?;
    }
    Ok(dest.to_path_buf())
}
