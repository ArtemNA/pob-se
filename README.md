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

**Windows, the easy way:** download from
[Releases](https://github.com/ArtemNA/pob-se/releases/latest) and double-click:

- `pob-se-install.exe`: take over `pob://` and `pob2://` links
- `pob-se-uninstall.exe`: give them back to Path of Building

The exes are not code-signed, so Windows SmartScreen may warn on first run
("More info" → "Run anyway"). All three files are the same program; the file
name picks the action.

**From the command line** (any OS): one small binary, no runtime. Downloads use the system `curl` (built into
Windows 10 1803+, macOS and most Linux desktops). Everything is per user, no
admin rights.

```sh
pob-se install      # take over pob:// and pob2://
pob-se status       # show who handles the links
pob-se uninstall    # give the links back to Path of Building
```

On Windows you can also double-click `pob-se.exe` and answer the dialog. Any
copy of the binary whose name ends in `-install` or `-uninstall` does that
action on a double click.

Where it goes:

- **Windows**: `%LOCALAPPDATA%\pob-se\pob-se.exe`, registry keys under
  `HKCU\Software\Classes\pob` and `pob2`. The previous Path of Building keys are
  saved and restored by `uninstall`.
- **macOS**: `~/Applications/PoB to Solved Exile.app`, set as the default
  handler through LaunchServices.
- **Linux**: `~/.local/bin/pob-se` and `~/.local/share/applications/pob-se.desktop`,
  set with `xdg-mime`.

Installing or updating Path of Building may register its own handler again;
run `pob-se install` once more if that happens.

## Status

Quickly written, MIT, use it however you like.

- **Windows**: tested end to end: install, uninstall (restores Path of
  Building's registry keys exactly), and a real `pob://pobbin/…` link opening the
  build in Solved Exile.
- **macOS, Linux**: compile cleanly (`cargo clippy -D warnings`), not yet run on
  a real machine.
- Downloads tested live against pobb.in and poe.ninja (PoE 2); the other sites use the URLs from
  Path of Building's own table.

## Other commands

```sh
pob-se pob://pobbin/Y6jHZomP3qPi           # open one link
pob-se resolve pob://pobbin/Y6jHZomP3qPi   # print the Solved Exile URL only
```

## Build

```sh
cargo build --release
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
