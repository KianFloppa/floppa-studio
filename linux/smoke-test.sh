#!/usr/bin/env bash
# Cloud test (build.yml, fresh archlinux container): installs the package, starts Floppa Studio on a virtual X screen
# with one of each of our sources, holds W and D, and keeps screenshots and the log in test-out/.
# It does not test real hardware: no AMD encoder, no PipeWire screen capture, no /dev/input.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$ROOT/test-out
mkdir -p "$OUT"
pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xauth mesa imagemagick xdotool openbox dbus python-websockets ttf-dejavu noto-fonts >/dev/null
pacman -U --noconfirm "$ROOT"/dist/floppa-studio-linux-x86_64.pkg.tar.zst
useradd -m tester
H=/home/tester
C=$H/.config/floppa-studio/obs-studio
mkdir -p "$C/basic/scenes" "$C/basic/profiles/Untitled"
# the question at the first start (patches/obs/0037) would wait for an answer
printf '[General]\nPre31Migrated=true\nEnableAutoUpdates=false\n' > "$C/global.ini"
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
        src('OldKeys', 'input-overlay', {'io.overlay_image': 'C:/overlays/wasd.png', 'io.layout_file': 'C:/overlays/wasd-minimal.json'}),
        src('Web', 'browser_source', {'url': 'data:text/html,<body style="margin:0;background:red;color:white;font-size:90px">BROWSER WORKS</body>', 'width': 600, 'height': 300})]
places = [(20, 640), (900, 700), (20, 20), (900, 20), (20, 140), (1250, 20), (20, 300)]
items = [{'name': s['name'], 'id': i + 1, 'visible': True, 'pos': {'x': p[0], 'y': p[1]}} for i, (s, p) in enumerate(zip(ours, places))]
scene = src('Scene', 'scene', {'items': items, 'id_counter': len(items)})
json.dump({'name': 'Test', 'current_scene': 'Scene', 'current_program_scene': 'Scene', 'scene_order': [{'name': 'Scene'}],
           'sources': ours + [scene]}, open(sys.argv[1], 'w'))
PY
# StreamChat was started here before: the link file for it has to come (patches/obs-websocket/0002)
mkdir -p "$H/.local/share/FloppaStreamChat"
# and the setup came from Windows, where the link was made once and the server is off now: it has to come on here by itself
mkdir -p "$C/plugin_config/obs-websocket"
echo '{"first_load":false,"server_enabled":false,"auth_required":true,"server_password":"from-windows","server_port":4455,"floppa_link_done":true}' > "$C/plugin_config/obs-websocket/config.json"
# says hello like StreamChat does (its src/obsws.rs and src/studio.rs)
cat > /tmp/hello.py <<'PY'
import base64, hashlib, json, os
from websockets.sync.client import connect
link = json.load(open(os.path.expanduser('~/.config/FloppaStudio/streamchat-link.json')))
b = lambda t: base64.b64encode(hashlib.sha256(t.encode()).digest()).decode()
with connect(link['address']) as ws:
    a = json.loads(ws.recv())['d'].get('authentication')
    d = {'rpcVersion': 1, 'eventSubscriptions': 0}
    if a: d['authentication'] = b(b(link['password'] + a['salt']) + a['challenge'])
    ws.send(json.dumps({'op': 1, 'd': d})); ws.recv()
    ws.send(json.dumps({'op': 6, 'd': {'requestType': 'CallVendorRequest', 'requestId': '1', 'requestData': {'vendorName': 'aitum-stream-suite', 'requestType': 'streamchat_hello', 'requestData': {}}}}))
    print(json.dumps(json.loads(ws.recv())['d']))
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
python /tmp/hello.py > "$1/hello.txt" 2>&1 || true
sleep 4
import -window root "$1/idle.png"
stat -c "%a %n" ~/.config/FloppaStudio/streamchat-link.json > "$1/link.txt" 2>&1 || true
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
mkdir -p /tmp/shots /tmp/shots-sw /tmp/shots-win /tmp/shots-friend && chown tester /tmp/shots /tmp/shots-sw /tmp/shots-win /tmp/shots-friend /tmp/run.sh
su tester -c "cd ~ && dbus-run-session bash /tmp/run.sh /tmp/shots" || true
cp /tmp/shots/* "$OUT"/ || true
grep "^600 " "$OUT/link.txt" || { cat "$OUT/link.txt"; echo "FAIL: no link file for Floppa StreamChat, or others can read it"; exit 1; }
grep -q '"success": true' "$OUT/hello.txt" || { cat "$OUT/hello.txt"; echo "FAIL: Floppa StreamChat can't connect"; exit 1; }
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
# the setup in one file for a friend, and used again next to the own one: the app must start with it
su tester -c "floppa-studio-import-windows --share /tmp/a.floppasetup --floppa $C" | tee "$OUT/share.txt"
python3 - <<'P'
import json
d = json.load(open("/tmp/a.floppasetup")); t = json.dumps({k: v for k, v in d.items() if k != "files"})
assert d["scenes"]["sources"] and "stream_key\": \"\"" in t.replace("'", '"') or '"stream_key"' not in t, t[:2000]
assert "/home/" not in t and "C:\\" not in t
P
su tester -c "floppa-studio-import-windows --use /tmp/a.floppasetup --floppa $C" | tee -a "$OUT/share.txt"
rm -f "$C"/logs/*.txt
su tester -c "cd ~ && dbus-run-session bash /tmp/run.sh /tmp/shots-friend" || true
cp /tmp/shots-friend/idle.png "$OUT"/from-friend.png || true
cp "$C"/logs/*.txt "$OUT"/from-friend-log.txt
grep -q "^SceneCollection=.*(friend)" "$C/user.ini" && grep -q "Switched to scene 'Scene'" "$OUT/from-friend-log.txt" || { echo "NOT LOADED: the setup of a friend"; cat "$C/user.ini"; tail -80 "$OUT/from-friend-log.txt"; exit 1; }

bash "$ROOT/linux/kde-test.sh"
