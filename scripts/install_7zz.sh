#!/bin/bash
# Install 7zz (7-Zip CLI) on the current system.
# Idempotent: checks if 7zz is already available.
#
# Two install routes:
#   system — sudo apt (Linux) / brew (macOS), as before
#   local  — official 7-Zip static binary into ./vendor/bin, no sudo needed;
#            used automatically when sudo is unavailable. After a local
#            install, run tests with 7zz on PATH:
#              export PATH="$PWD/vendor/bin:$PATH"
#            or just use the Makefile targets, which prepend vendor/bin.

set -e

if command -v 7zz >/dev/null 2>&1; then
    echo "7zz already installed at $(which 7zz)"
    exit 0
fi

os=$(uname)
arch=$(uname -m)

# Map machine arch to the 7-Zip release archive name.
case "$arch" in
    x86_64)  ziparch="linux-x64" ;;
    aarch64|arm64) ziparch="linux-arm64" ;;
    *) echo "ERROR: unsupported architecture '$arch'" >&2; exit 1 ;;
esac

# Known pin + walk-up fallbacks (new releases keep the same URL shape).
CANDIDATES="7z2501 7z2600 7z2601"

install_local() {
    local want="$PWD/vendor/bin"
    mkdir -p "$want"
    for v in $CANDIDATES; do
        url="https://www.7-zip.org/a/${v}-${ziparch}.tar.xz"
        tmp="$(mktemp -t 7zz-XXXXXX.tar.xz)"
        if curl -fsSL "$url" -o "$tmp" 2>/dev/null; then
            tar -xJf "$tmp" -C "$want" 7zz
            rm -f "$tmp"
            echo "7zz installed (local): $want/7zz"
            echo "Put it on your PATH for cargo tests / make oracle-check:"
            echo "  export PATH=\"$PWD/vendor/bin:\$PATH\""
            "$want/7zz" 2>&1 | head -3
            return 0
        fi
        rm -f "$tmp"
        echo "  [miss] $url"
    done
    echo "ERROR: no 7-Zip release URL worked — check https://www.7-zip.org/download.html" >&2
    return 1
}

if [ "$os" = "Darwin" ]; then
    echo "Installing 7zz on macOS..."
    brew install sevenzip || true
elif [ "$os" = "Linux" ]; then
    if sudo -n true 2>/dev/null; then
        echo "Installing 7zz on Linux (apt, sudo)..."
        sudo apt-get update
        sudo apt-get install -y p7zip-full
        # Create a symlink from 7z (which p7zip-full always provides) to 7zz
        # so the rest of the codebase can use a consistent name
        if ! command -v 7zz >/dev/null 2>&1; then
            sudo ln -sf /usr/bin/7z /usr/local/bin/7zz
        fi
    else
        echo "No sudo — installing 7zz locally into ./vendor/bin ..."
        install_local
    fi
else
    echo "ERROR: unsupported OS '$os'" >&2
    exit 1
fi

if ! command -v 7zz >/dev/null 2>&1 && [ ! -x vendor/bin/7zz ]; then
    echo "ERROR: 7zz install failed or not in PATH" >&2
    exit 1
fi
