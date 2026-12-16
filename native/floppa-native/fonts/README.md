# Fonts

The same fonts as the FINALS DATA pop-up page (finals-data-app/assets/fonts), under the SIL Open Font License 1.1
(OFL-*.txt). Converted from WOFF2 to TTF with fontTools (`TTFont(file).flavor = None`), because the Rust text library
reads TTF.

- `BarlowCondensed-800.ttf`, `Inter-600.ttf`, `Inter-400.ttf`: as on the page.
- `BarlowCondensed-800-tnum.ttf`: Barlow Condensed 800 with its tabular digits (the `tnum` glyphs `zero.tf` ...
  `nine.tf`) as the normal digits, for the big rank number (the page uses `font-variant-numeric: tabular-nums`, an
  OpenType feature the Rust text library doesn't apply). Font names get " Tnum" added (OFL: a modified font must not
  use the reserved name alone).
- `Inter-800.ttf`: Inter 4.1 ExtraBold, `extras/ttf/Inter-ExtraBold.ttf` from the release zip on
  github.com/rsms/inter (OFL, `OFL-Inter.txt`), for the native chat (ChatIS-like bold text).
