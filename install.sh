#!/bin/sh
# Solved Exile build opener for macOS and Linux (unofficial community tool).
#
#   curl -fsSL https://github.com/ArtemNA/pob-se/releases/latest/download/install.sh | sh
#
# Asks, then installs, updates an installed copy, or uninstalls. Run the same
# command again to undo. Files fetched with curl carry no quarantine flag, so
# macOS Gatekeeper does not block the unsigned app.
#
# Pass a command to skip the question: ... | sh -s install   (or uninstall, status)
#
# Everything runs inside main(), called on the last line, so a download cut
# short in the middle of this script runs nothing.
set -eu

main() {
    base="${POB_SE_BASE:-https://github.com/ArtemNA/pob-se/releases/latest/download}"

    arch=$(uname -m)
    # A Terminal running under Rosetta reports x86_64 on Apple Silicon.
    if [ "$(uname -s)" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
        arch=arm64
    fi

    case "$(uname -s)-$arch" in
        Darwin-arm64) asset=pob-se-macos-arm64 ;;
        Darwin-x86_64)
            echo "Sorry, there is no build for Intel Macs yet (Apple Silicon only)." >&2
            exit 1
            ;;
        Linux-x86_64 | Linux-amd64) asset=pob-se-linux-x86_64 ;;
        *)
            echo "Sorry, there is no build for $(uname -s) $(uname -m) yet." >&2
            exit 1
            ;;
    esac

    # Not /tmp: hardened systems mount it noexec.
    cache="${XDG_CACHE_HOME:-${HOME:?HOME is not set}/.cache}"
    mkdir -p "$cache"
    tmp=$(mktemp -d "$cache/pob-se.XXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 130' INT TERM

    if ! curl -fsSL "$base/$asset" -o "$tmp/pob-se"; then
        echo "Could not download $asset. There may be no build for this system yet." >&2
        exit 1
    fi
    if ! curl -fsSL "$base/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt"; then
        echo "Could not download SHA256SUMS.txt." >&2
        exit 1
    fi

    # Catches a broken or truncated download. The checksum file comes from the
    # same release, so this is not a signature.
    expected=$(tr -d '\r' < "$tmp/SHA256SUMS.txt" | grep -E " \*?$asset\$" | cut -d' ' -f1)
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
}

main "$@"
