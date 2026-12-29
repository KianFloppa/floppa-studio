#!/usr/bin/env bash
# Cloud test: the installed Floppa Studio in KDE's own window manager. Does it see the screen without a question?
# After smoke-test.sh, or alone (kde-test.yml) with a package from an earlier build. SPDX-License-Identifier: GPL-2.0-or-later
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$ROOT/test-out
H=/home/tester
C=$H/.config/floppa-studio/obs-studio
mkdir -p "$OUT"
pacman -Syu --noconfirm --needed kwin pipewire wireplumber qt6-wayland mesa dbus libcap ttf-dejavu python-pyqt6 >/dev/null
command -v floppa-studio >/dev/null || pacman -U --noconfirm "$ROOT"/dist/floppa-studio-linux-x86_64.pkg.tar.zst
id tester >/dev/null 2>&1 || useradd -m tester
mkdir -p "$C/basic/scenes" "$C/basic/profiles/Untitled" "$C/logs"
printf '[General]\nName=Untitled\n' > "$C/basic/profiles/Untitled/basic.ini"
# the container may not give anybody a higher priority, and with that right in its file KWin would not start at all
setcap -r /usr/bin/kwin_wayland || true
# KDE's own window manager with a pretend screen: is our menu entry enough to see it without a question? (patches/obs/0032)
python - "$C/basic/scenes/Screen.json" <<'PY'
import json, sys
s = {'name': 'My screen', 'id': 'pipewire-screen-capture-source', 'versioned_id': 'pipewire-screen-capture-source', 'settings': {}}
# a game source picked in the system's window by an older version, and a window that doesn't tell what it was
g = {'name': 'Game Capture', 'id': 'pipewire-screen-capture-source', 'versioned_id': 'pipewire-screen-capture-source', 'settings': {'RestoreToken': 'old', 'FloppaScreen': 'portal'}}
w = {'name': 'Something', 'id': 'pipewire-window-capture-source', 'versioned_id': 'pipewire-window-capture-source', 'settings': {'RestoreToken': 'old'}}
scene = {'name': 'Scene', 'id': 'scene', 'versioned_id': 'scene', 'settings': {'items': [{'name': 'My screen', 'id': 1, 'visible': True, 'pos': {'x': 0, 'y': 0}}, {'name': 'Game Capture', 'id': 2, 'visible': True, 'pos': {'x': 0, 'y': 0}}, {'name': 'Something', 'id': 3, 'visible': True, 'pos': {'x': 0, 'y': 0}}], 'id_counter': 3}}
json.dump({'name': 'Screen', 'current_scene': 'Scene', 'current_program_scene': 'Scene', 'scene_order': [{'name': 'Scene'}], 'sources': [s, g, w, scene]}, open(sys.argv[1], 'w'))
PY
# the question at the first start (patches/obs/0037) would wait for an answer
printf '[General]\nPre31Migrated=true\nEnableAutoUpdates=false\n' > "$C/global.ini"
printf '[General]\nFirstRun=true\nEnableAutoUpdates=false\n[Basic]\nProfile=Untitled\nProfileDir=Untitled\nSceneCollection=Screen\nSceneCollectionFile=Screen\n' > "$C/user.ini"
rm -f "$C"/logs/*.txt; chown -R tester "$H"
cat > /tmp/kde.sh <<'RUN'
export XDG_RUNTIME_DIR=$(mktemp -d) LIBGL_ALWAYS_SOFTWARE=1 XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland QT_QPA_PLATFORM=wayland
pipewire & sleep 1; wireplumber & sleep 1
printf '#!/bin/sh\n/opt/floppa-studio/bin/obs > /tmp/kde-app.txt 2>&1 & app=$!\npython /tmp/kde-window.py org.example.Browser Private 900 700 24 &\nsleep 10; python /tmp/kde-window.py steam_app_1 "Epic Games Launcher" 900 700 12 & sleep 1\npython /tmp/kde-window.py steam_app_1 "My Game" 1000 600 7 full & sleep 14; kill $app; sleep 3; kill -9 $app\n' > /tmp/kde-in.sh; chmod +x /tmp/kde-in.sh
cd /opt/floppa-studio/bin; [ -e /dev/dri/card0 ] || [ -e /dev/dri/renderD128 ] && export KWIN_COMPOSE=O2
QT_QPA_PLATFORM= timeout -k 5 60 /usr/bin/kwin_wayland --virtual --width 1280 --height 720 --no-lockscreen --no-global-shortcuts --exit-with-session /tmp/kde-in.sh
kill $(jobs -p)
RUN
install -m644 "$ROOT/linux/kde-window.py" /tmp/kde-window.py
su tester -c "cd ~ && dbus-run-session bash /tmp/kde.sh" > "$OUT/kde.txt" 2>&1 || true
cp "$C"/logs/*.txt "$OUT"/kde-log.txt || true
echo "----- KDE"; tail -15 "$OUT/kde.txt"; grep -i "kwin\|pipewire" "$OUT/kde-log.txt" | head -40
ls -l /dev/dri 2>/dev/null || true
grep -q "KDE shows 1 screen(s) and [0-9]* window(s) without asking" "$OUT/kde-log.txt" || { echo "FAIL: KDE doesn't let us see the screens"; exit 1; }
grep -q "'Game Capture' shows: game" "$OUT/kde-log.txt" || { echo "FAIL: an old game source doesn't become the game"; exit 1; }
[ "$(grep -c "\[kwin\] Window of 'steam_app_1', 1280x720" "$OUT/kde-log.txt")" -ge 1 ] || { echo "FAIL: the game's window isn't found"; exit 1; }
! grep -q "Window of 'org.example" "$OUT/kde-log.txt" || { echo "FAIL: another window is shown"; exit 1; }
! grep -q "asking for monitor\|Screencast session created\|Asking for" "$OUT/kde-log.txt" || { echo "FAIL: the system's window was asked"; exit 1; }
