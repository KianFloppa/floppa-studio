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
| Alerts (later) | StreamElements alert overlays | Floppa StreamChat (follows, subs, gifts, raids it already receives) |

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

## Order

1. FINALS DATA popups.
2. Alerts, once StreamChat has every event type the alerts use.
