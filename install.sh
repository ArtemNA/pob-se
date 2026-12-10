#!/bin/sh
# Solved Exile build opener (unofficial) for macOS and Linux.
#
#   curl -fsSL https://github.com/ArtemNA/pob-se/releases/latest/download/install.sh | sh
#
# Asks, then installs, or uninstalls when it is already installed. Run the same
# command again to undo. Files fetched with curl carry no quarantine flag, so
# macOS Gatekeeper does not block the unsigned app.
#
# Pass a command to skip the question: ... | sh -s install   (or uninstall, status)
set -eu

BASE="${POB_SE_BASE:-https://github.com/ArtemNA/pob-se/releases/latest/download}"

case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) asset=pob-se-macos-arm64 ;;
    Darwin-x86_64) asset=pob-se-macos-x86_64 ;;
    Linux-x86_64 | Linux-amd64) asset=pob-se-linux-x86_64 ;;
    *)
        echo "Sorry, there is no build for $(uname -s) $(uname -m) yet." >&2
        exit 1
        ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

if ! curl -fsSL "$BASE/$asset" -o "$tmp/pob-se"; then
    echo "Could not download $asset. There may be no build for this system yet." >&2
    exit 1
fi
curl -fsSL "$BASE/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt"

expected=$(grep -E " \*?$asset\$" "$tmp/SHA256SUMS.txt" | cut -d' ' -f1)
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/pob-se" | cut -d' ' -f1)
else
    actual=$(shasum -a 256 "$tmp/pob-se" | cut -d' ' -f1)
fi
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    echo "Checksum mismatch for $asset; not running it." >&2
    exit 1
fi

chmod +x "$tmp/pob-se"
"$tmp/pob-se" "$@"
