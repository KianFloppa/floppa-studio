# Floppa Studio status (handoff, 2026-12-16)

Newest release: **0.5.9 Stable** (GitHub release v0.5.9, floppastudio.pages.dev/release.json). Kian uninstalled his
old OBS on 2026-12-16 and streams with Floppa Studio only; game capture in THE FINALS works.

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

## Done in 0.5.x (see notes/ for details)
Multistream inside Settings, OLED default, never-ending reconnect, 100 GB disk warning, own About/Release notes,
upload and dropped frames per platform, stereo only, AMD default with HQCBR, VBR/VBR_LAT removed, Lanczos only,
Instagram (own 9:16 canvas, turned/middle View button + hotkeys, persistent key texts, own icon), per-platform
encoder lists and automatic encoder settings (TikTok HEVC, YouTube AV1, Kick 8000), stream delay in the bottom bar,
GPU/RAM in the bottom bar, removed: scene switcher, captions, FreeType text, Luma Wipe, Studio Mode hotkeys;
WebSocket this-PC-only by default; StreamChat item (bottom bar, Tools, Help); beta channel.

## Open
1. **Floppa StreamChat side of the link** (after its current release; see docs/STREAMCHAT.md): write
   app-path.txt, call `streamchat_hello` every 5 s, read streamchat-link.json to connect by itself, own
   "Open/Get Floppa Studio" menu. Both apps must keep working on their own.
2. Kian: copy Floppa Studio's WebSocket password (Tools, WebSocket Server Settings) into StreamChat's Instagram
   page until the automatic connection exists.
3. **Native "Game event popups" source** (FINALS DATA popups without a browser source) in a Rust plugin: first step
   is the Rust plugin base in the cloud build (docs/NATIVE.md). Name it neutrally, not after THE FINALS.
4. Alerts replacing StreamElements need their own editor first: a separate project, not started.
5. HQCBR vs CBR: Kian may record the same scene twice to compare; if HQCBR is as good or better, CBR can leave the
   AMD list.
6. Advanced Mask filter (on cam1, switched off) is not in Floppa Studio; add the plugin if Kian turns it on again.
7. Browser shader compiler (24.5 MB in obs-browser): keep until tested.
8. Search indexing of the .pages.dev sites: undecided (daily requests, links from the .com sites, or own domains).
