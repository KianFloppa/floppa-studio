#!/usr/bin/env bash
# Installs a Floppa Studio update on Arch/CachyOS: floppa-update.sh <version> <sha256> <pid of the running app>
# Downloads the package from the GitHub release, checks the SHA-256, installs it with pacman (the system asks for
# the password) and starts Floppa Studio again.
set -u
VERSION=$1
SHA=$2
APP_PID=$3
URL="https://github.com/KianFloppa/floppa-studio/releases/download/linux-$VERSION/floppa-studio-linux-x86_64.pkg.tar.zst"
say() { notify-send -a "Floppa Studio" "Floppa Studio update" "$1" 2>/dev/null || true; echo "$1"; }
fail() { say "$1"; exit 1; }
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ && $SHA =~ ^[0-9a-f]{64}$ ]] || fail "The update information looks wrong. Nothing was changed."
DIR=$(mktemp -d) || fail "Could not make a temporary folder."
trap 'rm -rf "$DIR"' EXIT
say "Downloading $VERSION"
curl -fL --retry 3 -o "$DIR/floppa-studio.pkg.tar.zst" "$URL" || fail "Download failed. Nothing was changed."
echo "$SHA  $DIR/floppa-studio.pkg.tar.zst" | sha256sum -c --status - || fail "The download is damaged (wrong checksum). Nothing was changed."
while kill -0 "$APP_PID" 2>/dev/null; do sleep 0.5; done
pkexec pacman -U --noconfirm "$DIR/floppa-studio.pkg.tar.zst" || fail "Not installed (password prompt closed or pacman failed)."
say "Updated to $VERSION"
setsid floppa-studio >/dev/null 2>&1 &
