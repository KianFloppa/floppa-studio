# Floppa Studio status (handoff, 2026-12-23)

**Test version out: 0.9.7-beta.1** (2027-01-02, branch `live-delay`, Windows Build run 53227333354, Linux run 53229365863): stream delay that can be
changed while live, docs/DELAY.md on that branch. Waits for Kian's short test stream: AMD encoder, Twitch, multistream. When he says it works:
merge the branch, version 0.9.7, stable. The log line "delay card ready" means the card works with his encoder. Newest stable: 0.9.6.

**Beta running: 0.8.0-beta.2** (2026-12-23, branch `input-overlay`, Build run 51374306076; Kian OK'd the beta): sources "Input overlay
(native)" and "Talking picture (native)", docs/NATIVE.md on that branch. Not tried in the real app before release. When Kian says both
work: merge the branch, version 0.8.0, stable. Stable is still 0.7.5; the lines below are from before the beta.

No beta right now (Kian 2026-12-16: "stop making betas for now"; Help, Get beta versions says "No beta available right now", patches/obs/0027). Newest release: **0.7.5 Stable** (2026-12-16): alert cards show the platform icon (StreamChat 0.5.22 "icon"), text as fallback; first build on the Node 24 actions (worked). Before: **0.7.4** (2026-12-16): native chat shows platform icons (StreamChat 0.5.21 tagIcon), text tags as fallback. Before: **0.7.3** (2026-12-16): native source "StreamChat chat (native)" (chat.rs) replacing ChatIS, fed by StreamChat 0.5.20+ (/events, /img). Before: **0.7.2** (2026-12-16): Settings, Stream alerts page (patches/obs/0028) with the shared alerts setup, export/import as .txt; the source keeps size and position and previews an example while its settings are open. Before: **0.7.1** (2026-12-16): Stream alerts source shows its connection, test button, 9 built-in sounds (Android notification sounds from the FINALS DATA app, Kenney jingles; obs-plugins/64bit/floppa-native-sounds); Instagram FPS list shows 30 (recommended for Instagram) when none was chosen. Before: **0.7.0** (2026-12-16): Floppa Native in stable (sources "Stream alerts (native)" fed by Floppa StreamChat 0.5.18+ with name font Inter/Sniglet/Barlow Condensed, and "FINALS DATA pop-ups (native)"), plus patch 0027. Before: **0.6.16** (2026-12-16): Instagram output 30 fps by default (frame_rate_divisor 2 when never chosen and the canvas runs at 50+ fps; Kian's live at 60 froze or went gray on Android). Before: **0.6.15**: main stream encoder lists only CBR/HQCBR (patches/obs/0026). Before: **0.6.14**: stream outputs list only CBR/HQCBR, Instagram only CBR (Aitum config dialog). Before: **0.6.13**: Instagram outputs forced to CBR (AMF HQCBR has no filler data: bitrate fell to ~240 kbps on calm pictures; Instagram showed gray/frozen video and dropped the connection). Before: **0.6.12**: no automatic size for the Instagram output (Kian: works with the Instagram canvas scaled to 1920x1080; unscaled 1080x1920 was gray on Instagram). Before: **0.6.11**: Instagram output scaled to 720x1280 (1080x1920 connected but Instagram showed gray, Kian 2026-12-16; to confirm), yellow start button while the delay fills / while ending ("stopping" signal). Before: **0.6.10**: Instagram output start switches an empty Instagram canvas to "Instagram (turned)" through the canvas panel (the panel owns channel 0; Kian's live had the empty "Scene" active), turns off 16:9 scaling on that canvas, caps audio at 256 (sets 160). Before: **0.6.9**: live status dot on outputs (green = server takes the stream, bytes flowing; floppa_set_live_status in the Aitum patch) and tidier output rows. Before: **0.6.8**: Instagram output really moves to the Instagram canvas (video_encoders[] canvas and 16:9 scaling, Aitum patch; Kian's IG live showed the cropped middle 2026-12-16). Before: **0.6.7**: updater ends leftover processes of the install folder after 10 s (Kian's 0.6.6 update hung while StreamChat was open, likely a browser-source helper), never an open main window. Before: **0.6.6** (2026-12-16; 0.6.0 to 0.6.5 the same morning). 0.6.6: AMD Keyframe Interval 2 s, best preset (steps down by itself), H.264 High, Pre-Analysis off; the four fields only with expert options (patches/obs/0025). 0.6.5: Max B-frames field gone (2 up to 1080p60, 0 above or with 10-bit, OBS's own rule), AMF/FFmpeg Options hidden unless Settings > Advanced "Show expert encoder options" is on (patches/obs/0023), bold tray and projector menus (0024). 0.6.4: "up to date" and "couldn't check" as the corner overlay everywhere, the update window keeps (patches/obs/0022). 0.6.3: tray Check For Updates answers with a corner overlay and sound, no focus (patches/obs/0021). Kian uninstalled his old OBS on 2026-12-16
and streams with Floppa Studio only; game capture in THE FINALS works.

## How releases work now
- Stable: every finished, successful cloud build is published right away (Kian, 2026-12-16).
- Risky or test changes: version like `0.6.0-beta.1` -> GitHub pre-release + `updates/beta.json`; only apps with
  Help, "Get beta versions" get it. Never stable without Kian's OK.
- Steps: raise `version` in floppa.json as its own commit and check it on origin/main; notes/<version>.md and a
  changelog.json entry; Build (Actions page, Run workflow); Release with the Build run id; download the 4 assets,
  write build-info.json (sha256, sizes, base from base.txt in the zip), `tools/write_release_json.py`,
  `tools/build_site.py`, seo/csp checks, commit "Release X", push. Cloudflare deploys `updates/`.
- Lesson: a commit without the version bump once overwrote 0.5.7's files (fixed by re-releasing Build #60). Collect
  changes and start one build instead of cancelling builds for every new request.
- Patches: patches/obs/0001-0016, patches/obs-websocket/0001, patches/aitum/0001 (one combined patch, regenerated
  with `git diff --cached --binary` against Aitum 1.2.6).

## Done in 0.6.x
0.6.0: Color Format lists cut to NV12 + P010 (Kian approved each of I420, I444, I010, P216, P416, BGRA; settings that
use one keep it), P010 greyed out for H.264 outputs, HQCBR (recommended), platform bitrate note under Bitrate on
multistream outputs (Twitch 6,000 / Kick 8,000 / YouTube AV1 12,000-24,000 / Instagram 2,250-6,000, checked
2026-12-16). 0.6.1: tray menu with Check For Updates, no Virtual Camera entry, Replay Buffer entry only while the
replay buffer is on; faster cloud builds (version define only on 3 files, patches/obs/0019; Rust import tool cached).
0.6.2: multistream output FPS list = canvas rate, 30 (and 60 where the canvas allows) and Custom (only whole divisors
of the canvas rate are possible in libobs); Color Space cut to Rec. 709 (Kian approved cutting sRGB, 601, 2100 PQ/HLG)
in Settings > Advanced and on outputs; "(recommended)" on NV12, Rec. 709 and Full (Kian chose Full over Limited
after hearing Limited is the usual advice; defaults were not changed). Site: new /questions/ page (Stream Deck,
remote control apps, OBS import, StreamChat), in the top menu; add new "does it work with X" answers there (QA in
tools/build_site.py), not on the home page.
Build time before: about 7.5 min with an unchanged frontend, 10 min when much changed; the first build after 0019
still recompiles the frontend once.

## Done in 0.5.x (see notes/ for details)
Multistream inside Settings, OLED default, never-ending reconnect, 100 GB disk warning, own About/Release notes,
upload and dropped frames per platform, stereo only, AMD default with HQCBR, VBR/VBR_LAT removed, Lanczos only,
Instagram (own 9:16 canvas, turned/middle View button + hotkeys, persistent key texts, own icon), per-platform
encoder lists and automatic encoder settings (TikTok HEVC, YouTube AV1, Kick 8000), stream delay in the bottom bar,
GPU/RAM in the bottom bar, removed: scene switcher, captions, FreeType text, Luma Wipe, Studio Mode hotkeys;
WebSocket this-PC-only by default; StreamChat item (bottom bar, Tools, Help); beta channel.

## Open
1. Kian to confirm "StreamChat: connected" in the bottom bar (StreamChat 0.5.5+ connects by itself, docs/STREAMCHAT.md).
2. Native sources are all in stable (0.7.0-0.7.5): FINALS DATA pop-ups, Stream alerts (Settings, Stream alerts page),
   StreamChat chat. Kian swaps his browser sources himself: the FINALS DATA "Browser" source, the two StreamElements
   alerts (keep one if tips come in through StreamElements: StreamChat doesn't get those), ChatIS. inStreamly stays a
   browser source (an ad service's own page).
3. HQCBR vs CBR: Kian may record the same scene twice to compare; if HQCBR is as good or better, CBR can leave the
   AMD list.
4. Advanced Mask filter (on cam1, switched off) is not in Floppa Studio; add the plugin if Kian turns it on again.
5. Browser shader compiler (24.5 MB in obs-browser): keep until tested.
6. Search indexing of the .pages.dev sites: undecided (daily requests, links from the .com sites, or own domains).
7. Actions on their Node 24 versions since 2026-12-16 (checkout v7, upload-artifact v7, download-artifact v8, cache v6);
   0.7.5 built and published with them.

## Linux (2026-12-23)
First Linux test version 0.8.0-beta.3 (Arch, CachyOS) is out: GitHub pre-release `linux-0.8.0-beta.3`, download
section and `linux.json` on floppastudio.pages.dev. Code is on branch `linux` (not merged into main yet).
Details and what is untested: docs/LINUX.md. Waiting for Kian's first run on his PC: AMD encoding, screen capture,
audio, webcam, input overlay. Website rebuilds from main already know the Linux files.
