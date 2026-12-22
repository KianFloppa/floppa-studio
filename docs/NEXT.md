# Open ideas for Floppa Studio (state 2026-12-22, after 0.4.6)

Ask Kian one at a time. Nothing here is approved yet.

1. Test round for long streams: import from OBS (Tools menu), private test stream 30-60 min, then read the log
   (config\obs-studio\logs in the install folder) for dropped frames, encoder lag, errors, missing sources.
2. Missing plugins from Kian's OBS (Move Transition "Cam Override" and others): list them after the import, decide
   per plugin: build in or drop.
3. Updates with only changed files (per-file manifest): 39 MB to a few MB.
4. RAM measurement script: OBS vs Floppa Studio, same scenes; only then a RAM number on the site (docs/NUMBERS.md).
5. Native FINALS DATA popups in Rust instead of a browser source (docs/NATIVE.md).
6. Code signing for FloppaStudio-Setup.exe (SmartScreen "unknown publisher"): research the cheapest certificate.
7. Multistream settings as a tab inside Settings (rebuild Aitum's settings window in the OBS settings dialog).

Kian's advice given 2026-12-16: don't do long streams on Floppa Studio before the test round.
