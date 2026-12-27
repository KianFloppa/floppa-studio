# Floppa Studio and Floppa StreamChat

Two separate apps. Each one works fully without the other; when both are on the same PC they can work together.
(Kian, 2026-12-16: "you shouldnt fully merge these so u can still have 1 without the other".)

## What Floppa Studio does (0.5.7)

- **Links:** "Open Floppa StreamChat" / "Get Floppa StreamChat" in the Tools menu, the Help menu and a button in the
  bottom bar. It opens the app when `%LOCALAPPDATA%\FloppaStreamChat\app-path.txt` names an existing exe, otherwise
  https://floppastreamchat.pages.dev.
- **WebSocket server, this PC only:** obs-websocket (patches/obs-websocket) listens on 127.0.0.1 only, unless
  "Allow other devices on my network" is ticked in Tools, WebSocket Server Settings. A server that was already on
  before (for example copied over from OBS) keeps taking other devices, so nothing that worked breaks.
- **Switched on once for StreamChat:** when `%LOCALAPPDATA%\FloppaStreamChat` exists and the server is off, Floppa
  Studio switches it on once (this PC only, password required). If it is switched off later, it stays off.
- **Link file:** while the server runs (without a password the file has an empty one, 0.8.7), `%APPDATA%\FloppaStudio\streamchat-link.json` holds
  `{"address": "ws://127.0.0.1:<port>", "password": "...", "app": "Floppa Studio"}`. It is removed when the server
  stops. It sits in the Windows user's own profile.

On Linux (0.8.5, StreamChat 0.5.32) the same two files are in `~/.local/share/FloppaStreamChat` and `~/.config/FloppaStudio` (or `$XDG_DATA_HOME`,
`$XDG_CONFIG_HOME`); the link file can only be read by its owner.

## Bottom bar item (0.5.8)

Plain text before "Delay": "StreamChat: connected" (green dot), "not connected" (yellow: on this PC), "not on this PC"
(grey). A click opens a menu: the status, "Open Floppa StreamChat" (only when app-path.txt names an existing exe),
"Floppa StreamChat website (opens your browser)" and "Show in the bottom bar". The same menu is in Tools and Help.
"Connected": StreamChat calls the vendor request `streamchat_hello` (vendor `aitum-stream-suite`) every 5 seconds;
Floppa Studio shows "connected" for 15 seconds after the last one.

## Floppa StreamChat's side (done in StreamChat 0.5.5, 2026-12-16)

1. Writes its own exe path to `%LOCALAPPDATA%\FloppaStreamChat\app-path.txt` at every start (so "Open" works).
2. Reads `%APPDATA%\FloppaStudio\streamchat-link.json` and connects by itself (only `ws://127.0.0.1` / `localhost`
   is taken); the typed address and password stay as the fallback. Setting: Instagram Live page, "Connect to Floppa
   Studio on this PC by itself" (on by default).
3. Calls `streamchat_hello` every 5 seconds on one open connection (src/studio.rs in floppa-streamchat).
4. "Open Floppa Studio" / "Get Floppa Studio" on its Instagram Live page, About page and tray menu. It finds Floppa
   Studio in `%LOCALAPPDATA%\Programs\FloppaStudio` (installer) or `Documents\FloppaStudio` (old script), and first
   in `%APPDATA%\FloppaStudio\app-path.txt` if Floppa Studio ever writes one (not yet: a small later addition so a
   copy in another folder is found too).

## Later

- Native "Game event popups" source (the FINALS DATA popups without a browser source), in a Rust plugin.
- Alerts need their own editor first, a separate project.
