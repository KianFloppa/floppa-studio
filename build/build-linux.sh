#!/usr/bin/env bash
# Floppa Studio for Arch Linux and CachyOS (runs on GitHub Actions in an archlinux container, never on Kian's PC).
# Same sources, pins and patches as build.ps1; the result is one pacman package in dist/.
# No game capture hook on Linux: capture is PipeWire (screen or window), so nothing is loaded into games.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=${WORK:-/tmp/fs}
cfg() { python -c "import json;d=json.load(open('$ROOT/floppa.json'));print($1)"; }
VERSION=$(cfg "d['version']")
OBS_TAG=$(cfg "d['obs']['tag']")
AITUM_TAG=$(cfg "d['aitum']['tag']")
echo "Floppa Studio $VERSION for Linux from OBS Studio $OBS_TAG + Aitum Stream Suite $AITUM_TAG"

rm -rf "$WORK" "$ROOT/dist"
mkdir -p "$WORK" "$ROOT/dist"
OBS=$WORK/obs
STAGE=$WORK/stage
PREFIX=/opt/floppa-studio

echo "::group::Sources"
git config --global advice.detachedHead false
git clone -q --depth 1 --branch "$OBS_TAG" --recurse-submodules --shallow-submodules "$(cfg "d['obs']['repo']")" "$OBS"
git clone -q --depth 1 --branch "$AITUM_TAG" "$(cfg "d['aitum']['repo']")" "$OBS/plugins/aitum-stream-suite"
for p in "$ROOT"/patches/obs/*.patch; do echo "OBS: $(basename "$p")"; git -C "$OBS" apply "$p"; done
for p in "$ROOT"/patches/obs-websocket/*.patch; do [ -e "$p" ] || continue; git -C "$OBS/plugins/obs-websocket" apply "$p"; done
for p in "$ROOT"/patches/aitum/*.patch; do echo "Aitum: $(basename "$p")"; git -C "$OBS/plugins/aitum-stream-suite" apply "$p"; done
# The OBS logo is the OBS Project's trademark: our icon everywhere
cp "$ROOT/assets/icon256.png" "$OBS/frontend/forms/images/obs.png"
cp "$ROOT/assets/icon-paused256.png" "$OBS/frontend/forms/images/obs_paused.png"
cp "$ROOT/assets/icon-active256.png" "$OBS/frontend/forms/images/tray_active.png"
echo "::endgroup::"

echo "::group::Browser engine (CEF, the OBS Project's build, same file their Linux builds use)"
read -r CEF_VERSION CEF_REV CEF_SHA < <(python - "$OBS/CMakePresets.json" <<'PY'
import json, sys
for p in json.load(open(sys.argv[1]))['configurePresets']:
    d = p.get('vendor', {}).get('obsproject.com/obs-studio', {}).get('dependencies', {})
    if 'cef' in d:
        c = d['cef']
        print(c['version'], c['revision']['ubuntu-x86_64'], c['hashes']['ubuntu-x86_64'])
PY
)
CEF_FILE="cef_binary_${CEF_VERSION}_linux_x86_64_v${CEF_REV}.tar.xz"
curl -fsSL -o "$WORK/$CEF_FILE" "https://cdn-fastly.obsproject.com/downloads/$CEF_FILE"
echo "$CEF_SHA  $WORK/$CEF_FILE" | sha256sum -c -
mkdir "$WORK/cef"
tar -xf "$WORK/$CEF_FILE" -C "$WORK/cef" --strip-components=1
# the OBS Project ships the C++ wrapper already built in their file; build it only if it is missing
if [ ! -f "$WORK/cef/build/libcef_dll_wrapper/libcef_dll_wrapper.a" ]; then
  rm -rf "$WORK/cef/build"
  cmake -S "$WORK/cef" -B "$WORK/cef/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 >/dev/null
  cmake --build "$WORK/cef/build" --target libcef_dll_wrapper
fi
echo "::endgroup::"

echo "::group::Configure"
cmake -S "$OBS" -B "$OBS/build" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON \
  -DCMAKE_INSTALL_PREFIX="$PREFIX" -DCMAKE_INSTALL_LIBDIR=lib -DENABLE_RELOCATABLE=ON -DENABLE_PORTABLE_CONFIG=OFF \
  -DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
  -DCMAKE_COMPILE_WARNING_AS_ERROR=OFF -DOBS_COMPILE_DEPRECATION_AS_WARNING=ON \
  -DOBS_VERSION_OVERRIDE="$OBS_TAG" -DFLOPPA_STUDIO_VERSION="$VERSION" \
  -DMbedTLS_DIR=/usr/lib/mbedtls3/cmake/MbedTLS \
  -DENABLE_BROWSER=ON -DCEF_ROOT_DIR="$WORK/cef" -DENABLE_JACK=ON -DENABLE_NEW_MPEGTS_OUTPUT=OFF \
  -DENABLE_WAYLAND=ON -DENABLE_PIPEWIRE=ON -DENABLE_PULSEAUDIO=ON -DENABLE_FREETYPE=ON \
  -DENABLE_AJA=OFF -DENABLE_DECKLINK=OFF -DENABLE_NVENC=OFF -DENABLE_QSV11=OFF -DENABLE_VLC=OFF -DENABLE_VST=OFF \
  -DENABLE_WEBRTC=OFF -DENABLE_SCRIPTING=OFF -DENABLE_VIRTUALCAM=OFF -DENABLE_WHATSNEW=OFF \
  -DENABLE_SERVICE_UPDATES=OFF -DENABLE_COMPAT_UPDATES=OFF
echo "::endgroup::"

echo "::group::Build"
cmake --build "$OBS/build"
DESTDIR="$STAGE" cmake --install "$OBS/build"
ccache -s || true
echo "::endgroup::"

echo "::group::Floppa Native (Rust)"
NATIVE_TARGET=${NATIVE_TARGET:-$WORK/native-target}
cargo test --release --locked --manifest-path "$ROOT/native/floppa-native/Cargo.toml" --target-dir "$NATIVE_TARGET"
cargo build --release --locked --lib --manifest-path "$ROOT/native/floppa-native/Cargo.toml" --target-dir "$NATIVE_TARGET"
MODULES="$STAGE$PREFIX/lib/obs-plugins"
install -Dm755 "$NATIVE_TARGET/release/libfloppa_native.so" "$MODULES/floppa-native.so"
mkdir -p "$MODULES/floppa-native-sounds"
cp "$ROOT"/native/floppa-native/sounds/* "$MODULES/floppa-native-sounds/"
echo "::endgroup::"

echo "::group::Our files"
APP=$STAGE$PREFIX
# nothing of OBS's own menu entry or icons, and no development files
rm -rf "$APP"/share/applications "$APP"/share/metainfo "$APP"/share/icons "$APP"/include "$APP"/lib/cmake "$APP"/lib/pkgconfig
install -Dm755 "$ROOT/linux/floppa-update.sh" "$APP/share/floppa-studio/floppa-update.sh"
# the setup from a Windows drive (import/src/drive.rs)
cargo test --release --locked --manifest-path "$ROOT/import/Cargo.toml" --target-dir "$WORK/import-target"
cargo build --release --locked --manifest-path "$ROOT/import/Cargo.toml" --target-dir "$WORK/import-target"
install -Dm755 "$WORK/import-target/release/floppa-import" "$STAGE/usr/bin/floppa-studio-import-windows"
install -Dm755 "$ROOT/linux/floppa-studio" "$STAGE/usr/bin/floppa-studio"
install -Dm644 "$ROOT/linux/io.github.kianfloppa.FloppaStudio.desktop" "$STAGE/usr/share/applications/io.github.kianfloppa.FloppaStudio.desktop"
install -Dm644 -t "$STAGE/usr/share/applications" "$ROOT/linux/io.github.kianfloppa.FloppaStudio.screens.desktop"
install -Dm644 "$ROOT/assets/icon256.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/io.github.kianfloppa.FloppaStudio.png"
install -Dm644 "$ROOT/LICENSE" "$STAGE/usr/share/licenses/floppa-studio/LICENSE"
CEF_LOCALES=$(find "$APP" -type d -name locales -path '*obs-browser*' -o -type d -name locales -path '*obs-plugins*' | head -1)
[ -n "$CEF_LOCALES" ] && find "$CEF_LOCALES" -name '*.pak' ! -name 'en-US.pak' ! -name 'de.pak' -delete
find "$APP" -type d -name locale -exec find {} -type f -name '*.ini' ! -name 'en-US.ini' ! -name 'de-DE.ini' -delete \;
# smaller download: no debug symbols
find "$STAGE" -type f \( -name '*.so*' -o -perm -u+x \) -exec sh -c 'file -b "$1" | grep -q ELF && strip --strip-unneeded "$1" || true' _ {} \;
find "$APP" -name '*.so*' | sed "s|$STAGE||" | sort
echo "::endgroup::"

echo "::group::Package"
# the packages the program really links to, asked from pacman, so nothing is missing on a fresh system
DEPENDS=$( { find "$STAGE" -type f \( -name '*.so*' -o -perm -u+x \) -print0 |
      LD_LIBRARY_PATH="$APP/lib" xargs -0 ldd 2>/dev/null | awk '/=> \// {print $3}' | grep -v "^$STAGE" | sort -u |
      xargs -r readlink -f | xargs -r pacman -Qqo 2>/dev/null; } | sort -u | grep -vx glibc || true)
MISSING=$(find "$STAGE" -type f \( -name '*.so*' -o -perm -u+x \) -print0 | LD_LIBRARY_PATH="$APP/lib:$APP/lib/obs-plugins" xargs -0 ldd 2>/dev/null | grep 'not found' | sort -u || true)
[ -z "$MISSING" ] || { echo "Libraries not found:"; echo "$MISSING"; echo "(listed for the log)"; }
# runtime extras that are loaded while running, so ldd can't see them
DEPENDS="$DEPENDS bash curl python polkit libnotify libx11 noto-fonts hicolor-icon-theme"
PKG=$WORK/pkg
mkdir -p "$PKG"
PKGVER=${VERSION//-/_}
cat > "$PKG/PKGBUILD" <<PKGEOF
pkgname=floppa-studio
pkgver=$PKGVER
pkgrel=1
pkgdesc="Lean streaming and recording app, built from OBS Studio and Aitum Stream Suite"
arch=(x86_64)
url="https://floppastudio.pages.dev"
license=(GPL-2.0-or-later)
depends=($(echo $DEPENDS | tr ' ' '\n' | sort -u | tr '\n' ' '))
optdepends=('pipewire-pulse: desktop and mic audio'
            'xdg-desktop-portal: screen capture'
            'udisks2: opens the Windows drive for "Copy my setup from Windows"'
            'kdialog: its windows (or zenity)'
            'libva-mesa-driver: AMD hardware encoding'
            'noto-fonts-cjk: Japanese, Korean and Chinese names in chat')
options=(!strip !debug)
package() { cp -a "$STAGE/." "\$pkgdir/"; }
PKGEOF
id builder >/dev/null 2>&1 || useradd -m builder
chown -R builder "$PKG"
su builder -c "cd '$PKG' && PKGEXT=.pkg.tar.zst makepkg -d -f"
cp "$PKG"/floppa-studio-*.pkg.tar.zst "$ROOT/dist/floppa-studio-linux-x86_64.pkg.tar.zst"
cd "$ROOT/dist"
sha256sum floppa-studio-linux-x86_64.pkg.tar.zst | tee floppa-studio-linux-x86_64.pkg.tar.zst.sha256
python - "$VERSION" "$OBS_TAG" "$AITUM_TAG" <<'PY'
import hashlib, json, os, sys
f = 'floppa-studio-linux-x86_64.pkg.tar.zst'
json.dump({'version': sys.argv[1], 'obs': sys.argv[2], 'aitum': sys.argv[3], 'platform': 'linux',
           'sha256': hashlib.sha256(open(f, 'rb').read()).hexdigest(), 'sizeMB': round(os.path.getsize(f) / 1048576, 1)},
          open('build-info-linux.json', 'w'), indent=1)
PY
echo "::endgroup::"
