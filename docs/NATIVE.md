# Native parts in Rust (plan)

Goal (Kian, 2026-12-14): move parts of OBS into Rust where it makes Floppa Studio faster.

## What the logs say (Kian's PC, OBS 33.0.3, 2560x1440 at 60 fps, 2026-12-10 to 12-14)

- OBS's graphics thread needs about 0.7 ms per frame (median) of the 16.7 ms it has; 99% of frames under 2.7 to 4.2 ms.
- Frames lost: about 0.1% to encoding lag, 0.0 to 0.1% to rendering lag, over streams of 10+ hours.
- So rewriting libobs (the core) in Rust would save fractions of a millisecond, take years, and break every plugin.
  **Not planned.**

## Where Rust does pay off: replace browser sources

Every browser source is its own hidden Chromium renderer (RAM, CPU, GPU time, plus the Chromium "GPU process").
Kian's MAIN GAMING scene has five: two StreamElements alert overlays (2560x1440), inStreamly, a third-party chat,
and the FINALS DATA popups. Native sources draw the same things straight with OBS's graphics API.

No chat in Floppa Studio (Kian, 2026-12-14: "the obs doesn't need any chat built in, our StreamChat is way better"):
chat and the chat overlay stay in Floppa StreamChat. Aitum's chat docks are already gone, and Twitch/YouTube chat docks
aren't built.

| Native source | Replaces | Data comes from |
|---|---|---|
| FINALS DATA popups | `127.0.0.1:47392/popups` browser source | the FINALS DATA app's local event stream (same events, window positions) |
| Alerts (0.7.0) | StreamElements alert overlays | Floppa StreamChat (follows, subs, gifts, raids it already receives) |
| StreamChat chat (0.7.3) | ChatIS / chat browser sources | Floppa StreamChat's overlay stream (/events) and pictures (/img) |

## How

1. A Rust `cdylib` OBS module (`floppa-native`), built in the same GitHub Actions job against the libobs of the
   pinned OBS version (`cmake --install --component Development` gives headers and `obs.lib`; bindings with
   `bindgen` for the few libobs functions needed).
2. Sources: `obs_source_info` with `video_tick` (take new events from a background thread) and `video_render`
   (draw). Text is laid out and rasterized in Rust (`cosmic-text` or `fontdue`, with the same fonts the overlays
   use), uploaded into a texture only when a message changes, and drawn with `gs_draw_sprite`. No per-frame work
   while nothing changes.
3. Packaged like Floppa Input Overlay in `plugins/floppa-native/`.
4. Measure before and after on Kian's PC: Task Manager rows for "Floppa Studio" (Chromium subprocesses go away),
   RAM, and OBS's own "render" times in the log.

## Order (checked again 2026-12-16: safest and most useful first)

1. **FINALS DATA popups** as a native source. Safest start: one source, data from one local app, the browser source
   stays usable until it is swapped, so going back is one click. It also proves the whole path (Rust module in the
   cloud build, textures, packaging) on something small.
2. **Alerts** (the two StreamElements overlays at 2560x1440, the heaviest browser sources), once StreamChat has every
   event type the alerts use. Biggest saving, but more work: alert images or animations, sound, queueing.
3. **inStreamly** stays a browser source: it is a third-party ad service whose page decides what it shows.

Not planned, with reasons:

- libobs, the scene compositing, the encoders: already about 0.7 ms per frame; the video encode runs on the AMD
  encoder chip. Rust would change nothing you could see or measure.
- Game capture: never touched (CLAUDE.md: only the official signed hook).
- Chat in Floppa Studio: stays in Floppa StreamChat (Kian, 2026-12-14).

## Safety rules for the Rust module

- A new source type next to the old ones: nothing existing changes, every scene keeps working without it.
- Every call from OBS into Rust is wrapped in `catch_unwind`: a bug ends that source's drawing, never Floppa Studio.
- No work per frame while nothing changes (texture updated only on a new event), no network: data only from apps on
  the same PC.
- Measured on Kian's PC before it replaces a browser source in his scenes (RAM, Chromium processes in Task Manager,
  render time in the log).

## Bigger win that needs no code: the encodes

Kian's setup runs 4 encodes at once (Twitch H.264 1440p, YouTube AV1 1440p, TikTok HEVC, Kick H.264 720p,
docs/PERFORMANCE.md). That is the biggest load in the setup, more than all browser sources. Outputs with the same codec,
resolution and bitrate can share one encoder in Aitum's multistream settings.

## Status (2026-12-16)

`native/floppa-native` (Rust, built by build/build.ps1 into `obs-plugins/64bit/floppa-native.dll`):

- Source **"FINALS DATA pop-ups (native)"** (`floppa_finals_popups`): listens to the FINALS DATA app's
  `127.0.0.1:47392/events` like the /popups page, and draws the toasts (up to 3, every corner, slide in and out, shine,
  icon pop, rank count-up) and the lobby ranks panel (full, compact, minimal; nine positions) with tiny-skia and
  fontdue, in the page's sizes and fonts (fonts/, OFL). Each pop-up is one small texture, drawn again only while it
  animates.
- libobs functions are looked up at load time in obs.dll (src/obs.rs, layouts from OBS 33.0.3's headers), so nothing
  is linked. Every call from OBS goes through catch_unwind.
- Checked: `cargo run --release --example preview` draws the demo pop-ups and panels into preview.png; compared with
  the /popups page in Chrome (sizes within 1 to 2 px; the big number uses tabular digits like the page). The Windows
  DLL links and exports the seven module functions (cross-built with zig).
- Not tested yet inside Floppa Studio. It goes out as a beta first (risky: a new native module).

### Stream alerts (native), 0.7.0-beta.6 (2026-12-16)

Source **"Stream alerts (native)"** (`floppa_stream_alerts`, src/alerts.rs): replaces StreamElements alert browser
sources. Alerts come from Floppa StreamChat 0.5.18+ (`GET http://127.0.0.1:17565/alerts`, server-sent events, one JSON
per alert: kind, platform, color, name, title, text; only the streamer's own channels, i.e. named like the Twitch login;
StreamChat's Settings, OBS overlay has "Send a test alert"). One alert at a time, others wait (up to 50). Card in kianfloppa.pages.dev's style (Kian chose it 2026-12-16): its colors (card #17171b, text #f4f4f6, muted #a6a6b0,
gold #ffcf3f to orange #ff8a3d), dark gradient card with golden border and glow like the site's Patreon card, gold pill label
(NEW SUB, GIFT, RAID, BITS, NEW FOLLOWER, SUPER CHAT, NEW MEMBER), platform tag, name in Sniglet (fonts/, OFL, from the site's
woff2), message in a card2 box with an orange bar, and the site's light sweep once after it appears. Slides in .5 s, stays "Seconds on screen"
(default 6), leaves .4 s. Properties: seconds, size %, position (top, middle, bottom), on/off and an own sound per type (follows, subs,
gifts, raids, bits, Super Chats/members), one sound for all (since 0.7.1 a list: no sound, 9 built-in sounds or an own file; per type also
"Same as every alert"; the built-in ones are files in obs-plugins/64bit/floppa-native-sounds, sounds/CREDITS.md: 5 Android
notification sounds, Apache 2.0, the same as the FINALS DATA app's, and 4 Kenney jingles, CC0; default Rise), own files (MP3/WAV/OGG/FLAC, decoded
with symphonia, at most 30 s, played through the source's own audio in 20 ms pieces, so it is in the mixer), volume.
Preview: `cargo run --example alert_preview -- <dir>`. Kian's StreamElements look can be matched once he sends it.

0.7.1 additions to Stream alerts (native): the settings start with the connection status ("Connected to Floppa StreamChat" or
"not running", from the source's own connection; a "Check the connection again" button updates it) and a "Show a test alert"
button that puts an example alert straight into this source (no StreamChat needed). File fields only show when their list
says "Own file", and a type's sound settings only while that type is on (modified callbacks). Settings from 0.7.0 with a
picked file keep it (a set file without a list value counts as "Own file").

0.7.2: the setup moves out of the source (Kian 2026-12-16: the properties window looked bad, "just the size etc" in the
source, the rest in Floppa Studio's settings with export/import as .txt). native/floppa-native/src/alert_setup.rs keeps
one setup for every alerts source in plugin_config/floppa-native/alerts.json and offers three procs on libobs's global
proc handler: floppa_alerts_get (setup, connected, number of sources, built-in sounds, types, fonts), floppa_alerts_set,
floppa_alerts_test (an example of a kind in every alerts source). Settings, Stream alerts (patches/obs/0028,
frontend/settings/FloppaAlertsPage.cpp) builds its rows from floppa_alerts_get, saves with OK/Apply, Test uses the
page's current values (put back on Cancel), Export/Import write and read "Floppa Studio stream alerts" + JSON as .txt.
The source keeps size and position, status, Check again and Show a test alert; while its window is open it shows a
quiet example card so the preview isn't empty. The first source with 0.7.0/0.7.1 settings brings them over once
(legacy_setup in alerts.rs).

0.7.3: source "StreamChat chat (native)" (`floppa_streamchat_chat`, src/chat.rs), Kian 2026-12-16 ("continue" on the
plan to replace his ChatIS browser source: chatis.is2511.com/v2/?channel=KianFloppa&fade=30&size=3&font=11&shadow=1,
800x600). Reads StreamChat's overlay stream (127.0.0.1:17564/events, the own-look messages; "style" events are ignored)
and gets emotes and badges from StreamChat 0.5.20's /img (only pictures of messages it sent, from its cache, decoded:
"FRM1", w, h, n, durations, RGBA frames, at most 128 px high and 150 frames), so the module stays offline. Look =
StreamChat's overlay page own-look numbers (overlay.css .s1-.s3, ChatIS-like): size, font (Inter 800 from rsms/inter
4.1, Barlow Condensed, Sniglet), shadow (drop-shadow 2px 2px blur, done as a blurred alpha copy on the row's picture),
outline, fade (0.45 s), tags, badges, hide bots, hide !commands, upper case, most messages, width and height (800x600).
Each message: one texture for its text, labels and tag (laid out again when the width or look changes or a waited-for
picture's size arrives); emotes and image badges are shared textures per animation frame drawn on top; a fading
message is drawn into one picture with its pictures and faded in 16 steps (OBS's default effect can't fade alpha).


0.8.0 (branch input-overlay, 2026-12-23): sources "Input overlay (native)" (`floppa_input_overlay`, src/overlay.rs, src/input.rs) and
"Talking picture (native)" (`floppa_talking_picture`, src/talker.rs). The overlay has univrsal's slanted layouts and pictures
built in (overlay/, CREDITS.txt); keys are asked for once per frame (GetAsyncKeyState), wheel and movement come from raw input,
only once a mouse is shown. Drawn again only when something changes. Preview: `cargo run --example overlay_preview -- folder`.
On Linux the overlay draws but reads no keys yet (the plugin does). The talking picture listens to a microphone source through a
weak reference. It ships without a character: Boykisser (the cat in Kian's Shorts) is Mauzymice's character and no permission from
the artist was found (2026-12-23); Kian finds the white Floppa cat "too corny" for this.

0.8.0-beta.2 (2026-12-23): wheel fixed (RI_MOUSE_WHEEL is 0x0400), Add Source search and filter (patches/obs/0029), the talking
picture is called "Talking PNG / PNGTuber (native)". A drawn caracal as built-in character was rejected by Kian; it ships without one.

0.8.0-beta.4 (2026-12-26): source "Banner: sponsor or reminder (native)" (`floppa_banner`, src/banner.rs). Messages, looks and transitions are plain tables at
its top. One picture per message; transitions are put together on the processor (640 x 102 pixels) only while they run. Preview:
`cargo run --example banner_preview -- folder`.

0.9.0 (2027-01-01): source "Music playing now (native)" (`floppa_music`, src/music.rs; what plays: src/songs.rs). Linux asks the players over
D-Bus (MPRIS) and is woken by their signals; Windows reads its own media list every 0.7 s. One thread for all music sources, none without one.
No network: a cover that is only on the internet (Spotify on Linux) is taken from FloppaOS's player if it has it, else a note is drawn.
Sites come from the browser (`xesam:url`, or the site that Chromium writes as the artist). Windows never says the site, so there only the
browser's name, a site's name at the end of the title ("... - Twitch") and words work. youtube.com doesn't mean music.youtube.com.
The bars are decoration, they don't listen to the sound. Nothing is drawn while it is hidden or in a scene nobody sees.
Preview: `cargo run --release --example music_preview -- folder [cover.png]`, `-- --listen` prints what plays.
0.9.1 (2027-01-01): Kian scales the card to about a third in his scene, where the time was unreadable. The card is now 0.27 of its width high
(was 0.235), the time 0.2 of the height (was 0.115), bold and in the title's color. Check changes at 188 pixels width too, not only full size.
0.9.6 (2027-01-02): chat.rs never asked for a picture whose size came with the message (7TV emotes) nor for picture badges, only for those the
layout had to measure. `render` now asks for every picture on screen (`ask`), and a failed one again after 5 s, 10 s ... 5 min.
