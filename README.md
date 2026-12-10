# pob-se

Opens Path of Building build links (`pob://…`, `pob2://…`) in
[Solved Exile](https://app.solvedexile.com) instead of the Path of Building app.

Build sites such as pobb.in or Maxroll show an "Open in Path of Building"
button that starts a `pob://` (Path of Exile 1) or `pob2://` (Path of Exile 2)
link. pob-se takes over those links, downloads the build code from the site and
opens it at `app.solvedexile.com/poe1` or `/poe2`.

> **Unofficial.** pob-se is an independent community tool. It is not
> affiliated with, endorsed by or supported by Solved Exile, Path of Building,
> the build sites listed below, or Grinding Gear Games. Please don't send them
> bug reports about it; open an issue here instead.

## Supported sites

Same list as Path of Building itself:

| Link | Sites |
|---|---|
| `pob://` (PoE 1) | maxroll, pobcodes, pobbin, poeninja, pastebin, pastebinproxy, rentry, poedb |
| `pob2://` (PoE 2) | maxroll, pobbin, poeninja, poe2db, pastebin, pastebinproxy, rentry |

Example: `pob://pobbin/Y6jHZomP3qPi`

## Install, update, uninstall

Everything is per user; no admin rights. One file does all three: run it, and
it asks the one question that applies (install, update to this version, or
give the links back). The app is not code-signed.

### Windows 10 (1803 or newer) and 11

| | |
|---|---|
| **Install** | Download `pob-se.exe` from [Releases](https://github.com/ArtemNA/pob-se/releases/latest) and double-click it. Answer **Yes**. |
| **Update** | Download the new `pob-se.exe` and double-click it. It offers to replace the installed version. |
| **Uninstall** | Double-click the same `pob-se.exe` again and answer **Yes**. The links go back to Path of Building, or stop opening anything if it was not installed. (A newer copy offers to update instead.) |

SmartScreen may warn on first run because the exe is unsigned: click
**More info** → **Run anyway**. pob-se does not appear in Windows' "Installed
apps" list; uninstall it as shown above.

Without the download: press **Win+R**, paste
`%LOCALAPPDATA%\pob-se\pob-se.exe uninstall` and press Enter.

### macOS 11 or newer (Apple Silicon)

Paste into **Terminal**, then answer `y`:

```sh
curl -fsSL https://github.com/ArtemNA/pob-se/releases/latest/download/install.sh | sh
```

| | |
|---|---|
| **Install** | Run the command above. |
| **Update** | Run the same command; it offers to replace the installed version. |
| **Uninstall** | Run the same command again; it offers to remove the app. |

Without the question: `… | sh -s install` or `… | sh -s uninstall`. Without
the download:

```sh
~/Applications/"Solved Exile build opener.app"/Contents/MacOS/pob-se uninstall
```

Files fetched with `curl` are not quarantined, so macOS does not show the
"Apple could not verify…" warning. A copy downloaded with a browser would be
blocked, which is why there is no `.app` to download. Tested on macOS 26;
Intel Macs: no build yet.

### Linux (x86_64)

Needs `curl` and `xdg-utils` (`xdg-mime`, `xdg-open`), present on most
desktops. Same command and answers as macOS:

```sh
curl -fsSL https://github.com/ArtemNA/pob-se/releases/latest/download/install.sh | sh
```

Without the download: `~/.local/bin/pob-se uninstall`.

### Where it goes

- **Windows**: `%LOCALAPPDATA%\pob-se\pob-se.exe`; registry keys under
  `HKCU\Software\Classes\pob` and `pob2`. Path of Building's own keys are
  saved under `HKCU\Software\pob-se\backup` and put back on uninstall.
- **macOS**: `~/Applications/Solved Exile build opener.app`, the default
  handler in LaunchServices; the previous handler is saved in
  `~/Library/Application Support/pob-se`.
- **Linux**: `~/.local/bin/pob-se`,
  `~/.local/share/applications/pob-se.desktop` and `xdg-mime` defaults; the
  previous handler is saved in `~/.local/share/pob-se`.

Uninstall removes all of it.

### Solved Exile app (PWA)

If you installed Solved Exile as an app from Chrome or Edge ("Install Solved
Exile" in the browser), builds open in that app window instead of a browser
tab. Nothing to set up: pob-se looks for the installed app on every click
(Windows: Chrome/Edge's entry in installed apps; macOS: `~/Applications/Chrome
Apps` or `Edge Apps`; Linux: the app's launcher in
`~/.local/share/applications`). Uninstall the app and builds go back to the
browser. To see which one is used, run `status`: on Windows press **Win+R**
and enter `%LOCALAPPDATA%\pob-se\pob-se.exe status`; on macOS
`~/Applications/"Solved Exile build opener.app"/Contents/MacOS/pob-se status`;
on Linux `~/.local/bin/pob-se status`. Very long builds (over
about 30 000 characters of address) always use the browser.

### Good to know

- Browsers ask before opening the app: "Open Solved Exile build opener?". Tick
  "Always allow" to skip the question next time. Chrome on Linux shows
  `xdg-open` there instead of the name.
- Installing or updating Path of Building can take the links back. Run pob-se
  again to take them over; uninstall then returns them to the new Path of
  Building.
- After a click it takes a second or two (up to 30 s on a slow site) to
  download the build before the browser opens. No need to click again.
- Everything the app shows is in English.
- A copy of the program renamed to end in `-install` or `-uninstall` (as the
  0.1.0 release shipped them) does that action without asking.

## Privacy

- When you open a link, pob-se downloads the build from the site in the link
  (pobb.in, poe.ninja, …). That site sees your IP address and the user agent
  `pob-se/<version>`, as it would for Path of Building.
- The build goes to Solved Exile in the `#build=` part of the address. Browsers
  do not send that part to the server with the page request; Solved Exile's
  page reads it in your browser. Like any address, it stays in your browser
  history (and history sync, if you use it).
- For very long builds pob-se writes a small redirect page to a per-user
  temporary folder; such pages are deleted after a day.
- pob-se sends nothing else anywhere and keeps no logs.

## Status

Quickly written, MIT, use it however you like.

- **Windows 11**: install by double-click, and real "Open in Path of
  Building" clicks in Chrome and Edge opening the build in Solved Exile, in
  the browser and in the installed Solved Exile app.
- **macOS 26 (Apple Silicon)**: install, update and uninstall through
  `install.sh`, and real `pob://` links opening the build in the browser and
  in the installed Solved Exile app.
- **Linux**: tested in a sandbox (WSL Ubuntu) with stand-ins for `xdg-mime` and
  `xdg-open`; not yet on a real desktop.
- Downloads tested live against pobb.in and poe.ninja; the other sites use the
  URLs from Path of Building's own table.

## Command line

```sh
pob-se                                     # ask: install, update or uninstall
pob-se install | uninstall | status | --version
pob-se pob://pobbin/Y6jHZomP3qPi           # open one link
pob-se resolve pob://pobbin/Y6jHZomP3qPi   # print the Solved Exile URL only
```

## Build

```sh
cargo build --release
# static Linux binary from any host:
rustup target add x86_64-unknown-linux-musl
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --release --target x86_64-unknown-linux-musl
```

## How it works

Solved Exile reads a build code from the URL fragment:
`https://app.solvedexile.com/poe1#build=<url-encoded PoB code>`. Codes are long,
so when the URL is too long to pass on a command line (over 30 000
characters) pob-se opens a small local HTML page that redirects to it.

## License

MIT

Path of Exile is a trademark of Grinding Gear Games. Solved Exile, Path of
Building and the build sites named here are the property of their respective
owners and are named only to describe what this tool works with.
