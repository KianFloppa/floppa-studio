# Performance notes from Kian's OBS setup (read 2026-12-14)

Read from `%APPDATA%\obs-studio` (settings, scenes, last 3 logs) with stream keys hidden. Nothing was changed.

## Already good

- OBS itself: about 0.7 ms per frame of 16.7 ms, about 0.1% frames lost to encoding lag.
- All video encodes run on the RX 9060 XT's encoder (AMF), not the CPU.

## Worth checking

| What | Seen | Why it matters | Suggestion |
|---|---|---|---|
| Spout output | settings say `auto_start=true` (output "OBS_Spout"), but `ProgramData\obs-studio\plugins\win-spout\bin\64bit` is empty and the logs show the plugin never loads | in OBS, nothing gets the Spout picture right now | Kian needs Spout (2026-12-14): Floppa Studio 0.3.0 brings the official Spout2 plugin 1.15.0 built in |
| 4 encodes at once | Twitch H.264 1440p, YouTube AV1 1440p, TikTok HEVC, Kick H.264 720p | the biggest load in the setup | Aitum outputs can share the main encoder where codec and bitrate fit |
| Twitch output | 2560x1440, capped to 6,000 Kbps by "apply service settings" (encoder set to 10,000) | low bitrate for 1440p60 | worth comparing with 1080p60 for Twitch |
| Browser sources | 5 in MAIN GAMING (2 StreamElements alerts at 2560x1440, inStreamly, chat, FINALS DATA popups) | each is a Chromium renderer | native sources later (docs/NATIVE.md); chat can come from Floppa StreamChat's overlay |
| Streamlabs plugin | `sl-browser` with its own browser for 2 docks | an extra Chromium just for docks | not in Floppa Studio |
| Stream delay | 15 s on every output | turns off dynamic bitrate | fine for stream snipe protection; on Wi-Fi a drop can't be softened |
| Connection | Wi-Fi 6E (MediaTek MT7922); stream of 12-13 Dec dropped when the internet went away | not an OBS issue | a cable for long streams if possible |
| Missing device | "cam 2" fails at every start | a few ms at start | remove the source or plug the camera in |

## Less work behind a game (0.9.2, 2027-01-01)

Found by reading OBS 33.0.3 and Aitum 1.2.6; patches/obs/0038 and patches/aitum/0003.

| What | Before | Now |
|---|---|---|
| Preview of an extra canvas | `obs_canvas_render`: every source drawn again per frame | `obs_render_canvas_texture`: the finished picture |
| Extra canvas without stream or recording | drawn every frame | every frame only while a preview or projector shows it, else every 250 ms (not never: transitions end while they are drawn) |
| Previews in the main window while another program is in front | full FPS | 15 FPS (`obs_display_set_preview`; projectors never) |
| Previews while minimized or in the tray | only the main one stopped | all stop |
| Volume meters while another program is in front | every 16 ms | every 100 ms |

Two mixes with the same view share their picture only when it was drawn in the same frame (`fresh`), so a skipped canvas never
puts an old picture into a stream.

## Input hook and GPU counter (0.9.3, 2027-01-01)

- The input-overlay plugin (1.0.0) called `uiohook::start()` in `obs_module_load`: `SetWindowsHookEx` for keyboard and mouse on a
  time-critical thread, so every mouse report of the PC went through it, plus an SDL thread for controllers. Nobody needed a source for
  that. Removed from floppa.json; floppa-native registers the plugin's source id `input-overlay` (hidden in Add Source) and draws the
  person's own picture and layout file, or the built-in layout of the same name when the files are gone. All 65 presets of the plugin's
  repo load (`cargo run --release --example old_overlay_check -- <presets> <out>`). Controller parts are drawn but don't react.
- The update zip only adds files. What is dropped from the package has to be added to `FloppaRemoveOldFiles` (patches/obs/0039) too.
- avdevice and avfilter were only loaded for `avdevice_register_all` (device inputs in Media Source, like lavfi or gdigrab). srt.dll and
  librist.dll have to stay: avformat links them.
- GPU counter (`\\GPU Engine(*)`, all programs): 1 s in front, 5 s behind another program, none while minimized or in the tray.

## Nothing live (0.9.4, 2027-01-01)

Patch 0040: the main canvas follows the same rule as the extra ones (`skip_idle_canvas`): drawn every frame while an encoder or raw output
uses it, while a preview or projector shows it, or while a plugin has a render callback on it; else every 250 ms. obs-browser sends its
"draw a frame" signal from `Render`, so hardware accelerated browser sources get slower with it. Measured with a counting source in
libobs: nothing live and minimized 60 -> 4 draws a second, behind a game 60 -> 15, live always 60.

0.9.5 (patch 0041, Kian's OK 2027-01-01): "Limit capture framerate" is on by default. Without it the hook copies up to 2 pictures per
stream frame inside the game (120 a second at 60 FPS); with it 1. Only the default in the settings changed, not the hook. FPS gain not
measured yet; if clips look less smooth, set the default back to false. Windows only, so there is no Linux 0.9.5.
