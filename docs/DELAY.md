# Stream delay that can be changed while live (0.9.7)

Kian, 2027-01-01: start without a delay, go up to 15 s for ranked, back down later, all in one stream; a widget on the stream shows
the delay, says "No delay" for a moment at 0 and hides. Black, grey and white by default (2027-01-02).

- **Engine:** `libobs/floppa-delay.c` (patches/obs/0042). Encoded packets wait in memory (15 s at 8 Mbit/s: about 15 MB, no graphics card
  work). Every stream output with one video encoder uses it, also with no delay. Recordings never have a delay.
- **More delay:** at the next keyframe the real stream stops and waits. Viewers get a card (one second of a still picture, encoded once by
  a second encoder with the same settings, repeated, with silence), then it goes on exactly where it stopped.
- **Less delay:** skips to a keyframe that is exactly as old as the new delay. "Show viewers the rest first" waits until they have seen what
  was on screen when it was pressed. Speeding up was left out: it would need a second encode of the game while playing.
- **If the card can't be used** (other stream header than the live encoder, or it takes over 5 s): the last picture stands still instead.
  The log says "delay card not possible" or "doesn't match".
- **Lost connection:** nothing live is shown before the delay is there again. **Stop:** viewers still get the rest. **Start with a delay:** the
  card comes first.
- **App:** `frontend/widgets/FloppaDelay.cpp`: "Delay" in the bottom bar, four hotkeys, same value as Settings, Advanced, Stream Delay.
  Multistream outputs with their own delay keep it (`OBS_OUTPUT_DELAY_OWN`, patches/aitum/0004).
- **Widget:** source "Stream delay (native)", `native/floppa-native/src/delay.rs`, asks `obs_live_delay_now`.
- Several platforms: one card is encoded after the other, so the live encoders are not held up.
- Dynamic bitrate doesn't change the bitrate while there is a delay.

## Tests
`tools/delay_test/`: a stream with a clock in the picture and a beep every second goes to a local ffmpeg RTMP server; `check.py` reads the
clock back out of every frame. Passed with x264: up, down, up while up, change of mind during the card, stop during the card, start again while
the rest plays, start with a delay, 29.97 fps, B-frames, two outputs on one encoder, lost connection, no card, 20 changes in a row. Also the real app on a virtual screen.
Not tested: AMD encoder (H.264, HEVC, AV1), real platforms, the vertical canvas.
