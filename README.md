# Floppa Studio

**Download and info: https://floppastudio.pages.dev**

A lean streaming and recording app for Windows 10/11, built from [OBS Studio](https://github.com/obsproject/obs-studio)
with [Aitum Stream Suite](https://github.com/Aitum/obs-aitum-stream-suite) built in (multistream to several platforms
at once and a vertical canvas, for example for TikTok or Instagram). Parts that can't work on a gaming PC are left
out, and it sends no data about you.

Floppa Studio is not made by or connected with the OBS Project or Aitum. Both projects are GPL-2.0, and so is this one.

## What is different from OBS Studio

| | OBS Studio | Floppa Studio |
|---|---|---|
| Multistream + vertical canvas | plugin to install | built in (Aitum Stream Suite) |
| Settings folder | `%APPDATA%\obs-studio` | `config` folder next to the app (portable), so it never touches an OBS install |
| Game capture hook | official, signed | **the same official, signed files** (see below) |
| AJA, DeckLink cards | yes | taken out |
| NVIDIA NVENC, NVIDIA effects, Intel QuickSync | yes | taken out (AMD encoders and x264 stay) |
| CoreAudio AAC (a Mac encoder) | yes | taken out (FFmpeg AAC stays) |
| VLC video source, VST audio plugins, WebRTC/WHIP output | yes | taken out |
| Lua/Python scripts | yes | taken out |
| Virtual camera | yes | taken out |
| What's New window, OBS updater, crash and log upload to OBS | yes | taken out (updates come from floppastudio.pages.dev: once per start the app reads the newest version number there, sends nothing, and says when a new version is out) |
| Service list and capture compatibility downloads from OBS servers | yes | taken out (each release brings the current lists) |
| Aitum: version check to api.aitum.tv (sent the install ID, showed partner ads) | yes | taken out |
| Aitum: online docks (chat, activity, info, portal, overlays from chat.aitumsuite.tv) | yes | taken out, each was a hidden Chromium page |
| Twitch/YouTube account login | yes | not included (needs the OBS Project's private app keys); stream keys work as usual |
| Input overlay (keys, mouse, controller on stream) | plugin to install | built in ([Floppa Input Overlay](https://github.com/KianFloppa/floppa-input-overlay)) |
| Spout2 output (share the picture with other apps) | plugin to install | built in (official [Off World Live plugin](https://github.com/Off-World-Live/obs-spout2-plugin), signed by them) |
| Program name, texts, icon | OBS | `FloppaStudio.exe`, Floppa Studio texts in English, own icon |
| Compiler settings | RelWithDebInfo | Release: full inlining, whole-program optimization (/GL, /LTCG), /OPT:REF,ICF |
| Aitum mode tabs and toolbar | emoji icons, donate heart | plain text tabs, no emoji |

Kept: game, window and display capture, cameras, audio, images, text, browser sources, all filters, AMD H.264,
HEVC and AV1 encoders, x264, recording, replay buffer, Aitum multistream and vertical canvas, obs-websocket.

## Game capture and anti-cheat

Game capture works by loading a small "hook" file into the game. Anti-cheats (Easy Anti-Cheat, Vanguard, BattlEye and
others) only allow the hook files signed by the OBS Project. A hook built by anyone else would be blocked or flagged.

So Floppa Studio **never uses its own hook**: the build downloads the official OBS release of the same version,
checks its SHA-256 against `floppa.json`, checks the signatures, and copies the official hook files in
(`graphics-hook32/64.dll`, `inject-helper32/64.exe`, `get-graphics-offsets32/64.exe`, `obs-vulkan32/64.json`).
The game capture code is not changed. The list of copied files with their hashes and signatures is in `README.txt`
inside the download.

## Install

1. Download `FloppaStudio-windows-x64.zip` from the website or the latest release.
2. Unzip it to a folder of your choice, for example `C:\Users\<you>\FloppaStudio`.
3. Start `FloppaStudio.exe` in the main folder.

Easier: `floppa_studio.bat` from the website installs and updates Floppa Studio in `Documents\FloppaStudio`,
checks the download's SHA-256, can copy your OBS setup over and makes a desktop shortcut.

Settings, scenes and logs stay in `config\obs-studio` inside that folder. Your normal OBS install stays as it is,
so both can be used side by side.

To bring your OBS setup over: in OBS use Profile > Export and Scene Collection > Export, then in Floppa Studio
Profile > Import and Scene Collection > Import. Stream keys are part of the profile; keep the exported files private.

## Share a setup with friends

Tools > "Share my setup..." writes one file with your scenes, layout, filters, pictures, sounds and quality settings. Tools > "Use a
friend's setup..." adds it as a new scene collection and a new profile. Stream keys, logins, passwords, addresses of web sources that can
carry a login, and the names of screens, windows, microphones and cameras are never in the file (`import/src/share.rs`).

## Instagram Live and other changing stream keys

The vertical canvas of Aitum Stream Suite can stream to Instagram Live (720x1280, 30 fps, 2,250-6,000 Kbps).
Instagram gives a new key every time, so Floppa Studio adds a remote request to Aitum's obs-websocket vendor
`aitum-stream-suite`:

- `set_output_target` with `{"output": "<output name>", "server": "rtmps://...", "key": "...", "start": true}` sets the
  server and/or key of a stream output that isn't live (and saves it in the profile); with `"start": true` it starts the
  output right away, without the "are you sure" dialog,
- `stop_output` with `{"output": "<output name>"}` stops it.

Floppa StreamChat's Instagram Live page uses this: paste the URL and key from Live Producer, press Go live.
End the live in Instagram first, then stop the output.

## How it is built

Everything is built on GitHub Actions (`.github/workflows/build.yml`, started by hand):

- `floppa.json`: the exact OBS Studio and Aitum Stream Suite versions, and the SHA-256 of the official OBS zip.
- `patches/obs/`, `patches/aitum/`: every change to their source code, as patch files.
- `build/build.ps1`: gets both sources from their official GitHub repos at those versions, applies the patches,
  builds with the switched-off parts listed in the script, puts in the official signed hook, and packs the zip.

A new OBS or Aitum version: change `floppa.json` (tag and official zip hash), check that the patches still apply,
run the build, test, then release.

## Releases

Every release is approved by Kian. The build runs with "release" ticked and needs `notes/<version>.md`.

## License

GPL-2.0, see `LICENSE`. OBS Studio is by the OBS Project and contributors, Aitum Stream Suite by Aitum.
"OBS" and the OBS logo are trademarks of the OBS Project; Floppa Studio does not use them for its name or branding.
