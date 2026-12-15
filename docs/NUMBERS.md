# The numbers on floppastudio.pages.dev (home page and /vs-obs/)

Checked 2026-12-16 against OBS Studio 33.0.3 and Aitum Stream Suite 1.2.6. Redo them for a new OBS version.

## 70,000+ lines of old code gone

C and C++ lines (`.c .cpp .h .hpp`, counted with `wc -l`, comments included) that are not in Floppa Studio:

| Part | Lines |
|---|---|
| Parts switched off in build/build.ps1 (AJA 8,676 + its UI 763, DeckLink 15,324 + UI and captions 877, QuickSync 5,194, NVENC 4,718, NVIDIA effects 3,074, scripting 6,393, CoreAudio AAC 1,806, VST 1,819, VLC 1,630, WebRTC 1,111, virtual camera 971) | 52,356 |
| Deleted by patches/obs (updater, wizard, OpenGL, BitBlt, deinterlacing, SRT/RIST, uploads, Safe Mode, ...): `git diff --shortstat` | 15,625 deleted, 433 added |
| Deleted by patches/aitum (online docks, update check, partner code, ...) | 2,701 deleted, 586 added |
| **Total** | **about 70,700 deleted** |

The Windows code that is built (libobs, the frontend, Windows plugins, shared) is about 289,000 lines, so the removed
part is about a fifth (70,700 of about 360,000).

## 1 instead of 5 internet requests at start

OBS Studio 33.0.3 on Windows at start: update check (manifest), What's New, service list update (rtmp-services),
capture compatibility list update (win-capture). Aitum Stream Suite 1.2.6 adds its version check to api.aitum.tv.
Floppa Studio: one request, floppastudio.pages.dev/release.json (nothing sent).

## Outdated parts removed

Counted from `VS_GROUPS` in tools/build_site.py (the page counts it itself).

## Not claimed (not measured)

RAM, CPU or download-size percentages against OBS. The download is about the same size as OBS's (the browser engine is
most of both). Only add such numbers after a measurement on a real PC with the same scenes in both apps.
