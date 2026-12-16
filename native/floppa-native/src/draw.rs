//! Drawing the FINALS DATA pop-ups exactly like assets/overlay.html of the FINALS DATA app does in the browser.
//! All sizes are the page's CSS pixels times `s` (the pop-up scale times the screen-to-source factor), so the result
//! is drawn at the size it is shown, never scaled up afterwards. Every pop-up is its own small picture.

use crate::events::{icon, Icon};
use crate::text::{self, Face, Style};
use serde_json::Value;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point,
    SpreadMode, Transform,
};

pub const TOAST_W: f32 = 390.0;

fn rgba(c: u32, a: f32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0).round() as u8)
}

fn col(c: u32) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

/// A rounded rectangle; radii per corner: top-left, top-right, bottom-right, bottom-left
pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Option<Path> {
    let k = 0.552_284_8;
    let m = (w.min(h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = r.map(|v| v.clamp(0.0, m));
    let mut p = PathBuilder::new();
    p.move_to(x + tl, y);
    p.line_to(x + w - tr, y);
    p.cubic_to(x + w - tr + tr * k, y, x + w, y + tr - tr * k, x + w, y + tr);
    p.line_to(x + w, y + h - br);
    p.cubic_to(x + w, y + h - br + br * k, x + w - br + br * k, y + h, x + w - br, y + h);
    p.line_to(x + bl, y + h);
    p.cubic_to(x + bl - bl * k, y + h, x, y + h - bl + bl * k, x, y + h - bl);
    p.line_to(x, y + tl);
    p.cubic_to(x, y + tl - tl * k, x + tl - tl * k, y, x + tl, y);
    p.close();
    p.finish()
}

fn fill(pm: &mut Pixmap, path: &Path, c: Color, mask: Option<&Mask>) {
    let mut paint = Paint::default();
    paint.set_color(c);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), mask);
}

/// The ring between two rounded rectangles (a CSS border), in one color
fn ring(pm: &mut Pixmap, outer: &Path, inner: &Path, c: Color, mask: Option<&Mask>) {
    let mut pb = PathBuilder::new();
    pb.push_path(outer);
    pb.push_path(inner);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(c);
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::EvenOdd, Transform::identity(), mask);
    }
}

/// CSS box-shadow: the box's shape, blurred, below the box (`blur` is the CSS blur radius in pixels)
fn shadow(pm: &mut Pixmap, path: &Path, dy: f32, blur: f32, alpha: f32) {
    let (w, h) = (pm.width(), pm.height());
    let Some(mut sh) = Pixmap::new(w, h) else { return };
    fill(&mut sh, &path.clone().transform(Transform::from_translate(0.0, dy)).unwrap_or(path.clone()), rgba(0, alpha), None);
    // a CSS blur radius is about two standard deviations; three box blurs of radius sigma come close to a Gaussian
    let r = (blur / 2.0).round().max(1.0) as usize;
    let mut a: Vec<f32> = sh.data().chunks(4).map(|p| p[3] as f32).collect();
    for _ in 0..3 {
        box_blur(&mut a, w as usize, h as usize, r);
    }
    let dst = pm.data_mut();
    for (i, v) in a.iter().enumerate() {
        let sa = (v / 255.0).clamp(0.0, 1.0);
        let da = dst[i * 4 + 3] as f32 / 255.0;
        // shadow goes under what is there (destination over)
        // black, premultiplied: the color channels stay as they are
        dst[i * 4 + 3] = ((da + sa * (1.0 - da)) * 255.0).round() as u8;
    }
}

fn box_blur(a: &mut [f32], w: usize, h: usize, r: usize) {
    let mut tmp = vec![0.0f32; a.len()];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        let mut sum: f32 = (0..=r).map(|i| row[i.min(w - 1)]).sum::<f32>() + row[0] * r as f32;
        for x in 0..w {
            tmp[y * w + x] = sum / n;
            let add = row[(x + r + 1).min(w - 1)];
            let sub = row[x.saturating_sub(r)];
            sum += add - sub;
        }
    }
    for x in 0..w {
        let mut sum: f32 = (0..=r).map(|i| tmp[i.min(h - 1) * w + x]).sum::<f32>() + tmp[x] * r as f32;
        for y in 0..h {
            a[y * w + x] = sum / n;
            let add = tmp[(y + r + 1).min(h - 1) * w + x];
            let sub = tmp[y.saturating_sub(r) * w + x];
            sum += add - sub;
        }
    }
}

/// Draws an icon (straight RGBA) into the box x, y, size x size, scaled about its centre by `scale`, faded by `alpha`
fn draw_icon(pm: &mut Pixmap, ic: &Icon, x: f32, y: f32, size: f32, scale: f32, alpha: f32) {
    let Some(mut src) = Pixmap::new(ic.w, ic.h) else { return };
    for (d, s) in src.data_mut().chunks_mut(4).zip(ic.rgba.chunks(4)) {
        let a = s[3] as u32;
        d[0] = (s[0] as u32 * a / 255) as u8;
        d[1] = (s[1] as u32 * a / 255) as u8;
        d[2] = (s[2] as u32 * a / 255) as u8;
        d[3] = s[3];
    }
    let k = size / ic.w.max(ic.h) as f32 * scale;
    let (dw, dh) = (ic.w as f32 * k, ic.h as f32 * k);
    let t = Transform::from_scale(k, k).post_translate(x + (size - dw) / 2.0, y + (size - dh) / 2.0);
    let paint = PixmapPaint { opacity: alpha.clamp(0.0, 1.0), quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    pm.draw_pixmap(0, 0, src.as_ref(), &paint, t, None);
}

fn fmt_num(n: f64) -> String {
    let s = (n.round() as i64).abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0.0 { format!("-{out}") } else { out }
}

/// The toast's colors by kind (.toast.up / .down / .info)
fn accent(cls: &str) -> u32 {
    match cls {
        "up" => 0x3ddc84,
        "down" => 0xff5c6c,
        _ => 0xff3b4e,
    }
}

/// What can move while a toast is drawn (all from 0 to 1, or the counted number)
pub struct ToastAnim {
    /// the white sweep across the card (.glow::after), 0 = not started / done
    pub shine: Option<f32>,
    /// the league icon (.lg.pop): scale and opacity
    pub icon_scale: f32,
    pub icon_alpha: f32,
    /// the big number while it counts up, if it counts
    pub count: Option<f64>,
}

/// Margin around a card for its shadow, in CSS pixels (box-shadow 0 10px 28px)
pub const SHADOW_PAD: f32 = 40.0;

/// Height of a toast in CSS pixels (to stack them like the page's flex column)
pub fn toast_height(t: &Value) -> f32 {
    let (_, lines_h) = toast_lines(t, 1.0);
    let text_h = 11.0 + 5.0 + if has_row(t) { 38.0 } else { 0.0 } + lines_h;
    let content = if league(t).is_some() { text_h.max(58.0) } else { text_h };
    1.0 + 13.0 + content + 13.0 + 1.0
}

fn has_row(t: &Value) -> bool {
    !str_of(t, "big").is_empty() || !str_of(t, "side").is_empty()
}

fn str_of<'a>(t: &'a Value, k: &str) -> &'a str {
    t.get(k).and_then(Value::as_str).unwrap_or("")
}

fn league(t: &Value) -> Option<std::sync::Arc<Icon>> {
    let l = str_of(t, "league");
    if l.is_empty() { None } else { icon(l) }
}

/// The .ln lines wrapped to the text width: (pieces with their style and whether a new .ln starts there, total
/// height in CSS px). The first .ln has margin-top 4px, the next ones 1px.
fn toast_lines(t: &Value, s: f32) -> (Vec<(String, Style, bool)>, f32) {
    let text_w = if league(t).is_some() { TOAST_W - 1.0 - 18.0 - 5.0 - 14.0 - 58.0 - 14.0 } else { TOAST_W - 1.0 - 18.0 - 5.0 - 14.0 };
    let mut out = Vec::new();
    let mut h = 0.0;
    for (i, l) in t.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).enumerate() {
        let st = if i == 0 {
            Style { face: Face::I6, px: 13.5 * s, color: col(0xd9d9e0), spacing: 0.0 }
        } else {
            Style { face: Face::I4, px: 13.5 * s, color: col(0xb4b4bf), spacing: 0.0 }
        };
        let parts = text::wrap(l, st, text_w * s);
        h += if i == 0 { 4.0 } else { 1.0 } + parts.len() as f32 * 13.5 * 1.4;
        for (j, p) in parts.into_iter().enumerate() {
            out.push((p, st, j == 0));
        }
    }
    (out, h)
}

/// One toast card, `opacity` already applied, with SHADOW_PAD around it
pub fn toast(t: &Value, s: f32, opacity: f32, an: &ToastAnim) -> Option<Pixmap> {
    let h = toast_height(t);
    let pad = SHADOW_PAD * s;
    let mut pm = Pixmap::new(((TOAST_W * s) + 2.0 * pad).ceil() as u32, ((h * s) + 2.0 * pad).ceil() as u32)?;
    let (x0, y0, w, hh) = (pad, pad, TOAST_W * s, h * s);
    let c = accent(str_of(t, "cls"));
    let r = 12.0 * s;
    let outer = rrect(x0, y0, w, hh, [r; 4])?;

    // box-shadow 0 10px 28px rgba(0,0,0,.5), then background rgba(15,15,18,.93)
    shadow(&mut pm, &outer, 10.0 * s, 28.0 * s, 0.5);
    fill(&mut pm, &outer, rgba(0x0f0f12, 0.93), None);
    // border 1px #2c2c35, left 5px in the accent color (corners follow the outer and inner radius like CSS)
    let (bl, bo) = (5.0 * s, 1.0 * s);
    let inner = rrect(x0 + bl, y0 + bo, w - bl - bo, hh - 2.0 * bo, [(r - bl).max(0.0), r - bo, r - bo, (r - bl).max(0.0)])?;
    ring(&mut pm, &outer, &inner, rgba(0x2c2c35, 1.0), None);
    if let Some(mut left) = Mask::new(pm.width(), pm.height()) {
        { let band = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(x0, y0, bl + r * 0.35, hh)?);
            left.fill_path(&band, FillRule::Winding, true, Transform::identity());
            ring(&mut pm, &outer, &inner, rgba(c, 1.0), Some(&left));
        }
    }

    // content: padding 13px 18px 13px 14px inside the borders, items centred vertically
    let cx = x0 + bl + 14.0 * s;
    let right = x0 + w - bo - 18.0 * s;
    let content_h = hh - 2.0 * bo - 26.0 * s;
    let (lines, lines_h) = toast_lines(t, s);
    let text_h = (11.0 + 5.0 + if has_row(t) { 38.0 } else { 0.0 } + lines_h) * s;
    let mut tx = cx;
    if let Some(ic) = league(t) {
        let isz = 58.0 * s;
        let iy = y0 + bo + 13.0 * s + (content_h - isz) / 2.0;
        // filter: drop-shadow(0 2px 6px rgba(0,0,0,.5)), drawn simply as a soft dark copy below the icon
        draw_icon(&mut pm, &ic, cx, iy + 2.0 * s, isz, an.icon_scale, an.icon_alpha * 0.35);
        draw_icon(&mut pm, &ic, cx, iy, isz, an.icon_scale, an.icon_alpha);
        tx = cx + isz + 14.0 * s;
    }
    let tw = right - tx;
    let mut y = y0 + bo + 13.0 * s + (content_h - text_h) / 2.0;

    // .kick: 11px Inter 600, letter-spacing .14em, #9a9aa6, uppercase, one line
    let kick = Style { face: Face::I6, px: 11.0 * s, color: col(0x9a9aa6), spacing: 11.0 * 0.14 * s };
    let ktxt = { let k = str_of(t, "kicker"); if k.is_empty() { "FINALS DATA".to_string() } else { k.to_uppercase() } };
    let (ka, kd) = text::ascent_descent(Face::I6, kick.px);
    text::draw(&mut pm, tx, y + (11.0 * s - (ka + kd)) / 2.0 + ka, &text::fit(&ktxt, kick, tw), kick, 1.0);
    y += 16.0 * s;

    // .row: .big (38px Barlow 800) and .side (19px Barlow 800, accent, uppercase) on one baseline
    if has_row(t) {
        let big_st = Style { face: Face::BT, px: 38.0 * s, color: col(0xf2f2f4), spacing: 0.38 * s };
        let (ba, bd) = text::ascent_descent(Face::BT, big_st.px);
        let base = y + (38.0 * s - (ba + bd)) / 2.0 + ba;
        let big = match an.count {
            Some(n) => format!("#{}", fmt_num(n)),
            None => str_of(t, "big").to_string(),
        };
        let mut sx = tx;
        if !big.is_empty() {
            text::draw(&mut pm, tx, base, &big, big_st, 1.0);
            // the final number's width, so the side text doesn't move while counting
            let final_w = text::width(str_of(t, "big"), big_st).max(text::width(&big, big_st));
            sx = tx + final_w + 12.0 * s;
        }
        let side = str_of(t, "side");
        if !side.is_empty() {
            let info = str_of(t, "cls") == "info" || str_of(t, "cls").is_empty();
            let st = if info {
                Style { face: Face::B, px: 17.0 * s, color: col(0xf2f2f4), spacing: 0.0 }
            } else {
                Style { face: Face::B, px: 19.0 * s, color: col(c), spacing: 0.0 }
            };
            let txt = if info { side.to_string() } else { side.to_uppercase() };
            text::draw(&mut pm, sx, base, &text::fit(&txt, st, (right - sx).max(0.0)), st, 1.0);
        }
        y += 38.0 * s;
    }

    // .ln lines: 13.5px, line-height 1.4
    let mut first = true;
    for (l, st, starts) in &lines {
        if *starts {
            y += if first { 4.0 * s } else { 1.0 * s };
            first = false;
        }
        let (a, d) = text::ascent_descent(st.face, st.px);
        let lh = 13.5 * 1.4 * s;
        text::draw(&mut pm, tx, y + (lh - (a + d)) / 2.0 + a, l, *st, 1.0);
        y += lh;
    }

    // .glow::after: a white band (100deg, .13 at its middle) sweeping across, clipped to the card
    if let Some(p) = an.shine {
        if p > 0.0 && p < 1.0 {
            let off = (-1.0 + 2.0 * p) * w;
            let ang = (100.0f32 - 90.0).to_radians();
            let (dx, dy) = (ang.cos() * w, ang.sin() * w);
            let cxm = x0 + w / 2.0 + off;
            let cym = y0 + hh / 2.0;
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(cxm - dx / 2.0, cym - dy / 2.0),
                Point::from_xy(cxm + dx / 2.0, cym + dy / 2.0),
                vec![
                    GradientStop::new(0.30, Color::from_rgba8(255, 255, 255, 0)),
                    GradientStop::new(0.50, Color::from_rgba8(255, 255, 255, 33)),
                    GradientStop::new(0.70, Color::from_rgba8(255, 255, 255, 0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let mut paint = Paint { shader, anti_alias: true, ..Default::default() };
                paint.blend_mode = tiny_skia::BlendMode::SourceOver;
                if let Some(mut clip) = Mask::new(pm.width(), pm.height()) {
                    clip.fill_path(&outer, FillRule::Winding, true, Transform::identity());
                    pm.fill_path(&outer, &paint, FillRule::Winding, Transform::identity(), Some(&clip));
                }
            }
        }
    }

    if opacity < 0.999 {
        for v in pm.data_mut() {
            *v = (*v as f32 * opacity.max(0.0)).round() as u8;
        }
    }
    Some(pm)
}

// ---------------------------------------------------------------------------------------------------------------
// The lobby ranks panel (#panel): looks "full", "compact", "minimal"

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Full,
    Compact,
    Minimal,
}

pub fn look(o: &Value) -> Look {
    match o.get("look").and_then(Value::as_str).unwrap_or("full") {
        "compact" => Look::Compact,
        "minimal" => Look::Minimal,
        _ => Look::Full,
    }
}

struct PanelRow {
    name: String,
    tag: String,
    small: String,
    rank: String,
    score: String,
    league: Option<std::sync::Arc<Icon>>,
    me: bool,
}

fn panel_rows(p: &Value) -> Vec<PanelRow> {
    let chosen = str_of(p, "chosen");
    p.get("players").and_then(Value::as_array).into_iter().flatten().map(|r| {
        let board = str_of(r, "board");
        let best = r.get("best").and_then(Value::as_bool).unwrap_or(false);
        let where_ = if best { format!("Best: {board}") } else if !board.is_empty() && !chosen.is_empty() && board != chosen { board.to_string() } else { String::new() };
        let club = str_of(r, "club");
        let more = r.get("more").and_then(Value::as_f64).unwrap_or(0.0);
        let small: Vec<String> = [
            if club.is_empty() { String::new() } else { format!("[{club}]") },
            where_,
            str_of(r, "leagueName").to_string(),
            str_of(r, "also").to_string(),
            if more > 0.0 { format!("{} more with this name", fmt_num(more)) } else { String::new() },
        ].into_iter().filter(|x| !x.is_empty()).collect();
        let unit = { let u = str_of(r, "unit"); if u.is_empty() { "RS" } else { u } };
        PanelRow {
            name: str_of(r, "name").to_string(),
            tag: if best && !board.is_empty() { board.to_string() } else { String::new() },
            small: small.join(", "),
            rank: format!("#{}", fmt_num(r.get("rank").and_then(Value::as_f64).unwrap_or(0.0))),
            score: format!("{} {unit}", fmt_num(r.get("score").and_then(Value::as_f64).unwrap_or(0.0))),
            league: { let l = str_of(r, "league"); if l.is_empty() { None } else { icon(l) } },
            me: r.get("me").and_then(Value::as_bool).unwrap_or(false),
        }
    }).collect()
}

struct PanelMetrics {
    w: f32,
    pad: [f32; 4], // top, right, bottom, left
    border_top: f32,
    title_px: f32,
    title_gap: f32,
    row_pad: f32,
    img: f32,
    gap: f32,
    name_px: f32,
    rk_px: f32,
    small: bool,
    note: bool,
}

fn metrics(lk: Look) -> PanelMetrics {
    match lk {
        Look::Full => PanelMetrics { w: 340.0, pad: [12.0, 14.0, 12.0, 14.0], border_top: 4.0, title_px: 18.0, title_gap: 8.0, row_pad: 6.0, img: 30.0, gap: 10.0, name_px: 14.0, rk_px: 20.0, small: true, note: true },
        Look::Compact => PanelMetrics { w: 290.0, pad: [8.0, 10.0, 6.0, 10.0], border_top: 3.0, title_px: 13.0, title_gap: 4.0, row_pad: 3.0, img: 20.0, gap: 7.0, name_px: 12.5, rk_px: 15.0, small: false, note: false },
        Look::Minimal => PanelMetrics { w: 280.0, pad: [0.0; 4], border_top: 0.0, title_px: 13.0, title_gap: 4.0, row_pad: 3.0, img: 20.0, gap: 7.0, name_px: 12.5, rk_px: 15.0, small: false, note: false },
    }
}

/// One .pr row: padding, border-top 1px (none in minimal), the tallest of icon, name block and rank block
fn row_height(m: &PanelMetrics, lk: Look) -> f32 {
    let name_h = m.name_px * 1.35 + if m.small { 11.5 * 1.35 } else { 0.0 };
    let rk_h = m.rk_px + if m.small { 11.0 * 1.3 } else { 0.0 };
    m.row_pad * 2.0 + name_h.max(rk_h).max(m.img) + if lk == Look::Minimal { 0.0 } else { 1.0 }
}

fn note_text(p: &Value) -> &str {
    let n = str_of(p, "note");
    if n.is_empty() { "Only players in the ranked top 10,000 can show up." } else { n }
}

fn note_lines(p: &Value, m: &PanelMetrics, s: f32) -> Vec<String> {
    let st = Style { face: Face::I4, px: 11.5 * s, color: col(0x8a8a96), spacing: 0.0 };
    text::wrap(note_text(p), st, (m.w - 2.0 - m.pad[1] - m.pad[3]) * s)
}

/// Height of the panel in CSS px
pub fn panel_height(p: &Value, o: &Value) -> f32 {
    let lk = look(o);
    let m = metrics(lk);
    let n = p.get("players").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
    let body = if n == 0 { 13.5 * 1.4 + 4.0 } else { n as f32 * row_height(&m, lk) };
    let border = if lk == Look::Minimal { 0.0 } else { m.border_top + 1.0 };
    let note = if m.note { 8.0 + 11.5 * 1.35 * note_lines(p, &m, 1.0).len() as f32 } else { 0.0 };
    border + m.pad[0] + m.title_px + m.title_gap + body + note + m.pad[2]
}

pub fn panel_width(o: &Value) -> f32 {
    metrics(look(o)).w
}

/// The panel, `opacity` applied, with SHADOW_PAD around it
pub fn panel(p: &Value, o: &Value, s: f32, opacity: f32) -> Option<Pixmap> {
    let lk = look(o);
    let m = metrics(lk);
    let (wc, hc) = (m.w, panel_height(p, o));
    let pad = SHADOW_PAD * s;
    let mut pm = Pixmap::new((wc * s + 2.0 * pad).ceil() as u32, (hc * s + 2.0 * pad).ceil() as u32)?;
    let (x0, y0, w, h) = (pad, pad, wc * s, hc * s);
    let red = 0xff3b4e;
    let mut y = y0;
    if lk != Look::Minimal {
        let r = if lk == Look::Compact { 10.0 } else { 12.0 } * s;
        let outer = rrect(x0, y0, w, h, [r; 4])?;
        shadow(&mut pm, &outer, 10.0 * s, 28.0 * s, 0.5);
        fill(&mut pm, &outer, rgba(0x0f0f12, if lk == Look::Compact { 0.84 } else { 0.93 }), None);
        let bt = m.border_top * s;
        let inner = rrect(x0 + s, y0 + bt, w - 2.0 * s, h - bt - s, [(r - s).max(0.0); 4])?;
        ring(&mut pm, &outer, &inner, rgba(0x2c2c35, 1.0), None);
        if let Some(mut top) = Mask::new(pm.width(), pm.height()) {
            { let band = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(x0, y0, w, bt + r * 0.35)?);
                top.fill_path(&band, FillRule::Winding, true, Transform::identity());
                ring(&mut pm, &outer, &inner, rgba(red, 1.0), Some(&top));
            }
        }
        y += bt;
    }
    let shadowed = lk == Look::Minimal; // text-shadow: 0 1px 3px #000, 0 0 2px #000
    let put = |pm: &mut Pixmap, x: f32, base: f32, t: &str, st: Style| {
        if shadowed {
            let sh = Style { color: [0, 0, 0, 255], ..st };
            for (dx, dy) in [(0.0, 1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, -1.0)] {
                text::draw(pm, x + dx * s, base + dy * s, t, sh, 0.55);
            }
        }
        text::draw(pm, x, base, t, st, 1.0);
    };
    let left = x0 + m.pad[3] * s;
    let right = x0 + w - m.pad[1] * s;
    y += m.pad[0] * s;

    // h3: Barlow 800, letter-spacing .04em
    let title = { let t = str_of(p, "title"); if t.is_empty() { "LOBBY RANKS" } else { t } };
    let tst = Style { face: Face::B, px: m.title_px * s, color: if lk == Look::Minimal { col(red) } else { col(0xf2f2f4) }, spacing: m.title_px * 0.04 * s };
    let (ta, td) = text::ascent_descent(Face::B, tst.px);
    put(&mut pm, left, y + (m.title_px * s - (ta + td)) / 2.0 + ta, &text::fit(title, tst, right - left), tst);
    y += (m.title_px + m.title_gap) * s;

    let rows = panel_rows(p);
    if rows.is_empty() {
        let st = Style { face: Face::I6, px: 13.5 * s, color: col(0xd9d9e0), spacing: 0.0 };
        let msg = { let e = str_of(p, "empty"); if e.is_empty() { "No ranked top 10,000 players found on the scoreboard." } else { e } };
        y += 4.0 * s;
        for l in text::wrap(msg, st, right - left) {
            let (a, d) = text::ascent_descent(st.face, st.px);
            put(&mut pm, left, y + (13.5 * 1.4 * s - (a + d)) / 2.0 + a, &l, st);
            y += 13.5 * 1.4 * s;
        }
    }
    let rh = row_height(&m, lk) * s;
    for r in rows {
        // border-top 1px #24242c (not in minimal)
        let border = if lk != Look::Minimal { s } else { 0.0 };
        if lk != Look::Minimal {
            { let line = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(left, y, right - left, s)?);
                fill(&mut pm, &line, rgba(0x24242c, 1.0), None);
            }
        }
        let top = y + border;
        let mid = top + (rh - border) / 2.0;
        let isz = m.img * s;
        if let Some(ic) = &r.league {
            draw_icon(&mut pm, ic, left, mid - isz / 2.0, isz, 1.0, 1.0);
        }
        let nx = left + isz + m.gap * s;
        // rank on the right
        let rk_st = Style { face: Face::B, px: m.rk_px * s, color: col(0xf2f2f4), spacing: 0.0 };
        let rk_small = Style { face: Face::I4, px: 11.0 * s, color: col(0x9a9aa6), spacing: 0.0 };
        let rk_w = text::width(&r.rank, rk_st).max(if m.small { text::width(&r.score, rk_small) } else { 0.0 });
        let block_h = (m.rk_px + if m.small { 11.0 * 1.3 } else { 0.0 }) * s;
        let (ra, rd) = text::ascent_descent(Face::B, rk_st.px);
        let rk_top = mid - block_h / 2.0;
        put(&mut pm, right - text::width(&r.rank, rk_st), rk_top + (m.rk_px * s - (ra + rd)) / 2.0 + ra, &r.rank, rk_st);
        if m.small {
            let (sa, sd) = text::ascent_descent(Face::I4, rk_small.px);
            put(&mut pm, right - text::width(&r.score, rk_small), rk_top + m.rk_px * s + (11.0 * 1.3 * s - (sa + sd)) / 2.0 + sa, &r.score, rk_small);
        }
        // name (and small line or tag)
        let name_max = (right - rk_w - m.gap * s - nx).max(10.0 * s);
        let nst = Style { face: Face::I6, px: m.name_px * s, color: if r.me { col(0xffd23f) } else { col(0xf2f2f4) }, spacing: 0.0 };
        let name_block = (m.name_px * 1.35 + if m.small { 11.5 * 1.35 } else { 0.0 }) * s;
        let ntop = mid - name_block / 2.0;
        let (na, nd) = text::ascent_descent(Face::I6, nst.px);
        let nbase = ntop + (m.name_px * 1.35 * s - (na + nd)) / 2.0 + na;
        if !m.small && !r.tag.is_empty() {
            let tag_st = Style { face: Face::I4, px: 11.0 * s, color: col(0x9a9aa6), spacing: 0.0 };
            let tag_w = text::width(&r.tag, tag_st) + 6.0 * s;
            let nm = text::fit(&r.name, nst, (name_max - tag_w).max(10.0 * s));
            put(&mut pm, nx, nbase, &nm, nst);
            put(&mut pm, nx + text::width(&nm, nst) + 6.0 * s, nbase, &r.tag, tag_st);
        } else {
            put(&mut pm, nx, nbase, &text::fit(&r.name, nst, name_max), nst);
        }
        if m.small && !r.small.is_empty() {
            let sst = Style { face: Face::I4, px: 11.5 * s, color: col(0x9a9aa6), spacing: 0.0 };
            let (sa, sd) = text::ascent_descent(Face::I4, sst.px);
            put(&mut pm, nx, ntop + m.name_px * 1.35 * s + (11.5 * 1.35 * s - (sa + sd)) / 2.0 + sa, &text::fit(&r.small, sst, name_max), sst);
        }
        y += rh;
    }
    if m.note {
        let st = Style { face: Face::I4, px: 11.5 * s, color: col(0x8a8a96), spacing: 0.0 };
        y += 8.0 * s;
        for l in note_lines(p, &m, s) {
            let (a, d) = text::ascent_descent(st.face, st.px);
            put(&mut pm, left, y + (11.5 * 1.35 * s - (a + d)) / 2.0 + a, &l, st);
            y += 11.5 * 1.35 * s;
        }
    }
    let _ = y;
    if opacity < 0.999 {
        for v in pm.data_mut() {
            *v = (*v as f32 * opacity.max(0.0)).round() as u8;
        }
    }
    Some(pm)
}
