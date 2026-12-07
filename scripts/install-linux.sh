#!/bin/sh
# Install Messenger Desktop on Linux from a GitHub release.
#
# Usage:
#   ./install-linux.sh                 # latest release, native package
#   ./install-linux.sh --appimage      # user-local AppImage
#   ./install-linux.sh --release v0.1.0
#   ./install-linux.sh --local ./messenger-desktop_0.1.0_amd64.deb
#
# The release checksum file is downloaded over HTTPS and verified before
# anything is installed. It protects against corruption in transit; it is not
# an independent signature. If you need that, build from source.
set -eu

REPO="${MESSENGER_DESKTOP_REPO:-messenger-desktop/messenger-desktop}"
RELEASE="latest"
FORMAT="auto"
LOCAL=""

fail() {
    echo "error: $*" >&2
    exit 1
}

while [ $# -gt 0 ]; do
    case "$1" in
        --release) [ $# -ge 2 ] || fail "--release needs a tag"; RELEASE="$2"; shift 2 ;;
        --release=*) RELEASE="${1#*=}"; shift ;;
        --appimage) FORMAT="appimage"; shift ;;
        --deb) FORMAT="deb"; shift ;;
        --rpm) FORMAT="rpm"; shift ;;
        --local) [ $# -ge 2 ] || fail "--local needs a file"; LOCAL="$2"; shift 2 ;;
        -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
        *) fail "unknown argument: $1" ;;
    esac
done

case "$(uname -m)" in
    x86_64|amd64) ARCH="amd64" ;;
    aarch64|arm64) ARCH="arm64" ;;
    *) fail "unsupported architecture: $(uname -m)" ;;
esac

install_local() {
    file="$1"
    [ -f "$file" ] || fail "not a file: $file"
    case "$file" in
        *.deb) sudo apt install -y "$file" ;;
        *.rpm) sudo dnf install -y "$file" 2>/dev/null || sudo zypper install -y "$file" ;;
        *.AppImage) install_appimage "$file" ;;
        *) fail "unsupported package: $file" ;;
    esac
}

install_appimage() {
    file="$1"
    target="$HOME/.local/bin"
    mkdir -p "$target"
    cp "$file" "$target/messenger-desktop.AppImage"
    chmod 755 "$target/messenger-desktop.AppImage"
    echo "Installed to $target/messenger-desktop.AppImage"
    case ":$PATH:" in
        *":$target:"*) ;;
        *) echo "Add $target to PATH to run it from a terminal." ;;
    esac
}

if [ -n "$LOCAL" ]; then
    install_local "$LOCAL"
    exit 0
fi

command -v curl >/dev/null 2>&1 || fail "curl is required"

if [ "$RELEASE" = "latest" ]; then
    BASE="https://github.com/$REPO/releases/latest/download"
else
    BASE="https://github.com/$REPO/releases/download/$RELEASE"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

download() {
    curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1" || fail "download failed: $1"
}

echo "Fetching checksums from $REPO ($RELEASE)"
download "$BASE/SHA256SUMS" "$tmp/SHA256SUMS" || fail "no SHA256SUMS for this release"

if [ "$FORMAT" = "auto" ]; then
    if command -v apt >/dev/null 2>&1; then FORMAT="deb"
    elif command -v dnf >/dev/null 2>&1 || command -v zypper >/dev/null 2>&1; then FORMAT="rpm"
    elif command -v pacman >/dev/null 2>&1; then FORMAT="pkg"
    else FORMAT="appimage"
    fi
fi

# Tauri's bundler uses different architecture spellings per format.
case "$FORMAT" in
    deb) NEEDLE="(amd64|arm64)\.deb\$" ;;
    rpm) NEEDLE="(x86_64|aarch64)\.rpm\$" ;;
    pkg) NEEDLE="(x86_64|aarch64)\.pkg\.tar\.zst\$" ;;
    appimage) NEEDLE="(amd64|arm64)\.AppImage\$" ;;
    *) fail "unknown format: $FORMAT" ;;
esac

if [ "$ARCH" = "amd64" ]; then
    ARCH_ALT="x86_64"
else
    ARCH_ALT="aarch64"
fi

ASSET="$(awk '{print $2}' "$tmp/SHA256SUMS" | grep -Ei "$NEEDLE" | grep -E "$ARCH|$ARCH_ALT" | head -n 1)"
[ -n "$ASSET" ] || fail "no $FORMAT package for $ARCH in SHA256SUMS"

echo "Downloading $ASSET"
download "$BASE/$ASSET" "$tmp/$ASSET"

(
    cd "$tmp"
    grep " $ASSET\$" SHA256SUMS >/dev/null 2>&1 || fail "$ASSET is not listed in SHA256SUMS"
    sha256sum --check --ignore-missing SHA256SUMS || fail "checksum verification failed"
)

case "$FORMAT" in
    deb) sudo apt install -y "$tmp/$ASSET" ;;
    rpm)
        if command -v dnf >/dev/null 2>&1; then sudo dnf install -y "$tmp/$ASSET"
        else sudo zypper install -y "$tmp/$ASSET"; fi ;;
    pkg) sudo pacman -U --noconfirm "$tmp/$ASSET" ;;
    appimage) install_appimage "$tmp/$ASSET" ;;
esac

echo "Done."
