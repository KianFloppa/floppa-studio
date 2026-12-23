//! Text for the pop-ups: the same fonts as the FINALS DATA page (Barlow Condensed 800, Inter 600 and 400, OFL,
//! see fonts/), and the system's fonts for characters those don't have (player names in other alphabets), as the
//! browser does. Glyphs are kept once rasterized, so redrawing during an animation costs almost nothing.

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    /// Barlow Condensed 800 (".side", panel titles and ranks)
    B,
    /// Barlow Condensed 800 with tabular digits (".big": font-variant-numeric: tabular-nums)
    BT,
    /// Inter 600 (body text)
    I6,
    /// Inter 400 (second lines, small notes)
    I4,
    /// Sniglet (the Floppa games; an option for the stream alerts. names)
    S,
    /// Inter 800 (the native chat: bold like ChatIS)
    I8,
}

struct Fonts {
    b: Font,
    bt: Font,
    i6: Font,
    i4: Font,
    s: Font,
    i8: Font,
    /// system fonts tried in order for characters the page fonts don't have
    fallback: Vec<Font>,
}

fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(|| {
        let load = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("bundled font");
        let mut fallback = Vec::new();
        #[cfg(windows)]
        {
            let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            for (f, idx) in [("seguisb.ttf", 0), ("segoeui.ttf", 0), ("msyh.ttc", 0), ("malgun.ttf", 0), ("YuGothM.ttc", 0), ("seguisym.ttf", 0)] {
                if let Ok(bytes) = std::fs::read(format!("{dir}\\Fonts\\{f}")) {
                    if let Ok(font) = Font::from_bytes(bytes, FontSettings { collection_index: idx, ..Default::default() }) {
                        fallback.push(font);
                    }
                }
            }
        }
        // Linux: Arch and CachyOS paths first, then Debian's; the CJK font covers Japanese, Korean and Chinese names
        #[cfg(not(windows))]
        for f in [
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(f) {
                if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                    fallback.push(font);
                }
            }
        }
        Fonts {
            b: load(include_bytes!("../fonts/BarlowCondensed-800.ttf")),
            // the same font with the tabular digits (tnum) as the normal ones, made with fontTools (fonts/README.md)
            bt: load(include_bytes!("../fonts/BarlowCondensed-800-tnum.ttf")),
            i6: load(include_bytes!("../fonts/Inter-600.ttf")),
            i4: load(include_bytes!("../fonts/Inter-400.ttf")),
            // from kianfloppa.pages.dev's woff2, made a TTF with fontTools (OFL-Sniglet.txt)
            s: load(include_bytes!("../fonts/Sniglet-Regular.ttf")),
            // Inter 4.1 ExtraBold from github.com/rsms/inter (OFL-Inter.txt)
            i8: load(include_bytes!("../fonts/Inter-800.ttf")),
            fallback,
        }
    })
}

/// The font that draws `c`: the page font, else the first system font that has it (index into fallback + 1)
fn pick(face: Face, c: char) -> (&'static Font, usize) {
    let f = fonts();
    let main = match face {
        Face::B => &f.b,
        Face::BT => &f.bt,
        Face::I6 => &f.i6,
        Face::I4 => &f.i4,
        Face::S => &f.s,
        Face::I8 => &f.i8,
    };
    if c.is_whitespace() || main.lookup_glyph_index(c) != 0 {
        return (main, 0);
    }
    for (i, fb) in f.fallback.iter().enumerate() {
        if fb.lookup_glyph_index(c) != 0 {
            return (fb, i + 1);
        }
    }
    (main, 0)
}

struct Glyph {
    w: usize,
    h: usize,
    xmin: i32,
    ymin: i32,
    advance: f32,
    cov: Vec<u8>,
}

type Key = (Face, usize, char, u32);

fn cache() -> &'static Mutex<HashMap<Key, Arc<Glyph>>> {
    static C: OnceLock<Mutex<HashMap<Key, Arc<Glyph>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn glyph(face: Face, c: char, px: f32) -> Arc<Glyph> {
    let (font, which) = pick(face, c);
    let key = (face, which, c, (px * 16.0).round() as u32);
    if let Some(g) = cache().lock().ok().and_then(|m| m.get(&key).cloned()) {
        return g;
    }
    let (m, cov) = font.rasterize(c, px);
    let g = Arc::new(Glyph { w: m.width, h: m.height, xmin: m.xmin, ymin: m.ymin, advance: m.advance_width, cov });
    if let Ok(mut m) = cache().lock() {
        if m.len() > 20_000 {
            m.clear(); // names in many alphabets over a long stream: start over instead of growing forever
        }
        m.insert(key, g.clone());
    }
    g
}

/// How a piece of text looks. Sizes are in pixels already multiplied by the pop-up's scale.
#[derive(Clone, Copy)]
pub struct Style {
    pub face: Face,
    pub px: f32,
    pub color: [u8; 4],
    /// extra space after each character (CSS letter-spacing), in pixels
    pub spacing: f32,
}

/// Height above the baseline and below it for a font size (for placing lines like CSS does)
pub fn ascent_descent(face: Face, px: f32) -> (f32, f32) {
    let f = fonts();
    let font = match face {
        Face::B => &f.b,
        Face::BT => &f.bt,
        Face::I6 => &f.i6,
        Face::I4 => &f.i4,
        Face::S => &f.s,
        Face::I8 => &f.i8,
    };
    font.horizontal_line_metrics(px).map(|m| (m.ascent, -m.descent)).unwrap_or((px * 0.8, px * 0.2))
}

pub fn width(text: &str, st: Style) -> f32 {
    text.chars().map(|c| glyph(st.face, c, st.px).advance + st.spacing).sum()
}

/// `text` cut to fit `max` pixels with "..." at the end (CSS text-overflow: ellipsis)
pub fn fit(text: &str, st: Style, max: f32) -> String {
    if width(text, st) <= max {
        return text.to_string();
    }
    let dots = width("\u{2026}", st);
    let mut out = String::new();
    let mut w = 0.0;
    for c in text.chars() {
        let a = glyph(st.face, c, st.px).advance + st.spacing;
        if w + a + dots > max {
            break;
        }
        w += a;
        out.push(c);
    }
    out.trim_end().to_string() + "\u{2026}"
}

/// Breaks text into lines of at most `max` pixels at spaces (CSS normal wrapping); a word longer than a line stays whole
pub fn wrap(text: &str, st: Style, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let candidate = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && width(&candidate, st) > max {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = candidate;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Draws `text` with its baseline at `y`, starting at `x`. `alpha` multiplies the color (fading).
pub fn draw(pm: &mut Pixmap, x: f32, y: f32, text: &str, st: Style, alpha: f32) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let pixels = pm.data_mut();
    let a = st.color[3] as f32 / 255.0 * alpha.clamp(0.0, 1.0);
    let mut pen = x;
    for c in text.chars() {
        let g = glyph(st.face, c, st.px);
        let gx = (pen + g.xmin as f32).round() as i32;
        let gy = (y - g.h as f32 - g.ymin as f32).round() as i32;
        for row in 0..g.h as i32 {
            let py = gy + row;
            if py < 0 || py >= ph {
                continue;
            }
            for col in 0..g.w as i32 {
                let px = gx + col;
                if px < 0 || px >= pw {
                    continue;
                }
                let cov = g.cov[(row as usize) * g.w + col as usize] as f32 / 255.0 * a;
                if cov <= 0.0 {
                    continue;
                }
                // source over, premultiplied
                let i = ((py * pw + px) * 4) as usize;
                let inv = 1.0 - cov;
                for k in 0..3 {
                    pixels[i + k] = (st.color[k] as f32 * cov + pixels[i + k] as f32 * inv).round().min(255.0) as u8;
                }
                pixels[i + 3] = (255.0 * cov + pixels[i + 3] as f32 * inv).round().min(255.0) as u8;
            }
        }
        pen += g.advance + st.spacing;
    }
}
