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
- **Link file:** while the server runs with a password, `%APPDATA%\FloppaStudio\streamchat-link.json` holds
  `{"address": "ws://127.0.0.1:<port>", "password": "...", "app": "Floppa Studio"}`. It is removed when the server
  stops. It sits in the Windows user's own profile.

## What Floppa StreamChat still needs (later, after its current release)

1. Write its own exe path to `%LOCALAPPDATA%\FloppaStreamChat\app-path.txt` at every start (so "Open" works).
2. Read `%APPDATA%\FloppaStudio\streamchat-link.json` and connect by itself; keep the manual address and password as a
   fallback. Show "Get Floppa Studio" / "Open Floppa Studio" in its own menu.

## Later

- Native "Game event popups" source (the FINALS DATA popups without a browser source), in a Rust plugin.
- Alerts need their own editor first, a separate project.
