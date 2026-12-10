//! Opens the build in the Solved Exile app (PWA) when the user installed it
//! from Chrome or Edge; otherwise the caller falls back to the browser.
//!
//! Chromium browsers start an installed web app on a given page with
//! `<browser> --profile-directory=<p> --app-id=<id>
//! --app-launch-url-for-shortcuts-menu-item=<url>`; an already running
//! browser receives the request and opens the app window.

use std::path::PathBuf;
use std::process::Command;

/// Chromium derives a web app's id from its manifest id, so it is the same on
/// every machine and in Chrome and Edge alike.
pub const APP_ID: &str = "dpgkdjdcmjecohdgbccfbopeogjmejdm";
const APP_NAME: &str = "Solved Exile";
#[cfg(target_os = "macos")]
const APP_ORIGIN: &str = "https://app.solvedexile.com";

#[derive(Debug, PartialEq, Eq)]
pub struct Pwa {
    /// The program to start: the browser, or a wrapper such as `flatpak`.
    pub browser: PathBuf,
    /// Wrapper arguments that come before the browser flags, e.g.
    /// `run --command=… com.google.Chrome` for a Flatpak browser.
    pub prefix: Vec<String>,
    pub profile: Option<String>,
    pub app_id: String,
}

impl Pwa {
    pub fn command(&self, url: &str) -> Command {
        let mut cmd = Command::new(&self.browser);
        cmd.args(&self.prefix);
        if let Some(p) = &self.profile {
            cmd.arg(format!("--profile-directory={p}"));
        }
        cmd.arg(format!("--app-id={}", self.app_id))
            .arg(format!("--app-launch-url-for-shortcuts-menu-item={url}"));
        cmd
    }
}

/// Splits a command line into arguments: double quotes group. With
/// `backslash_escapes` (desktop entries) `\x` stands for `x`; Windows command
/// lines keep backslashes, which are path separators there.
fn split_command_line(line: &str, backslash_escapes: bool) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if backslash_escapes => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
                started = true;
            }
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(cur);
    }
    args
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    args.iter()
        .find_map(|a| a.strip_prefix(&prefix))
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// Windows: an "Installed apps" entry that Chrome/Edge write for a web app,
/// e.g. `"C:\…\chrome.exe" --profile-directory=Default --uninstall-app-id=<id>`.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn from_uninstall_entry(display_name: &str, uninstall: &str) -> Option<Pwa> {
    let args = split_command_line(uninstall, false);
    let app_id = flag_value(&args, "--uninstall-app-id")?;
    if app_id != APP_ID && display_name.trim() != APP_NAME {
        return None;
    }
    Some(Pwa {
        browser: PathBuf::from(args.first()?),
        prefix: Vec::new(),
        profile: flag_value(&args, "--profile-directory"),
        app_id,
    })
}

/// Linux: the launcher Chromium writes, `~/.local/share/applications/
/// chrome-<id>-<profile>.desktop` (or `msedge-…`), with an Exec line such as
/// `/opt/google/chrome/google-chrome --profile-directory=Default --app-id=<id>`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn from_desktop_entry(file_name: &str, contents: &str) -> Option<Pwa> {
    if !file_name.contains(APP_ID) {
        return None;
    }
    let exec = contents.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let args = split_command_line(exec, true);
    let app_id = flag_value(&args, "--app-id")?;
    if app_id != APP_ID {
        return None;
    }
    // Keep the launcher's own command (`env VAR=… chromium`, `flatpak run …
    // com.google.Chrome`); drop the flags we set ourselves and field codes
    // such as %U.
    let mut rest = args.iter().filter(|a| {
        !a.starts_with("--app-id=")
            && !a.starts_with("--profile-directory=")
            && !(a.len() == 2 && a.starts_with('%'))
    });
    Some(Pwa {
        browser: PathBuf::from(rest.next()?),
        prefix: rest.cloned().collect(),
        profile: flag_value(&args, "--profile-directory"),
        app_id,
    })
}

/// macOS: the profile folder from a shim's `CrAppModeUserDataDir`,
/// `…/Chrome/<profile>/Web Applications/_crx_<id>`. Chrome writes `-` there
/// for apps shared by profiles; then let the browser pick the profile.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn profile_from_user_data_dir(dir: &str) -> Option<String> {
    let before = dir.split("/Web Applications/").next()?;
    let profile = before.rsplit('/').next()?;
    (!profile.is_empty() && profile != "-" && profile != before).then(|| profile.to_string())
}

#[cfg(windows)]
pub fn find() -> Option<Pwa> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    let uninstall = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_READ,
        )
        .ok()?;
    uninstall.enum_keys().flatten().find_map(|name| {
        let key = uninstall.open_subkey_with_flags(&name, KEY_READ).ok()?;
        let display: String = key.get_value("DisplayName").unwrap_or_default();
        let command: String = key.get_value("UninstallString").ok()?;
        from_uninstall_entry(&display, &command).filter(|p| p.browser.is_file())
    })
}

#[cfg(target_os = "linux")]
pub fn find() -> Option<Pwa> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));
    let entries = std::fs::read_dir(data.join("applications")).ok()?;
    entries.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".desktop") {
            return None;
        }
        let text = std::fs::read_to_string(e.path()).ok()?;
        let pwa = from_desktop_entry(&name, &text)?;
        // The Exec line may name the browser without a path.
        let browser = if pwa.browser.is_absolute() {
            pwa.browser.clone()
        } else {
            which(&pwa.browser)?
        };
        browser.is_file().then_some(Pwa { browser, ..pwa })
    })
}

#[cfg(target_os = "linux")]
fn which(name: &std::path::Path) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(target_os = "macos")]
pub fn find() -> Option<Pwa> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let plist_value = |plist: &std::path::Path, key: &str| -> Option<String> {
        let out = Command::new("/usr/libexec/PlistBuddy")
            .args(["-c", &format!("Print :{key}")])
            .arg(plist)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !v.is_empty()).then_some(v)
    };
    for folder in ["Chrome Apps.localized", "Edge Apps.localized"] {
        let Ok(apps) = std::fs::read_dir(home.join("Applications").join(folder)) else {
            continue;
        };
        for app in apps.flatten() {
            let plist = app.path().join("Contents").join("Info.plist");
            if plist_value(&plist, "CrAppModeShortcutID").as_deref() != Some(APP_ID)
                || !plist_value(&plist, "CrAppModeShortcutURL")
                    .is_some_and(|u| u.starts_with(APP_ORIGIN))
            {
                continue;
            }
            // An app from a browser we cannot start (Canary, Chromium, …)
            // must not hide one from Chrome or Edge.
            let Some(browser) =
                plist_value(&plist, "CrBundleIdentifier").and_then(|id| browser_executable(&id))
            else {
                continue;
            };
            let profile = plist_value(&plist, "CrAppModeUserDataDir")
                .and_then(|d| profile_from_user_data_dir(&d));
            return Some(Pwa {
                browser,
                prefix: Vec::new(),
                profile,
                app_id: APP_ID.to_string(),
            });
        }
    }
    None
}

/// The executable inside the browser bundle with this bundle id.
#[cfg(target_os = "macos")]
fn browser_executable(bundle_id: &str) -> Option<PathBuf> {
    let (bundle, exe) = match bundle_id {
        "com.google.Chrome" => ("Google Chrome.app", "Google Chrome"),
        "com.google.Chrome.beta" => ("Google Chrome Beta.app", "Google Chrome Beta"),
        "com.microsoft.edgemac" => ("Microsoft Edge.app", "Microsoft Edge"),
        _ => return None,
    };
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [PathBuf::from("/Applications"), home.join("Applications")]
        .into_iter()
        .map(|d| d.join(bundle).join("Contents").join("MacOS").join(exe))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_uninstall_entry() {
        let p = from_uninstall_entry(
            "Solved Exile",
            "\"C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe\" --profile-directory=Default --uninstall-app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm",
        )
        .unwrap();
        assert_eq!(
            p.browser,
            PathBuf::from("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
        );
        assert_eq!(p.profile.as_deref(), Some("Default"));
        assert_eq!(p.app_id, APP_ID);
        // Other web apps and regular programs are ignored.
        assert_eq!(
            from_uninstall_entry(
                "Google Meet",
                "\"C:\\c.exe\" --uninstall-app-id=kjgfgldnnfoeklkmfkjfagphfepbbdan"
            ),
            None
        );
        assert_eq!(
            from_uninstall_entry("Solved Exile", "\"C:\\x\\unins000.exe\" /S"),
            None
        );
    }

    #[test]
    fn linux_desktop_entry() {
        let text = "[Desktop Entry]\nName=Solved Exile\n\
                    Exec=/opt/google/chrome/google-chrome --profile-directory=Profile\\ 1 --app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm\n";
        let p = from_desktop_entry(
            "chrome-dpgkdjdcmjecohdgbccfbopeogjmejdm-Default.desktop",
            text,
        )
        .unwrap();
        assert_eq!(p.browser, PathBuf::from("/opt/google/chrome/google-chrome"));
        assert_eq!(p.profile.as_deref(), Some("Profile 1"));
        assert_eq!(p.app_id, APP_ID);
        assert_eq!(
            from_desktop_entry("chrome-otherappid-Default.desktop", text),
            None
        );
        let plain = "[Desktop Entry]\nExec=/usr/bin/microsoft-edge --profile-directory=Default --app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm %U\n";
        let p = from_desktop_entry(
            "msedge-dpgkdjdcmjecohdgbccfbopeogjmejdm-Default.desktop",
            plain,
        )
        .unwrap();
        assert_eq!(p.profile.as_deref(), Some("Default"));
        assert!(p.prefix.is_empty(), "field code %U must be dropped");
    }

    #[test]
    fn linux_wrapped_launchers_keep_their_command() {
        let flatpak = "[Desktop Entry]\nExec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=/app/bin/chrome --file-forwarding com.google.Chrome --profile-directory=Default --app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm\n";
        let p = from_desktop_entry(
            "chrome-dpgkdjdcmjecohdgbccfbopeogjmejdm-Default.desktop",
            flatpak,
        )
        .unwrap();
        assert_eq!(p.browser, PathBuf::from("/usr/bin/flatpak"));
        let args: Vec<_> = p
            .command("https://x/")
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "run",
                "--branch=stable",
                "--arch=x86_64",
                "--command=/app/bin/chrome",
                "--file-forwarding",
                "com.google.Chrome",
                "--profile-directory=Default",
                "--app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm",
                "--app-launch-url-for-shortcuts-menu-item=https://x/",
            ]
        );
        let snap = "[Desktop Entry]\nExec=env BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/chromium_chromium.desktop /snap/bin/chromium --profile-directory=Default --app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm\n";
        let p = from_desktop_entry(
            "chrome-dpgkdjdcmjecohdgbccfbopeogjmejdm-Default.desktop",
            snap,
        )
        .unwrap();
        assert_eq!(p.browser, PathBuf::from("env"));
        assert_eq!(p.prefix.len(), 2);
        assert_eq!(p.prefix[1], "/snap/bin/chromium");
    }

    #[test]
    fn mac_profile_from_shim() {
        assert_eq!(
            profile_from_user_data_dir(
                "/Users/u/Library/Application Support/Google/Chrome/Default/Web Applications/_crx_x"
            ),
            Some("Default".into())
        );
        assert_eq!(
            profile_from_user_data_dir(
                "/Users/u/Library/Application Support/Google/Chrome/-/Web Applications/_crx_x"
            ),
            None
        );
    }

    #[test]
    fn command_line_has_launch_url() {
        let p = Pwa {
            browser: PathBuf::from("chrome"),
            prefix: Vec::new(),
            profile: Some("Default".into()),
            app_id: APP_ID.into(),
        };
        let cmd = p.command("https://app.solvedexile.com/poe1#build=eN");
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "--profile-directory=Default",
                "--app-id=dpgkdjdcmjecohdgbccfbopeogjmejdm",
                "--app-launch-url-for-shortcuts-menu-item=https://app.solvedexile.com/poe1#build=eN",
            ]
        );
    }
}
