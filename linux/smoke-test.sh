#!/usr/bin/env bash
# Cloud test (build.yml, fresh archlinux container): installs the package, starts Floppa Studio on a virtual X screen
# with one of each of our sources, holds W and D, and keeps screenshots and the log in test-out/.
# It does not test real hardware: no AMD encoder, no PipeWire screen capture, no /dev/input.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$ROOT/test-out
mkdir -p "$OUT"
pacman -Syu --noconfirm --needed kwin pipewire wireplumber qt6-wayland xorg-server-xvfb xorg-xauth mesa imagemagick xdotool openbox dbus ttf-dejavu noto-fonts >/dev/null
pacman -U --noconfirm "$ROOT"/dist/floppa-studio-linux-x86_64.pkg.tar.zst
useradd -m tester
H=/home/tester
C=$H/.config/floppa-studio/obs-studio
mkdir -p "$C/basic/scenes" "$C/basic/profiles/Untitled"
printf '[General]\nFirstRun=true\nEnableAutoUpdates=false\n[Basic]\nProfile=Untitled\nProfileDir=Untitled\nSceneCollection=Test\nSceneCollectionFile=Test\n[BasicWindow]\ngeometry=\n' > "$C/user.ini"
printf '[General]\nName=Untitled\n' > "$C/basic/profiles/Untitled/basic.ini"
python - "$C/basic/scenes/Test.json" <<'PY'
import json, sys
def src(name, kind, settings=None):
    return {'name': name, 'id': kind, 'versioned_id': kind, 'settings': settings or {}}
ours = [src('Keys', 'floppa_input_overlay', {'mouse': 1}), src('Talking', 'floppa_talking_picture'),
        src('Chat', 'floppa_streamchat_chat'), src('Alerts', 'floppa_stream_alerts'),
        {'name': 'Text', 'id': 'text_ft2_source', 'versioned_id': 'text_ft2_source_v2',
         'settings': {'text': 'FLOPPA TEXT', 'font': {'face': 'DejaVu Sans', 'size': 96, 'style': 'Bold', 'flags': 1}}},
        src('Web', 'browser_source', {'url': 'data:text/html,<body style="margin:0;background:red;color:white;font-size:90px">BROWSER WORKS</body>', 'width': 600, 'height': 300})]
places = [(20, 640), (900, 700), (20, 20), (900, 20), (20, 140), (20, 300)]
items = [{'name': s['name'], 'id': i + 1, 'visible': True, 'pos': {'x': p[0], 'y': p[1]}} for i, (s, p) in enumerate(zip(ours, places))]
scene = src('Scene', 'scene', {'items': items, 'id_counter': len(items)})
json.dump({'name': 'Test', 'current_scene': 'Scene', 'current_program_scene': 'Scene', 'scene_order': [{'name': 'Scene'}],
           'sources': ours + [scene]}, open(sys.argv[1], 'w'))
PY
chown -R tester "$H"
cat > /tmp/run.sh <<'RUN'
export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 XDG_SESSION_TYPE=x11 QT_QPA_PLATFORM=xcb
Xvfb :99 -screen 0 1920x1080x24 >/dev/null 2>&1 &
XVFB=$!
sleep 2
openbox >/dev/null 2>&1 &
WM=$!
floppa-studio > "$1/stdout.txt" 2>&1 &
APP=$!
sleep 30
W=$(xdotool search --name "Floppa Studio" | head -1 || true)
[ -n "$W" ] && xdotool windowsize "$W" 1920 1080 windowmove "$W" 0 0
sleep 3
import -window root "$1/idle.png"
xdotool keydown w keydown d
sleep 2
import -window root "$1/keys-held.png"
xdotool keyup w keyup d
kill -0 $APP && echo "still running after 35 s" > "$1/alive.txt"
kill $APP; sleep 5; kill -9 $APP 2>/dev/null || true
kill $WM $XVFB
RUN
# a setup from a (pretend) Windows drive goes in, and the real app loads it at the end of this test
W=/tmp/win/Users/Tester/AppData/Local/Programs/FloppaStudio/config/obs-studio
mkdir -p "$W/basic/scenes" "$W/basic/profiles/P"
cp "$C/basic/scenes/Test.json" "$W/basic/scenes/FromWindows.json"
sed -i 's/"name": "Test"/"name": "FromWindows"/; s/"text_ft2_source_v2"/"text_gdiplus_v3"/; s/"text_ft2_source"/"text_gdiplus"/' "$W/basic/scenes/FromWindows.json"
printf '[General]\nName=P\n[AdvOut]\nRecFilePath=C:\\\\Users\\\\Tester\\\\Videos\n' > "$W/basic/profiles/P/basic.ini"
printf '[Basic]\nProfile=P\nProfileDir=P\nSceneCollection=FromWindows\nSceneCollectionFile=FromWindows\n' > "$W/user.ini"
mkdir -p /tmp/shots /tmp/shots-sw /tmp/shots-win && chown tester /tmp/shots /tmp/shots-sw /tmp/shots-win /tmp/run.sh
su tester -c "cd ~ && dbus-run-session bash /tmp/run.sh /tmp/shots" || true
cp /tmp/shots/* "$OUT"/ || true
cp "$C"/logs/*.txt "$OUT"/app-log.txt || true
# second run with browser hardware acceleration off (a setting in global.ini)
python - "$C/global.ini" <<'PY'
import configparser, sys
c = configparser.ConfigParser(interpolation=None, strict=False)
c.optionxform = str
c.read(sys.argv[1], encoding='utf-8-sig')
if not c.has_section('General'):
    c.add_section('General')
c.set('General', 'BrowserHWAccel', 'false')
with open(sys.argv[1], 'w', encoding='utf-8') as f:
    c.write(f, space_around_delimiters=False)
PY
chown -R tester "$H"
su tester -c "cd ~ && dbus-run-session bash /tmp/run.sh /tmp/shots-sw" || true
cp /tmp/shots-sw/idle.png "$OUT"/idle-no-hwaccel.png || true
echo "----- app log"; cat "$OUT"/app-log.txt || cat "$OUT"/stdout.txt
echo "----- output"; tail -40 "$OUT"/stdout.txt || true
test -f "$OUT/alive.txt"
# the built-in parts that must be there
for m in aitum-stream-suite obs-browser floppa-native linux-pipewire linux-pulseaudio; do
  grep -q "    $m.so" "$OUT/app-log.txt" || { echo "NOT LOADED: $m"; exit 1; }
done
# the browser source (a red page) must be on screen with hardware acceleration off
RED=$(magick "$OUT/idle-no-hwaccel.png" -fill black +opaque '#ff0000' -fill white -opaque '#ff0000' -format '%[fx:int(mean*w*h)]' info:)
echo "red pixels of the browser source: $RED"
test "$RED" -gt 5000
# the setup from Windows
su tester -c "floppa-studio-import-windows $W" | tee "$OUT/import.txt"
rm -f "$C"/logs/*.txt
su tester -c "cd ~ && dbus-run-session bash /tmp/run.sh /tmp/shots-win" || true
cp /tmp/shots-win/idle.png "$OUT"/from-windows.png || true
cp "$C"/logs/*.txt "$OUT"/from-windows-log.txt
grep -q "Switched to scene 'Scene'" "$OUT/from-windows-log.txt" && grep -q "text_ft2_source" "$OUT/from-windows-log.txt" || { echo "NOT LOADED: the setup from Windows"; exit 1; }
! grep -q 'C:' "$C/basic/profiles/P/basic.ini"
ls -d "$H"/.config/floppa-studio/obs-studio.backup-*

# KDE's own window manager with a pretend screen: is our menu entry enough to see it without a question? (patches/obs/0032)
python - "$C/basic/scenes/Screen.json" <<'PY'
import json, sys
s = {'name': 'My screen', 'id': 'pipewire-screen-capture-source', 'versioned_id': 'pipewire-screen-capture-source', 'settings': {}}
scene = {'name': 'Scene', 'id': 'scene', 'versioned_id': 'scene', 'settings': {'items': [{'name': 'My screen', 'id': 1, 'visible': True, 'pos': {'x': 0, 'y': 0}}], 'id_counter': 1}}
json.dump({'name': 'Screen', 'current_scene': 'Scene', 'current_program_scene': 'Scene', 'scene_order': [{'name': 'Scene'}], 'sources': [s, scene]}, open(sys.argv[1], 'w'))
PY
printf '[General]\nFirstRun=true\nEnableAutoUpdates=false\n[Basic]\nProfile=Untitled\nProfileDir=Untitled\nSceneCollection=Screen\nSceneCollectionFile=Screen\n' > "$C/user.ini"
rm -f "$C"/logs/*.txt; chown -R tester "$H"
cat > /tmp/kde.sh <<'RUN'
export XDG_RUNTIME_DIR=$(mktemp -d) LIBGL_ALWAYS_SOFTWARE=1 XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland QT_QPA_PLATFORM=wayland
pipewire & sleep 1; wireplumber & sleep 1
printf '#!/bin/sh\n/opt/floppa-studio/bin/obs > /tmp/kde-app.txt 2>&1 &\nsleep 25; kill $!; sleep 3; kill -9 $!\n' > /tmp/kde-in.sh; chmod +x /tmp/kde-in.sh
cd /opt/floppa-studio/bin; QT_QPA_PLATFORM= timeout -k 5 60 kwin_wayland --virtual --width 1280 --height 720 --no-lockscreen --no-global-shortcuts --exit-with-session /tmp/kde-in.sh
kill $(jobs -p)
RUN
su tester -c "cd ~ && dbus-run-session bash /tmp/kde.sh" > "$OUT/kde.txt" 2>&1 || true
cp "$C"/logs/*.txt "$OUT"/kde-log.txt || true
echo "----- KDE"; tail -15 "$OUT/kde.txt"; grep -i "kwin\|pipewire" "$OUT/kde-log.txt" | head -30
grep -q "KDE shows 1 screen(s) without asking" "$OUT/kde-log.txt" || { echo "FAIL: KDE doesn't let us see the screens"; exit 1; }
