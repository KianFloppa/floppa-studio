//! "Music playing now (native)": the song that plays on this PC, with cover, title, artist and how far it is. It hides by itself
//! when nothing plays, and sites, apps and words can be left out. What plays comes from songs.rs. The card is drawn once per song;
//! after that only what moves is drawn again (30 times a second while bars, record or a long title move, else once a second).
use crate::banner::{between, bright, Change, CHANGES};
use crate::draw::rrect;
use crate::songs::{self, Rules, Song, Watch};
use crate::text::{self, Face, Style};
use crate::{obs, Tex};
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Point, SpreadMode, Transform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { Dark, Cover, Light, Text }
pub const LOOKS: [(&CStr, Look); 4] = [(c"Dark", Look::Dark), (c"Blurred cover", Look::Cover), (c"Light", Look::Light), (c"Only text and cover", Look::Text)];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape { Wide, Strip, Tall }
pub const SHAPES: [(&CStr, Shape); 3] = [(c"Card: cover left", Shape::Wide), (c"Thin strip", Shape::Strip), (c"Tall: big cover on top", Shape::Tall)];
/// 0: taken from the cover
const COLORS: [(&CStr, u32); 9] = [(c"From the cover", 0), (c"Orange", 0xff8a3d), (c"Red", 0xff3b4e), (c"Purple", 0xa970ff), (c"Gold", 0xffc83d), (c"Green", 0x3ddc84), (c"Blue", 0x5aa9ff), (c"Pink", 0xff6fb5), (c"White", 0xf4f4f6)];

#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    pub shape: Shape,
    pub look: Look,
    pub color: u32,
    pub width: u32,
    /// the whole thing, 1 is solid
    pub opacity: f32,
    /// only the box behind the text
    pub solid: f32,
    pub glow: bool,
    pub bars: bool,
    pub record: bool,
    pub sweep: bool,
    pub scroll: bool,
    pub line: bool,
    pub time: bool,
    pub change: Change,
    pub speed: f32,
    /// seconds paused until it hides; None: stays
    pub hide: Option<f32>,
    /// seconds it is there after a new song; 0: always
    pub show: f32,
    pub rules: Rules,
}
impl Default for Setup {
    fn default() -> Setup {
        Setup { shape: Shape::Wide, look: Look::Dark, color: 0, width: 560, opacity: 1.0, solid: 1.0, glow: true, bars: true, record: false, sweep: true, scroll: true, line: true, time: true,
            change: Change::SlideUp, speed: 0.6, hide: Some(5.0), show: 0.0, rules: Rules::default() }
    }
}
impl Setup {
    /// the edge around the card that the glow needs
    fn pad(&self) -> f32 { if self.glow && self.look != Look::Text { (self.width as f32 * 0.045).round() } else { 0.0 } }
    fn card(&self) -> (f32, f32) {
        let w = self.width as f32;
        match self.shape { Shape::Wide => (w, (w * 0.27).round()), Shape::Strip => (w, (w * 0.115).round()), Shape::Tall => ((w * 0.55).round(), (w * 0.76).round()) }
    }
    pub fn size(&self) -> (u32, u32) { let (c, p) = (self.card(), self.pad()); ((c.0 + p * 2.0) as u32, (c.1 + p * 2.0) as u32) }
}

fn rgb(c: u32, a: f32) -> Color { Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a.clamp(0.0, 1.0) * 255.0).round() as u8) }
fn ink(c: u32, a: f32) -> [u8; 4] { [(c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0) as u8] }
fn paint(c: Color) -> Paint<'static> { let mut p = Paint { anti_alias: true, ..Default::default() }; p.set_color(c); p }

/// The strongest color of a cover, light enough to stand on a dark box
pub fn accent(p: &Pixmap) -> u32 {
    let step = (p.width() * p.height() / 1600).max(1) as usize;
    let (mut sum, mut all) = ([0f32; 3], 0f32);
    for c in p.data().chunks_exact(4).step_by(step) {
        let (hi, lo) = (c[..3].iter().max().copied().unwrap_or(0) as f32, c[..3].iter().min().copied().unwrap_or(0) as f32);
        let w = ((hi - lo) / 255.0).powi(2) * (hi / 255.0) + 1e-5;
        for (s, v) in sum.iter_mut().zip(c) { *s += *v as f32 * w }
        all += w;
    }
    let c = sum.map(|s| s / all);
    let (hi, lo) = (c.iter().fold(0f32, |a, b| a.max(*b)), c.iter().fold(255f32, |a, b| a.min(*b)));
    if hi - lo < 14.0 { return 0xe8e8ee } // a cover without colors
    // more color, then as light as it may get
    let c = c.map(|v| (hi - (hi - v) * 1.35).max(0.0) * 245.0 / hi);
    let dark = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) < 110.0;
    c.iter().fold(0, |a, v| a << 8 | (if dark { v + (255.0 - v) * 0.28 } else { *v }) as u32)
}

/// Three box blurs are as good as a soft one
fn blur(p: &mut Pixmap, r: usize) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let d = p.data_mut();
    let mut line = vec![[0u32; 4]; w.max(h)];
    let mut run = |start: usize, step: usize, n: usize| {
        for (i, l) in line[..n].iter_mut().enumerate() { for k in 0..4 { l[k] = d[start + i * step + k] as u32 } }
        let mut s = [0u32; 4];
        for l in &line[..r.min(n)] { for k in 0..4 { s[k] += l[k] } }
        let full = (2 * r + 1) as u32;
        for i in 0..n {
            if i + r < n { for k in 0..4 { s[k] += line[i + r][k] } }
            if i > r { for k in 0..4 { s[k] -= line[i - r - 1][k] } }
            for k in 0..4 { d[start + i * step + k] = (s[k] / full) as u8 }
        }
    };
    for _ in 0..3 {
        for y in 0..h { run(y * w * 4, 4, w) }
        for x in 0..w { run(x * 4, w * 4, h) }
    }
}

/// A soft light in `color` around a shape, `pad` wide (also for the banner)
pub(crate) fn glow(pm: &mut Pixmap, body: &tiny_skia::Path, color: u32, pad: f32) -> Option<()> {
    let (w, h) = (pm.width(), pm.height());
    // drawn small and blurred, then made big: soft, and quick
    let k = 4.0;
    let mut g = Pixmap::new((w as f32 / k).ceil() as u32, (h as f32 / k).ceil() as u32)?;
    g.fill_path(body, &paint(rgb(color, 0.85)), FillRule::Winding, Transform::from_scale(1.0 / k, 1.0 / k), None);
    blur(&mut g, ((pad / k / 3.0).round() as usize).max(1));
    pm.draw_pixmap(0, 0, g.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, Transform::from_scale(k, k), None);
    // only around it: a see-through box stays clear
    let hole = Paint { blend_mode: tiny_skia::BlendMode::Clear, anti_alias: true, ..Default::default() };
    pm.fill_path(body, &hole, FillRule::Winding, Transform::identity(), None);
    Some(())
}

/// A picture for songs without a cover: a note on the color
fn no_cover(s: u32, c: u32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(s, s)?;
    let f = s as f32;
    let stops = vec![GradientStop::new(0.0, rgb(c, 1.0)), GradientStop::new(1.0, rgb((c >> 1) & 0x7f7f7f, 1.0))];
    let p = Paint { shader: LinearGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(f, f), stops, SpreadMode::Pad, Transform::identity())?, ..Default::default() };
    pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, f, f)?, &p, Transform::identity(), None);
    let mut b = PathBuilder::new();
    b.push_oval(tiny_skia::Rect::from_xywh(f * 0.24, f * 0.6, f * 0.2, f * 0.16)?);
    b.push_oval(tiny_skia::Rect::from_xywh(f * 0.56, f * 0.53, f * 0.2, f * 0.16)?);
    b.push_rect(tiny_skia::Rect::from_xywh(f * 0.385, f * 0.31, f * 0.055, f * 0.37)?);
    b.push_rect(tiny_skia::Rect::from_xywh(f * 0.705, f * 0.24, f * 0.055, f * 0.37)?);
    for (i, (x, y)) in [(0.385, 0.31), (0.76, 0.24), (0.76, 0.34), (0.385, 0.41)].into_iter().enumerate() { if i == 0 { b.move_to(f * x, f * y) } else { b.line_to(f * x, f * y) } }
    b.close();
    pm.fill_path(&b.finish()?, &paint(rgb(if bright(c) { 0x16161b } else { 0xffffff }, 0.92)), FillRule::Winding, Transform::identity(), None);
    Some(pm)
}

fn put(pm: &mut Pixmap, x: f32, y: f32, t: &str, st: Style, edge: bool) {
    if edge {
        let (dark, d) = (Style { color: [0, 0, 0, 255], ..st }, (st.px * 0.05).max(1.0));
        for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (d, d), (-d, d), (d, -d), (-d, -d), (0.0, d * 2.0)] { text::draw(pm, x + dx, y + dy, t, dark, 0.45) }
    }
    text::draw(pm, x, y, t, st, 1.0);
}
fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A title that is too long: drawn once, then moved
struct Long { pm: Pixmap, x: i32, y: i32, room: i32, turn: f32 }
/// A song, ready: everything that stands still, and where the rest goes
pub struct Card { base: Pixmap, long: Option<Long>, disc: Option<(Pixmap, f32, f32, f32)>, color: u32, quiet: u32, edge: bool, bars: Option<(f32, f32, f32)>, line: Option<(f32, f32, f32, f32)>, time: Option<(f32, f32, Style)>, body: (f32, f32, f32, f32) }

impl Card {
    pub fn new(s: &Song, o: &Setup) -> Option<Card> {
        let (w, h) = o.size();
        let (pad, (cw, ch)) = (o.pad(), o.card());
        let mut pm = Pixmap::new(w, h)?;
        let id = Transform::identity();
        let color = match (o.color, &s.cover) { (0, Some(c)) => accent(c), (0, None) => 0xff8a3d, (c, _) => c };
        let u = if o.shape == Shape::Tall { o.width as f32 * 0.235 } else { ch };
        let round = if o.shape == Shape::Strip { ch * 0.5 } else { u * 0.16 };
        let body = rrect(pad, pad, cw, ch, [round; 4])?;
        if pad > 0.0 {
            glow(&mut pm, &body, color, pad)?;
        }
        let mut mask = Mask::new(w, h)?;
        mask.fill_path(&body, FillRule::Winding, true, id);
        let art = match &s.cover { Some(c) => c.clone(), None => Arc::new(no_cover(256, color)?) };
        let (main, quiet) = if o.look == Look::Light && o.solid >= 0.6 { (0x16161b, 0x5d5d68) } else { (0xffffff, 0xc4c4ce) };
        match o.look {
            Look::Text => {}
            Look::Cover => {
                let mut small = Pixmap::new(48, 48)?;
                let k = 48.0 / art.width() as f32;
                small.draw_pixmap(0, 0, art.as_ref().as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, Transform::from_scale(k, k), None);
                blur(&mut small, 3);
                // without the edges, which the blur has made see-through
                let z = cw.max(ch) / 28.0;
                let t = Transform::from_scale(z, z).post_translate(pad + cw / 2.0 - 24.0 * z, pad + ch / 2.0 - 24.0 * z);
                pm.draw_pixmap(0, 0, small.as_ref(), &PixmapPaint { opacity: o.solid, quality: FilterQuality::Bicubic, ..Default::default() }, t, Some(&mask));
                pm.fill_path(&body, &paint(rgb(0x0c0c10, 0.55 * o.solid)), FillRule::Winding, id, None);
            }
            l => {
                pm.fill_path(&body, &paint(rgb(if l == Look::Light { 0xf6f6f8 } else { 0x131318 }, 0.96 * o.solid)), FillRule::Winding, id, None);
                let end = if o.shape == Shape::Tall { Point::from_xy(pad, pad + ch * 0.8) } else { Point::from_xy(pad + cw * 0.6, pad) };
                let stops = vec![GradientStop::new(0.0, rgb(color, 0.34 * o.solid)), GradientStop::new(1.0, rgb(color, 0.0))];
                if let Some(shader) = LinearGradient::new(Point::from_xy(pad, pad), end, stops, SpreadMode::Pad, id) {
                    pm.fill_path(&body, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, id, None);
                }
            }
        }
        // where everything goes
        let gap = u * 0.13;
        let strip = o.shape == Shape::Strip;
        let (ax, ay, side) = match o.shape {
            Shape::Wide => (pad + gap, pad + gap, ch - gap * 2.0),
            Shape::Strip => (pad + u * 0.1, pad + u * 0.1, ch * 0.8),
            Shape::Tall => (pad + gap, pad + gap, cw - gap * 2.0),
        };
        let (bar_w, edge) = (u * if strip { 0.5 } else { 0.24 }, o.look == Look::Text || (o.solid < 0.6 && main == 0xffffff));
        let right = pad + cw - if strip { ch * 0.42 } else { gap * 1.3 };
        let (x, mut room) = if o.shape == Shape::Tall { (ax + 1.0, side - 2.0) } else { (ax + side + u * if strip { 0.24 } else { 0.17 }, 0.0) };
        if room == 0.0 { room = right - x }
        let bars = o.bars.then(|| match o.shape {
            Shape::Wide => (right - bar_w, pad + u * if (o.line || o.time) && s.len > 0.0 { 0.35 } else { 0.43 }, bar_w),
            Shape::Strip => (right - bar_w, pad + u * 0.72, bar_w),
            Shape::Tall => (ax + side - bar_w, ay + side + u * 0.34, bar_w),
        });
        if o.bars { room -= bar_w + u * if strip { 0.25 } else { 0.12 } }
        // in the strip the time stands before the bars, with room for the longest it gets
        // the time is as readable as the title: the card is often made small in the scene, and the numbers were the first to go (0.9.1)
        let mut tiny = Style { face: Face::I8, px: u * match o.shape { Shape::Wide => 0.2, Shape::Strip => 0.31, Shape::Tall => 0.175 }, color: ink(main, 1.0), spacing: 0.0 };
        let full = text::width(&format!("{0} / {0}", clock(s.len)), tiny);
        // hours are longer: the line next to them keeps some room
        let most = if o.shape == Shape::Tall { side } else { right - x } * if strip { 0.4 } else { 0.6 };
        if full > most { tiny.px *= most / full }
        let time_w = if o.time && s.len > 0.0 { text::width(&format!("{0} / {0}", clock(s.len)), tiny) } else { 0.0 };
        let strip_time = (strip && time_w > 0.0).then(|| { let at = x + room; room -= time_w + u * 0.25; (at, pad + u * 0.6, tiny) });
        // the cover, or a record that turns
        let k = side / art.width() as f32;
        let quality = if k < 0.5 { FilterQuality::Bicubic } else { FilterQuality::Bilinear };
        let disc = if o.record || strip {
            let n = side.ceil() as u32;
            let (mut d, mut m) = (Pixmap::new(n, n)?, Mask::new(n, n)?);
            m.fill_path(&PathBuilder::from_circle(side / 2.0, side / 2.0, side / 2.0)?, FillRule::Winding, true, id);
            d.draw_pixmap(0, 0, art.as_ref().as_ref(), &PixmapPaint { quality, ..Default::default() }, Transform::from_scale(k, k), Some(&m));
            if o.record {
                for r in [0.49, 0.41, 0.33] {
                    d.stroke_path(&PathBuilder::from_circle(side / 2.0, side / 2.0, side * r)?, &paint(rgb(0, 0.28)), &tiny_skia::Stroke { width: (side * 0.012).max(1.0), ..Default::default() }, id, None);
                }
                for (r, c) in [(0.13, rgb(0x131318, 1.0)), (0.035, rgb(0xf4f4f6, 1.0))] { d.fill_path(&PathBuilder::from_circle(side / 2.0, side / 2.0, side * r)?, &paint(c), FillRule::Winding, id, None) }
                Some((d, ax, ay, side))
            } else {
                pm.draw_pixmap(ax.round() as i32, ay.round() as i32, d.as_ref(), &PixmapPaint::default(), id, None);
                None
            }
        } else {
            let mut m = Mask::new(w, h)?;
            m.fill_path(&rrect(ax, ay, side, side, [u * 0.1; 4])?, FillRule::Winding, true, id);
            pm.draw_pixmap(0, 0, art.as_ref().as_ref(), &PixmapPaint { quality, ..Default::default() }, Transform::from_scale(k, k).post_translate(ax, ay), Some(&m));
            None
        };
        let under = !strip && (o.line || o.time) && s.len > 0.0;
        let has = !s.artist.is_empty();
        let big = Style { face: Face::I8, px: u * match o.shape { Shape::Wide => 0.215, Shape::Strip => 0.33, Shape::Tall => 0.185 }, color: ink(main, 1.0), spacing: 0.0 };
        let small = Style { face: Face::I6, px: u * match o.shape { Shape::Wide => 0.165, Shape::Strip => 0.29, Shape::Tall => 0.145 }, color: ink(quiet, 1.0), spacing: 0.0 };
        let (ty, sy) = match o.shape {
            Shape::Wide if under => (pad + u * 0.315, pad + u * 0.55),
            Shape::Wide => (pad + u * if has { 0.48 } else { 0.56 }, pad + u * 0.72),
            Shape::Strip => (pad + u * 0.62, pad + u * 0.62),
            Shape::Tall => (ay + side + u * 0.3, ay + side + u * 0.52),
        };
        // the strip has everything in one line
        let line = if strip && has { format!("{}  -  {}", s.title, s.artist) } else { s.title.clone() };
        let wide = text::width(&line, big);
        let mut long = None;
        if o.scroll && wide > room {
            let gap = big.px * 2.2;
            let top = (big.px * 1.05).ceil();
            let mut p = Pixmap::new(((wide + gap).ceil() as u32).min(8000), (big.px * 1.45).ceil() as u32)?;
            put(&mut p, 2.0, top, &line, big, edge);
            long = Some(Long { pm: p, x: x as i32 - 2, y: (ty - top).round() as i32, room: room as i32, turn: wide + gap });
        } else {
            put(&mut pm, x, ty, &text::fit(&line, big, room), big, edge);
        }
        if !strip && has { put(&mut pm, x, sy, &text::fit(&s.artist, small, room), small, edge) }
        let time_w = if time_w > 0.0 { time_w + u * 0.08 } else { 0.0 };
        let (ly, lh, lw) = (if o.shape == Shape::Tall { ay + side + u * 0.72 } else { pad + u * 0.78 }, (u * 0.045).max(2.0), if o.shape == Shape::Tall { side } else { right - x });
        let time = strip_time.or((o.time && under).then_some((x + lw, ly + lh / 2.0 + tiny.px * 0.36, tiny)));
        // in the strip the line runs along the bottom
        let line = match (o.line && s.len > 0.0, strip) { (false, _) => None, (_, true) => Some((pad + ch * 0.5, pad + ch - u * 0.07, cw - ch, (u * 0.05).max(2.0))), _ => Some((x, ly, lw - time_w, lh)) };
        Some(Card { base: pm, long, disc, color: if main == 0x16161b && bright(color) { (color >> 1) & 0x7f7f7f } else { color }, quiet, edge, bars, line, time, body: (pad, pad, cw, ch) })
    }
    /// does anything move while it plays?
    pub fn moves(&self) -> bool { self.bars.is_some() || self.disc.is_some() }

    /// The picture at a moment. `t`: seconds since the card is there, `live`: 1 while it plays, towards 0 when it pauses
    pub fn frame(&self, s: &Song, at: Instant, t: f32, turned: f32, live: f32, sweep: Option<f32>) -> Option<Pixmap> {
        let mut pm = self.base.clone();
        let id = Transform::identity();
        if let Some((d, x, y, side)) = &self.disc {
            let tr = Transform::from_rotate_at(turned * 40.0 % 360.0, side / 2.0, side / 2.0).post_translate(*x, *y);
            pm.draw_pixmap(0, 0, d.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, tr, None);
        }
        if let Some(l) = &self.long {
            // stands for 2 seconds, then once around
            let speed = l.pm.height() as f32 * 1.1;
            let round = 2.0 + l.turn / speed;
            let off = ((t % round - 2.0).max(0.0) * speed) as i32;
            slide(&mut pm, l, off);
        }
        if let Some((x, y, w)) = self.bars {
            let (n, high) = (4, w * 0.95);
            let one = w / (n as f32 * 1.6 - 0.6);
            let mut b = PathBuilder::new();
            for i in 0..n {
                let f = i as f32;
                let v = ((t * (5.1 + f * 1.3) + f * 1.9).sin() * 0.5 + 0.5) * 0.6 + ((t * (8.3 - f * 0.9) + f * 4.1).sin() * 0.5 + 0.5) * 0.4;
                let h = (high * (0.14 + 0.86 * v * live)).max(one);
                b.push_path(&rrect(x + f * one * 1.6, y - h, one, h, [one / 2.0; 4])?);
            }
            pm.fill_path(&b.finish()?, &paint(rgb(self.color, 1.0)), FillRule::Winding, id, None);
        }
        let now = s.now(at);
        if let Some((x, y, w, h)) = self.line {
            pm.fill_path(&rrect(x, y, w, h, [h / 2.0; 4])?, &paint(rgb(self.quiet, 0.3)), FillRule::Winding, id, None);
            let done = w * (now / s.len).clamp(0.0, 1.0) as f32;
            if done >= 1.0 { pm.fill_path(&rrect(x, y, done.max(h), h, [h / 2.0; 4])?, &paint(rgb(self.color, 1.0)), FillRule::Winding, id, None) }
        }
        if let Some((right, y, st)) = self.time {
            let t = format!("{} / {}", clock(now), clock(s.len));
            put(&mut pm, right - text::width(&t, st), y, &t, st, self.edge);
        }
        if let Some(k) = sweep { shine(&mut pm, self.body, k) }
        Some(pm)
    }
}

/// The part of a long title that is to be seen, soft at both ends
fn slide(pm: &mut Pixmap, l: &Long, off: i32) {
    let (pw, ph, sw) = (pm.width() as i32, pm.height() as i32, l.pm.width() as i32);
    let turn = l.turn as i32;
    let soft = (l.pm.height() as i32 / 2).max(1);
    let (from, to) = (l.pm.data(), pm.data_mut());
    for y in 0..l.pm.height() as i32 {
        if y + l.y < 0 || y + l.y >= ph { continue }
        for x in 0..l.room {
            let sx = (x + off) % turn;
            if sx >= sw || x + l.x < 0 || x + l.x >= pw { continue }
            let i = ((y * sw + sx) * 4) as usize;
            if from[i + 3] == 0 { continue }
            let left = if off > 0 { (x * 255 / soft).min(255) } else { 255 };
            let a = left.min((l.room - x) * 255 / soft) as u32;
            let j = (((y + l.y) * pw + x + l.x) * 4) as usize;
            let under = 255 - from[i + 3] as u32 * a / 255;
            for k in 0..4 { to[j + k] = (from[i + k] as u32 * a / 255 + to[j + k] as u32 * under / 255).min(255) as u8 }
        }
    }
}
/// A light that runs over the card once, `k` from 0 to 1
pub(crate) fn shine(pm: &mut Pixmap, b: (f32, f32, f32, f32), k: f32) {
    let w = pm.width() as usize;
    let wide = b.3.min(b.2) * 0.45;
    let mid = b.0 - b.3 - wide + (b.2 + b.3 * 2.0 + wide * 2.0) * k;
    for y in b.1 as usize..((b.1 + b.3) as usize).min(pm.height() as usize) {
        let c = mid + (b.3 - (y as f32 - b.1)) * 0.5;
        let (x0, x1) = ((c - wide).max(b.0) as usize, ((c + wide).min(b.0 + b.2)).max(0.0) as usize);
        for x in x0..x1.min(w) {
            let p = &mut pm.data_mut()[(y * w + x) * 4..][..4];
            let add = (1.0 - ((x as f32 - c) / wide).abs()).max(0.0).powi(2) * 0.38 * p[3] as f32;
            let top = p[3];
            for v in &mut p[..3] { *v = (*v as f32 + add).min(top as f32) as u8 }
        }
    }
}
fn fade(pm: &mut Pixmap, a: f32) {
    if a >= 0.999 { return }
    let k = (a.clamp(0.0, 1.0) * 256.0) as u32;
    for v in pm.data_mut() { *v = (*v as u32 * k >> 8) as u8 }
}

pub(crate) const SWEEP: f32 = 0.9;
/// so often it is drawn while something moves
const STEP: f32 = 1.0 / 30.5;

struct State {
    setup: Setup,
    song: Option<Song>,
    card: Option<Card>,
    /// since when this song is there, and since when it is paused
    since: Instant,
    paused: Option<Instant>,
    /// to be seen, or on the way there
    there: bool,
    moving: Option<(Option<Pixmap>, Instant)>,
    /// the last whole picture, without the opacity: where a change starts
    last: Option<Pixmap>,
    live: f32,
    turned: f32,
    drawn: Option<Instant>,
    second: i64,
    dirty: bool,
    ready: Option<Pixmap>,
    tex: Option<Tex>,
    news: u64,
    example: Option<Instant>,
}
impl State {
    fn new(setup: Setup) -> State {
        let t = Instant::now();
        State { setup, song: None, card: None, since: t, paused: None, there: false, moving: None, last: None, live: 0.0, turned: 0.0, drawn: None, second: -1, dirty: true, ready: None, tex: None, news: u64::MAX, example: None }
    }
    /// What plays has changed
    fn hear(&mut self, songs: &[Song], now: Instant) {
        let new = if self.example.is_some() { Some(example(now)) } else { self.setup.rules.pick(songs, self.song.as_ref()) };
        let Some(new) = new else {
            // the player is closed or ignored now: it goes at once, with its last picture
            self.song = None;
            return;
        };
        let other = self.song.as_ref().is_none_or(|o| !o.same(&new));
        let pic = |s: &Song| s.cover.as_ref().map(|c| Arc::as_ptr(c) as usize);
        let redraw = other || self.card.is_none() || self.song.as_ref().is_some_and(|o| pic(o) != pic(&new) || (o.len > 0.0) != (new.len > 0.0));
        if other { self.since = now }
        if new.playing { self.paused = None } else if self.paused.is_none() || other { self.paused = Some(now) }
        if redraw {
            self.card = Card::new(&new, &self.setup);
            if other && self.there { self.moving = Some((self.last.clone(), now)) }
        }
        self.song = Some(new);
        self.dirty = true;
    }
    fn wanted(&self, now: Instant) -> bool {
        let gone = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
        let Some(s) = &self.song else { return false };
        if self.example.is_some() { return true }
        // paused before it was ever seen (Studio just started): nothing to show
        if !s.playing && !self.there && self.setup.hide.is_some() { return false }
        !(self.setup.hide.zip(self.paused).is_some_and(|(h, p)| gone(p) >= h)) && (self.setup.show == 0.0 || gone(self.since) < self.setup.show)
    }
    fn step(&mut self, now: Instant) {
        if self.example.is_some_and(|e| now.saturating_duration_since(e).as_secs() >= 10) { self.example = None; self.news = u64::MAX }
        let want = self.wanted(now);
        if want != self.there {
            self.there = want;
            self.moving = Some((if want { None } else { self.last.take() }, now));
            self.dirty = true;
        }
        let gone = self.drawn.map_or(1.0, |d| now.saturating_duration_since(d).as_secs_f32());
        let playing = self.song.as_ref().is_some_and(|s| s.playing);
        let change = self.moving.as_ref().map(|m| now.saturating_duration_since(m.1).as_secs_f32() / self.setup.speed);
        let (mut moves, mut second) = (false, self.second);
        if let (true, Some(s), Some(c)) = (self.there, &self.song, &self.card) {
            let lit = now.saturating_duration_since(self.since).as_secs_f32() < SWEEP + self.setup.speed + 0.2 && self.setup.sweep;
            moves = (c.moves() && (playing || self.live > 0.0)) || c.long.is_some() || lit;
            if c.line.is_some() || c.time.is_some() { second = s.now(now) as i64 }
        }
        if !(self.dirty || change.is_some() || (moves && gone >= STEP) || second != self.second) { return }
        (self.second, self.dirty, self.drawn) = (second, false, Some(now));
        let gone = gone.min(0.1);
        self.live = if playing { (self.live + gone * 3.0).min(1.0) } else { (self.live - gone * 3.0).max(0.0) };
        self.turned += gone * self.live;
        let t = now.saturating_duration_since(self.since).as_secs_f32();
        let pic = match (self.there, &self.song, &self.card) {
            (true, Some(s), Some(c)) => {
                let k = (t - self.setup.speed) / SWEEP;
                c.frame(s, now, t, self.turned, self.live, (self.setup.sweep && (0.0..1.0).contains(&k)).then_some(k))
            }
            _ => None,
        };
        let out = match (&self.moving, change) {
            (Some((from, _)), Some(k)) if k < 1.0 => between(from.as_ref(), pic.as_ref(), self.setup.change, k),
            _ => { self.moving = None; pic.clone() }
        };
        if pic.is_some() { self.last = pic }
        let (w, h) = self.setup.size();
        let Some(mut out) = out.or_else(|| Pixmap::new(w, h)) else { return };
        fade(&mut out, self.setup.opacity);
        self.ready = Some(out);
    }
    fn set(&mut self, new: Setup, now: Instant) {
        if new == self.setup { return }
        let (rules, show) = (new.rules != self.setup.rules, new.change != self.setup.change || new.speed != self.setup.speed);
        let look = Setup { opacity: self.setup.opacity, hide: self.setup.hide, show: self.setup.show, change: self.setup.change, speed: self.setup.speed, rules: self.setup.rules.clone(), ..new.clone() } != self.setup;
        self.setup = new;
        if look {
            self.card = self.song.as_ref().and_then(|s| Card::new(s, &self.setup));
            (self.last, self.moving) = (None, None);
        }
        // another transition: show it at once
        if show && self.there { self.moving = Some((self.last.clone(), now)) }
        if rules { self.news = u64::MAX }
        self.dirty = true;
    }
}

/// A song that doesn't exist, to set everything up while nothing plays
pub fn example(now: Instant) -> Song {
    Song { app: "Example".into(), site: String::new(), title: "Example song".into(), artist: "Your music shows up here".into(), playing: true, pos: 62.0, len: 185.0, rate: 1.0, at: now, cover: None }
}

struct Source { state: Mutex<State>, watch: Arc<Watch>, me: usize, seen: Mutex<Instant> }
unsafe fn source<'a>(data: *mut c_void) -> Option<&'a Source> { (data as *const Source).as_ref() }

unsafe fn read(settings: *mut c_void) -> Setup {
    let api = obs::api();
    let int = |k: &CStr| (api.obs_data_get_int)(settings, k.as_ptr());
    let on = |k: &CStr| (api.obs_data_get_bool)(settings, k.as_ptr());
    let text = |k: &CStr| { let p = (api.obs_data_get_string)(settings, k.as_ptr()); if p.is_null() { Vec::new() } else { songs::list(&CStr::from_ptr(p).to_string_lossy()) } };
    let nth = |k: &CStr, n: usize| (int(k).max(0) as usize).min(n - 1);
    let mut ignore = text(c"ignore");
    for (k, _, e) in SITES { if on(k) { ignore.push(e.into()) } }
    Setup {
        shape: SHAPES[nth(c"shape", SHAPES.len())].1, look: LOOKS[nth(c"look", LOOKS.len())].1, color: COLORS[nth(c"color", COLORS.len())].1,
        width: int(c"width").clamp(240, 1600) as u32,
        opacity: 1.0 - int(c"see_through_all").clamp(0, 95) as f32 / 100.0, solid: 1.0 - int(c"see_through").clamp(0, 100) as f32 / 100.0,
        glow: on(c"glow"), bars: on(c"bars"), record: on(c"record"), sweep: on(c"sweep"), scroll: on(c"scroll"), line: on(c"line"), time: on(c"time"),
        change: CHANGES[nth(c"change", CHANGES.len())].1, speed: int(c"speed").clamp(200, 2000) as f32 / 1000.0,
        hide: on(c"hide").then(|| int(c"hide_after").clamp(0, 600) as f32), show: int(c"show_for").clamp(0, 600) as f32,
        rules: Rules { ignore, only: text(c"only"), words: text(c"words") },
    }
}
const SITES: [(&CStr, &CStr, &str); 3] = [(c"no_twitch", c"Ignore Twitch", "twitch.tv"), (c"no_kick", c"Ignore Kick", "kick.com"), (c"no_youtube", c"Ignore YouTube videos (YouTube Music still shows)", "youtube.com")];

unsafe extern "C" fn name(_: *mut c_void) -> *const c_char { c"Music playing now (native)".as_ptr() }
unsafe extern "C" fn create(settings: *mut c_void, me: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        Box::into_raw(Box::new(Source { state: Mutex::new(State::new(read(settings))), watch: songs::watch(), me: me as usize, seen: Mutex::new(Instant::now()) })) as *mut c_void
    })).unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| if let Some(s) = source(data) {
        let new = read(settings);
        if let Ok(mut st) = s.state.lock() { st.set(new, Instant::now()) }
    }));
}
unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() { return }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = Box::from_raw(data as *mut Source);
        let api = obs::api();
        let tex = s.state.lock().ok().and_then(|mut st| st.tex.take());
        if let Some(t) = tex {
            (api.obs_enter_graphics)();
            (api.gs_texture_destroy)(t.tex);
            (api.obs_leave_graphics)();
        }
    }));
}
unsafe fn size(data: *mut c_void) -> (u32, u32) { source(data).and_then(|s| s.state.lock().ok().map(|s| s.setup.size())).unwrap_or((0, 0)) }
unsafe extern "C" fn width_of(data: *mut c_void) -> u32 { size(data).0 }
unsafe extern "C" fn height_of(data: *mut c_void) -> u32 { size(data).1 }
unsafe extern "C" fn defaults(settings: *mut c_void) {
    let api = obs::api();
    for (k, v) in [(c"shape", 0), (c"look", 0), (c"color", 0), (c"width", 560), (c"see_through_all", 0), (c"see_through", 0), (c"change", 0), (c"speed", 600), (c"hide_after", 5), (c"show_for", 0)] { (api.obs_data_set_default_int)(settings, k.as_ptr(), v) }
    for k in [c"glow", c"bars", c"sweep", c"scroll", c"line", c"time", c"hide", c"no_twitch", c"no_kick"] { (api.obs_data_set_default_bool)(settings, k.as_ptr(), true) }
}
unsafe extern "C" fn show_example(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    let _ = catch_unwind(AssertUnwindSafe(|| if let Some(Ok(mut st)) = source(data).map(|s| s.state.lock()) { st.example = Some(Instant::now()); st.news = u64::MAX }));
    false
}
/// Writes the site (or the player, when the site isn't known) of the song that is there into the ignore field
unsafe extern "C" fn ignore_this(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(s) = source(data) else { return false };
        // the lock is given back before OBS calls update()
        let Some(what) = s.state.lock().ok().filter(|st| st.example.is_none()).and_then(|st| st.song.as_ref().map(|s| if s.site.is_empty() { s.app.clone() } else { s.site.clone() })) else { return false };
        let (api, me) = (obs::api(), s.me as *mut c_void);
        let set = (api.obs_source_get_settings)(me);
        if set.is_null() { return false }
        let old = (api.obs_data_get_string)(set, c"ignore".as_ptr());
        let old = if old.is_null() { String::new() } else { CStr::from_ptr(old).to_string_lossy().trim().trim_end_matches(',').to_string() };
        let new = CString::new(if old.is_empty() { what } else { format!("{old}, {what}") }).unwrap_or_default();
        (api.obs_data_set_string)(set, c"ignore".as_ptr(), new.as_ptr());
        (api.obs_source_update)(me, set);
        (api.obs_data_release)(set);
        true
    })).unwrap_or(false)
}
unsafe extern "C" fn properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let api = obs::api();
        let all = (api.obs_properties_create)();
        let group = |k: &CStr, label: &CStr| { let g = (api.obs_properties_create)(); (api.obs_properties_add_group)(all, k.as_ptr(), label.as_ptr(), obs::OBS_GROUP_NORMAL, g); g };
        let list = |p, k: &CStr, label: &CStr, names: &mut dyn Iterator<Item = &'static CStr>| {
            let l = (api.obs_properties_add_list)(p, k.as_ptr(), label.as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
            for (i, n) in names.enumerate() { (api.obs_property_list_add_int)(l, n.as_ptr(), i as i64); }
        };
        let tick = |p, k: &CStr, label: &CStr| { (api.obs_properties_add_bool)(p, k.as_ptr(), label.as_ptr()); };
        let slide = |p, k: &CStr, label: &CStr, a, b, s| { (api.obs_properties_add_int_slider)(p, k.as_ptr(), label.as_ptr(), a, b, s); };
        let write = |p, k: &CStr, label: &CStr, kind| { (api.obs_properties_add_text)(p, k.as_ptr(), label.as_ptr(), kind); };
        (api.obs_properties_add_button)(all, c"example".as_ptr(), c"Show an example for 10 seconds".as_ptr(), show_example);
        let p = group(c"g_look", c"Look");
        list(p, c"shape", c"Shape", &mut SHAPES.iter().map(|c| c.0));
        list(p, c"look", c"Background", &mut LOOKS.iter().map(|c| c.0));
        list(p, c"color", c"Color", &mut COLORS.iter().map(|c| c.0));
        slide(p, c"width", c"Size", 240, 1600, 10);
        slide(p, c"see_through_all", c"Transparency of everything (%)", 0, 95, 1);
        slide(p, c"see_through", c"Transparency of the background (%)", 0, 100, 1);
        let p = group(c"g_effects", c"Effects");
        for (k, l) in [(c"glow", c"Glow around it"), (c"bars", c"Moving bars while it plays"), (c"record", c"Cover turns like a record"), (c"sweep", c"Light runs over it at a new song"), (c"scroll", c"Long titles scroll"), (c"line", c"Progress line"), (c"time", c"Time: where the song is and how long it goes")] { tick(p, k, l) }
        list(p, c"change", c"Comes and goes with", &mut CHANGES.iter().map(|c| c.0));
        slide(p, c"speed", c"Length of that (ms)", 200, 2000, 50);
        let p = group(c"g_hide", c"Hide by itself");
        tick(p, c"hide", c"Hide when the music is paused");
        slide(p, c"hide_after", c"after (seconds)", 0, 120, 1);
        slide(p, c"show_for", c"Only show a new song for (seconds, 0 = all the time)", 0, 120, 1);
        let p = group(c"g_ignore", c"Ignore");
        for (k, l, _) in SITES { tick(p, k, l) }
        write(p, c"ignore", c"Also ignore these sites and apps", obs::OBS_TEXT_DEFAULT);
        (api.obs_properties_add_button)(p, c"ignore_this".as_ptr(), c"Ignore what is shown right now".as_ptr(), ignore_this);
        write(p, c"words", c"Ignore titles and artists with", obs::OBS_TEXT_DEFAULT);
        write(p, c"only", c"Only show these (empty = everything)", obs::OBS_TEXT_DEFAULT);
        write(p, c"hint", c"Separate with commas: soundcloud.com, VLC. Some browsers don't say which site plays; then use the browser's name or words from the title.", obs::OBS_TEXT_INFO);
        all
    }).unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn tick(data: *mut c_void, _: f32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(s) = source(data) else { return };
        let Ok(mut st) = s.state.lock() else { return };
        let now = Instant::now();
        let news = s.watch.news.load(Ordering::Acquire);
        if news != st.news { st.news = news; st.hear(&s.watch.songs(), now) }
        // in a scene that nobody sees: nothing is drawn
        if s.seen.lock().is_ok_and(|t| now.saturating_duration_since(*t) < Duration::from_millis(500)) { st.step(now) } else { st.dirty = true }
    }));
}
unsafe extern "C" fn render(data: *mut c_void, _: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(s) = source(data) else { return };
        if let Ok(mut t) = s.seen.lock() { *t = Instant::now() }
        let Ok(mut st) = s.state.lock() else { return };
        if let Some(pm) = st.ready.take() { Tex::upload(&mut st.tex, &pm) }
        if let Some(t) = &st.tex { crate::draw_texture(t, 0.0, 0.0) }
    }));
}
pub fn register() {
    crate::register_source(c"floppa_music", obs::OBS_ICON_TYPE_TEXT, crate::Calls { name, create, destroy, width: width_of, height: height_of, defaults, properties, update, tick, render });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::songs::tests::song;
    fn after(t: Instant, s: f32) -> Instant { t + Duration::from_secs_f32(s) }
    /// runs the clock in 60 steps a second and says whether anything is to be seen at the end
    fn run(s: &mut State, t: Instant, a: f32, b: f32) -> bool {
        for i in (a * 60.0) as u32..=(b * 60.0) as u32 { s.step(after(t, i as f32 / 60.0)) }
        s.ready.as_ref().unwrap().data().iter().any(|v| *v > 0)
    }
    #[test]
    fn hides_when_paused_and_comes_back() {
        let t = Instant::now();
        let mut s = State::new(Setup::default());
        s.hear(&[], t);
        assert!(!run(&mut s, t, 0.0, 0.1));
        let mut a = song("Spotify", "", "Song", "A", true);
        s.hear(&[a.clone()], t);
        assert!(run(&mut s, t, 0.1, 2.0));
        a.playing = false;
        s.hear(&[a.clone()], after(t, 2.0));
        assert!(run(&mut s, t, 2.0, 6.9), "still there before the 5 seconds are over");
        assert!(!run(&mut s, t, 6.9, 8.0), "hidden");
        s.ready = None;
        for i in 0..120 { s.step(after(t, 9.0 + i as f32 / 60.0)) }
        assert!(s.ready.is_none(), "hidden costs nothing");
        a.playing = true;
        s.hear(&[a], after(t, 12.0));
        assert!(run(&mut s, t, 12.0, 13.0));
        s.hear(&[], after(t, 13.0)); // the player is closed
        assert!(!run(&mut s, t, 13.0, 14.0));
    }
    #[test]
    fn only_for_a_while_and_again_for_the_next_song() {
        let t = Instant::now();
        let mut s = State::new(Setup { show: 3.0, ..Default::default() });
        s.hear(&[song("Spotify", "", "One", "A", true)], t);
        assert!(run(&mut s, t, 0.0, 2.9) && !run(&mut s, t, 2.9, 4.0));
        s.hear(&[song("Spotify", "", "Two", "A", true)], after(t, 5.0));
        assert!(run(&mut s, t, 5.0, 6.0));
        // ignored from now on
        s.set(Setup { rules: Rules { ignore: vec!["spotify".into()], ..Default::default() }, ..s.setup.clone() }, after(t, 6.0));
        assert_eq!(s.news, u64::MAX);
        s.hear(&[song("Spotify", "", "Two", "A", true)], after(t, 6.0));
        assert!(!run(&mut s, t, 6.0, 7.0));
    }
    #[test]
    fn transparency() {
        let t = Instant::now();
        let most = |o: Setup| { let mut s = State::new(o); s.hear(&[song("Spotify", "", "Song", "A", true)], t); run(&mut s, t, 0.0, 2.0); s.ready.unwrap().data().chunks(4).map(|c| c[3]).max().unwrap() };
        assert_eq!(most(Setup::default()), 255);
        assert!((125..=130).contains(&most(Setup { opacity: 0.5, ..Default::default() })));
        assert_eq!(most(Setup { solid: 0.0, ..Default::default() }), 255, "cover and letters stay");
    }
    #[test]
    fn draws_only_when_needed() {
        let t = Instant::now();
        let mut s = State::new(Setup { bars: false, sweep: false, ..Default::default() });
        s.hear(&[song("Spotify", "", "Song", "A", true)], t);
        run(&mut s, t, 0.0, 2.0);
        let mut n = 0;
        for i in 0..600 { s.ready = None; s.step(after(t, 2.0 + i as f32 / 60.0)); n += s.ready.is_some() as u32 }
        assert!((9..=11).contains(&n), "once a second for the line, not {n}");
    }
    #[test]
    fn any_song_fits_anything() {
        let mut odd = song("x", "", &"W".repeat(200), &"ばんど ".repeat(30), true);
        for (_, shape) in SHAPES { for (_, look) in LOOKS { for width in [240, 560, 1600] { for more in [false, true] {
            odd.len = if more { 9e6 } else { 0.0 };
            let o = Setup { shape, look, width, record: more, time: more, scroll: more, glow: more, solid: if more { 0.0 } else { 1.0 }, ..Default::default() };
            let f = Card::new(&odd, &o).unwrap().frame(&odd, odd.at, 7.0, 3.0, 1.0, Some(0.5)).unwrap();
            assert_eq!((f.width(), f.height()), o.size());
            assert!(f.pixels().iter().all(|p| p.red() <= p.alpha() && p.green() <= p.alpha()));
        } } } }
    }
}
