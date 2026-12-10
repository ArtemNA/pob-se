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

## Install

One file, one click. Run it again to undo. Per user, no admin rights.

**Windows:** download `pob-se.exe` from
[Releases](https://github.com/ArtemNA/pob-se/releases/latest) and double-click
it. It asks whether to take over `pob://` and `pob2://` links; run it again and
it offers to give them back to Path of Building. The exe is not code-signed, so
SmartScreen may warn on first run ("More info" → "Run anyway").

**macOS (Apple Silicon) and Linux (x86_64):** paste into Terminal:

```sh
curl -fsSL https://github.com/ArtemNA/pob-se/releases/latest/download/install.sh | sh
```

The script downloads the binary for your system, checks its SHA-256 and asks
the same question. Run the same command again to undo. Files fetched this way
are not quarantined, so macOS does not block the unsigned app.

Where it goes:

- **Windows**: `%LOCALAPPDATA%\pob-se\pob-se.exe`, registry keys under
  `HKCU\Software\Classes\pob` and `pob2`. The previous Path of Building keys
  are saved and restored on uninstall.
- **macOS**: `~/Applications/Solved Exile build opener (unofficial).app`, set as
  the default handler through LaunchServices.
- **Linux**: `~/.local/bin/pob-se` and
  `~/.local/share/applications/pob-se.desktop`, set with `xdg-mime`.

Installing or updating Path of Building may register its own handler again;
just run pob-se once more if that happens.

Browsers ask before opening the app ("Open Solved Exile build opener
(unofficial)?"). Tick "Always allow" in that prompt to skip it next time.

## Status

Quickly written, MIT, use it however you like.

- **Windows 11**: install, uninstall (restores Path of Building's registry keys
  exactly) and real links from pobb.in and poe.ninja opening in Solved Exile.
- **macOS 26 (Apple Silicon)**: install and uninstall through `install.sh`, and
  a real `pob://` link opening the build in the browser.
- **Linux**: tested in a sandbox (WSL Ubuntu) with stand-ins for `xdg-mime` and
  `xdg-open`; not yet on a real desktop. Chrome on Linux names the handler
  `xdg-open` in its prompt.
- Downloads tested live against pobb.in and poe.ninja; the other sites use the
  URLs from Path of Building's own table.

## Command line

```sh
pob-se                                     # ask, then install or uninstall
pob-se install | uninstall | status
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
so when the URL is too long for the OS command line (over 30 000 characters on
Windows) pob-se opens a small local HTML page that redirects to it.

## License

MIT

Path of Exile is a trademark of Grinding Gear Games. Solved Exile, Path of
Building and the build sites named here are the property of their respective
owners and are named only to describe what this tool works with.
