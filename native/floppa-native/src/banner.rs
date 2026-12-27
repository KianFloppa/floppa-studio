//! "Banner: sponsor or reminder (native)": a short strip for below the camera that takes turns between messages, for example
//! "Sponsored by finals-data.app" and "Don't forget to drop a sub", with a smooth change between them. Only there when it is added
//! as a source. Each message is one picture, drawn once; new pictures are only made while two messages change places.
use crate::draw::rrect;
use crate::text::{self, Face, Style};
use crate::{obs, Tex};
use std::ffi::{c_char, c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::Instant;
use tiny_skia::{Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Point, SpreadMode, Transform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon { Board, Star, Heart, Dot }

#[derive(Clone, PartialEq, Debug)]
pub struct Message { pub small: String, pub big: String, pub color: u32, pub icon: Icon, pub picture: String, pub ad: bool }

const RED: u32 = 0xff3b4e;
const PURPLE: u32 = 0xa970ff;
/// the color list in the settings
const COLORS: [(&CStr, u32); 8] = [(c"Red", RED), (c"Purple", PURPLE), (c"Gold", 0xffc83d), (c"Green", 0x3ddc84), (c"Blue", 0x5aa9ff), (c"Pink", 0xff6fb5), (c"Orange", 0xff8a3d), (c"White", 0xf4f4f6)];
const ADS: [(&CStr, &str); 5] = [(c"No label", ""), (c"Ad", "AD"), (c"Anzeige", "ANZEIGE"), (c"Werbung", "WERBUNG"), (c"Paid promotion", "PAID PROMOTION")];

/// The messages that come with it: (key in the settings, name there, message)
fn presets() -> [(&'static CStr, &'static CStr, Message); 4] {
    let m = |small: &str, big: &str, color, icon, ad| Message { small: small.into(), big: big.into(), color, icon, picture: String::new(), ad };
    [
        (c"p_sponsor", c"Sponsored by finals-data.app", m("Sponsored by", "finals-data.app", RED, Icon::Board, true)),
        (c"p_sub", c"Don't forget to drop a sub", m("Enjoying the stream?", "Don't forget to drop a sub", PURPLE, Icon::Star, false)),
        (c"p_follow", c"New here? Drop a follow", m("New here?", "Drop a follow, it's free", 0x3ddc84, Icon::Heart, false)),
        (c"p_like", c"Watching on YouTube? Leave a like", m("Watching on YouTube?", "Leave a like", RED, Icon::Heart, false)),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change { SlideUp, SlideLeft, Fade, Wipe, Flip, Pop }
pub const CHANGES: [(&CStr, Change); 6] = [
    (c"Slide up", Change::SlideUp), (c"Slide sideways", Change::SlideLeft), (c"Fade", Change::Fade), (c"Wipe", Change::Wipe), (c"Flip", Change::Flip), (c"Pop", Change::Pop),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { Dark, Color, Light, Text }
const LOOKS: [(&CStr, Look); 4] = [(c"Dark", Look::Dark), (c"In the message's color", Look::Color), (c"Light", Look::Light), (c"Only text", Look::Text)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape { Wide, Fit, Compact, Tall }
/// In this order in the settings. Dynamic is the default since 0.8.1; before, every banner was wide
pub const SHAPES: [(&CStr, Shape); 4] = [
    (c"Wide: always the same width", Shape::Wide), (c"Dynamic: only as wide as its text", Shape::Fit),
    (c"Compact: dynamic, text in two lines", Shape::Compact), (c"Tall: everything under each other", Shape::Tall),
];
/// Where a message narrower than the widest one stands: 0 left, 0.5 middle, 1 right
const SIDES: [(&CStr, f32); 3] = [(c"In the middle", 0.5), (c"Left", 0.0), (c"Right", 1.0)];

#[derive(Clone, PartialEq)]
struct Setup {
    messages: Vec<Message>,
    look: Look,
    /// how solid the box is: 1 as always, 0 only the letters, the icon and the edge
    solid: f32,
    shape: Shape,
    side: f32,
    ad: usize,
    width: u32,
    /// None: a different one each time
    change: Option<Change>,
    speed: f32,
    stay: f32,
    /// hidden between two messages for this long; 0: always something there
    pause: f32,
}

pub(crate) fn rgb(c: u32, a: f32) -> Color { Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0).round() as u8) }
pub(crate) fn ink(c: u32) -> [u8; 4] { [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255] }
pub(crate) fn bright(c: u32) -> bool { 299 * ((c >> 16) & 255) + 587 * ((c >> 8) & 255) + 114 * (c & 255) > 150_000 }

/// How high a strip is. For the other shapes this is the measure for everything: the same number gives the same size of text
pub fn height(width: u32) -> u32 { (width as f32 * 0.16).round() as u32 }
/// No picture gets bigger than this, however long somebody's own message is
const MOST: f32 = 1920.0;

fn icon(pm: &mut Pixmap, icon: Icon, x: f32, y: f32, s: f32, c: Color) {
    let mut b = PathBuilder::new();
    match icon {
        Icon::Board => for (i, h) in [(0.0, 0.62), (1.0, 0.95), (2.0, 0.4)] {
            if let Some(r) = rrect(x + i * s * 0.36, y + s * (1.0 - h), s * 0.28, s * h, [s * 0.07, s * 0.07, 0.0, 0.0]) { b.push_path(&r) }
        },
        Icon::Star => for i in 0..10 {
            let (r, a) = (if i % 2 == 0 { 0.54 } else { 0.24 }, (i as f32 * 36.0 - 90.0).to_radians());
            let (px, py) = (x + s * (0.5 + r * a.cos()), y + s * (0.54 + r * a.sin()));
            if i == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        },
        Icon::Heart => {
            b.move_to(x + s * 0.5, y + s * 0.96);
            b.cubic_to(x - s * 0.22, y + s * 0.46, x + s * 0.08, y - s * 0.12, x + s * 0.5, y + s * 0.27);
            b.cubic_to(x + s * 0.92, y - s * 0.12, x + s * 1.22, y + s * 0.46, x + s * 0.5, y + s * 0.96);
        }
        Icon::Dot => b.push_circle(x + s * 0.5, y + s * 0.5, s * 0.3),
    }
    if icon == Icon::Star || icon == Icon::Heart { b.close() }
    if let Some(p) = b.finish() {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(c);
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// The colors of a look: background, big line, small line, icon
pub(crate) fn colors(look: Look, c: u32) -> (u32, u32, u32, u32) {
    match look {
        Look::Dark => (0x131318, 0xf4f4f6, 0xa6a6b0, c),
        Look::Light => (0xf6f6f8, 0x16161b, 0x5d5d68, c),
        Look::Color if bright(c) => (c, 0x141418, 0x33333b, 0x141418),
        Look::Color => (c, 0xffffff, 0xf0f0f4, 0xffffff),
        Look::Text => (0, 0xffffff, 0xe2e2e8, c),
    }
}

/// The box behind a message. `u` is the measure. The color comes in softly from the left (or the top), with a solid edge
pub(crate) fn ground(w: u32, h: u32, u: f32, look: Look, color: u32, from_top: bool, solid: f32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    if look == Look::Text { return Some(pm) }
    let (id, fw, fh) = (Transform::identity(), w as f32, h as f32);
    let body = rrect(0.0, 0.0, fw, fh, [u * 0.2; 4])?;
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(rgb(colors(look, color).0, 0.96 * solid));
    pm.fill_path(&body, &paint, FillRule::Winding, id, None);
    if look != Look::Color {
        let mut mask = Mask::new(w, h)?;
        mask.fill_path(&body, FillRule::Winding, true, id);
        let (gw, gh, end) = if from_top { (fw, fh * 0.55, Point::from_xy(0.0, fh * 0.55)) } else { (fw * 0.55, fh, Point::from_xy(fw * 0.55, 0.0)) };
        let stops = vec![GradientStop::new(0.0, rgb(color, 0.34 * solid)), GradientStop::new(1.0, rgb(color, 0.0))];
        if let Some(g) = LinearGradient::new(Point::from_xy(0.0, 0.0), end, stops, SpreadMode::Pad, id) {
            let glow = Paint { shader: g, ..Default::default() };
            pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, gw, gh)?, &glow, id, Some(&mask));
        }
        paint.set_color(rgb(color, 1.0));
        let edge = u * 0.075;
        pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, if from_top { fw } else { edge }, if from_top { edge } else { fh })?, &paint, id, Some(&mask));
    }
    Some(pm)
}

/// The logo or the icon of a message, and how big it is drawn
pub(crate) struct Sign { picture: Option<Pixmap>, pub w: f32, pub h: f32 }
impl Sign {
    pub fn new(m: &Message, icon: f32, box_h: f32, most: f32) -> Sign {
        match picture(&m.picture) {
            Some(p) => {
                let k = (box_h / p.height() as f32).min(most / p.width() as f32);
                Sign { w: p.width() as f32 * k, h: p.height() as f32 * k, picture: Some(p) }
            }
            None => Sign { picture: None, w: icon, h: icon },
        }
    }
    pub fn draw(&self, pm: &mut Pixmap, m: &Message, x: f32, y: f32, color: u32) {
        match &self.picture {
            Some(p) => {
                let k = self.w / p.width() as f32;
                let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
                pm.draw_pixmap(0, 0, p.as_ref(), &paint, Transform::from_scale(k, k).post_translate(x, y), None);
            }
            None => icon(pm, m.icon, x, y, self.w, rgb(color, 1.0)),
        }
    }
    /// room to the text next to it
    pub fn gap(&self, u: f32) -> f32 { u * if self.picture.is_some() { 0.26 } else { 0.3 } }
}

/// One message as a wide strip. `ad`: the small word in the corner, for messages that are advertising
pub fn card(m: &Message, look: Look, ad: &str, width: u32, solid: f32) -> Option<Pixmap> {
    let h = height(width) as f32;
    strip(m, look, ad, width, height(width), &Sign::new(m, h * 0.5, h * 0.68, width as f32 * 0.3), solid)
}

pub(crate) fn big_px(u: f32, two: bool) -> f32 { u * if two { 0.46 } else { 0.56 } }

/// The look the letters are drawn in: with a shadow, as without a box, when light letters stand on a box one can see through
pub(crate) fn letters(look: Look, color: u32, solid: f32) -> Look { if solid < 0.6 && bright(colors(look, color).1) { Look::Text } else { look } }

fn strip(m: &Message, look: Look, ad: &str, width: u32, high: u32, sign: &Sign, solid: f32) -> Option<Pixmap> {
    let (w, h) = (width as f32, high as f32);
    let mut pm = ground(width, high, h, look, m.color, false, solid)?;
    let (_, big_c, small_c, mark) = colors(look, m.color);
    let side = h * 0.3;
    let look = letters(look, m.color, solid);
    sign.draw(&mut pm, m, side, (h - sign.h) / 2.0, mark);
    let x = side + sign.w + sign.gap(h);
    let room = w - x - side;
    let mut small_room = room;
    if m.ad && !ad.is_empty() {
        let st = Style { face: Face::I6, px: h * 0.125, color: ink(small_c), spacing: h * 0.012 };
        let tw = text::width(ad, st);
        put(&mut pm, w - side * 0.7 - tw, h * 0.23, ad, st, look);
        small_room -= tw + h * 0.1;
    }
    let two = !m.small.trim().is_empty();
    // the big line gets smaller before it gets cut
    let mut big = Style { face: Face::B, px: big_px(h, two), color: ink(big_c), spacing: 0.0 };
    let wide = text::width(&m.big, big);
    if wide > room { big.px *= (room / wide).max(0.55) }
    let line = text::fit(&m.big, big, room);
    if two {
        let st = Style { face: Face::I6, px: h * 0.165, color: ink(small_c), spacing: h * 0.004 };
        put(&mut pm, x, h * 0.345, &text::fit(&m.small, st, small_room), st, look);
        put(&mut pm, x, h * 0.62 + big.px * 0.36, &line, big, look);
    } else {
        put(&mut pm, x, h * 0.5 + big.px * 0.35, &line, big, look);
    }
    Some(pm)
}

/// The same strip, only as wide as its text needs it
fn fitted(m: &Message, look: Look, ad: &str, u: f32, solid: f32) -> Option<Pixmap> {
    let sign = Sign::new(m, u * 0.5, u * 0.68, u * 2.2);
    let two = !m.small.trim().is_empty();
    let mut need = text::width(&m.big, Style { face: Face::B, px: big_px(u, two), color: [0; 4], spacing: 0.0 });
    let mut first = if two { text::width(&m.small, Style { face: Face::I6, px: u * 0.165, color: [0; 4], spacing: u * 0.004 }) } else { 0.0 };
    if m.ad && !ad.is_empty() { first += text::width(ad, Style { face: Face::I6, px: u * 0.125, color: [0; 4], spacing: u * 0.012 }) + u * 0.16 }
    need = need.max(first) + 2.0;
    let w = (u * 0.6 + sign.w + sign.gap(u) + need).ceil().min(MOST) as u32;
    strip(m, look, ad, w, u.round() as u32, &sign, solid)
}

/// Breaks a text into so many lines that are about equally long: no single word alone in the last one
fn balanced(t: &str, st: Style, lines: usize) -> Vec<String> {
    let words: Vec<&str> = t.split_whitespace().take(40).collect();
    let lines = lines.min(words.len()).max(1);
    let wide = |a: usize, b: usize| text::width(&words[a..b].join(" "), st);
    let mut best = (f32::MAX, vec![0, words.len()]);
    match lines {
        2 => for a in 1..words.len() {
            let w = wide(0, a).max(wide(a, words.len()));
            if w < best.0 { best = (w, vec![0, a, words.len()]) }
        },
        3 => for a in 1..words.len() - 1 {
            for b in a + 1..words.len() {
                let w = wide(0, a).max(wide(a, b)).max(wide(b, words.len()));
                if w < best.0 { best = (w, vec![0, a, b, words.len()]) }
            }
        },
        _ => {}
    }
    best.1.windows(2).map(|c| words[c[0]..c[1]].join(" ")).collect()
}

/// A message in a box of its own: icon left and two lines of text (Compact), or everything under each other (Tall)
struct Block { sign: Sign, small: Style, big: Style, label: Style, lines: Vec<String>, ad: String, tall: bool, u: f32, text_w: f32, w: f32, h: f32 }
impl Block {
    fn new(m: &Message, look: Look, ad: &str, u: f32, tall: bool) -> Block {
        let (_, big_c, small_c, _) = colors(look, m.color);
        let sign = if tall { Sign::new(m, u * 0.62, u * 1.1, u * 2.4) } else { Sign::new(m, u * 0.62, u * 0.95, u * 1.8) };
        let small = Style { face: Face::I6, px: u * 0.165, color: ink(small_c), spacing: u * 0.004 };
        let label = Style { face: Face::I6, px: u * 0.125, color: ink(small_c), spacing: u * 0.012 };
        let mut big = Style { face: Face::B, px: u * 0.4, color: ink(big_c), spacing: 0.0 };
        let widest = |l: &[String], st: Style| l.iter().map(|t| text::width(t, st)).fold(0.0, f32::max);
        let mut lines = balanced(&m.big, big, 2);
        // short enough for one line next to what is there anyway: "Leave a like"
        let one = balanced(&m.big, big, 1);
        if widest(&one, big) <= widest(&lines, big).max(text::width(m.small.trim(), small)).max(u * 1.8) + u * 0.15 { lines = one }
        if tall && widest(&lines, big) > u * 2.6 { lines = balanced(&m.big, big, 3) }
        let most = if tall { u * 5.0 } else { MOST - u * 3.2 };
        let wide = widest(&lines, big);
        if wide > most { big.px *= (most / wide).max(0.55) }
        for l in &mut lines { *l = text::fit(l, big, most) }
        let ad = if m.ad { ad.to_string() } else { String::new() };
        let label_w = if ad.is_empty() { 0.0 } else { text::width(&ad, label) };
        // the small line doesn't make the box wider than it has to be, but it is not cut either
        let mut first = text::width(m.small.trim(), small);
        if !tall && !ad.is_empty() { first += label_w + u * 0.16 }
        let text_w = widest(&lines, big).max(first.min(most)).max(if tall { label_w } else { 0.0 }) + 2.0;
        let has_small = !m.small.trim().is_empty();
        let text_h = lines.len() as f32 * big.px * 1.12 + if has_small || (!tall && !ad.is_empty()) { u * 0.27 } else { 0.0 };
        let (w, h) = if tall {
            (text_w.max(sign.w).max(u * 1.6) + u * 0.6, u * 0.36 + sign.h + u * 0.2 + text_h + if ad.is_empty() { 0.0 } else { u * 0.24 } + u * 0.26)
        } else {
            (u * 0.6 + sign.w + sign.gap(u) + text_w, (text_h.max(sign.h) + u * 0.4).max(u))
        };
        Block { sign, small, big, label, lines, ad, tall, u, text_w, w, h }
    }
    /// Drawn into a box that may be bigger than needed: every tall message has the same size
    fn draw(&self, m: &Message, look: Look, w: f32, h: f32, solid: f32) -> Option<Pixmap> {
        let (w, h, u) = (w.ceil().min(MOST), h.ceil().min(MOST), self.u);
        let mut pm = ground(w as u32, h as u32, u, look, m.color, self.tall, solid)?;
        let mark = colors(look, m.color).3;
        let look = letters(look, m.color, solid);
        let small = m.small.trim();
        let step = self.big.px * 1.12;
        let (mut y, x);
        if self.tall {
            y = (h - self.h) / 2.0 + u * 0.36;
            self.sign.draw(&mut pm, m, (w - self.sign.w) / 2.0, y, mark);
            y += self.sign.h + u * 0.2;
            x = None;
        } else {
            self.sign.draw(&mut pm, m, u * 0.3, (h - self.sign.h) / 2.0, mark);
            y = (h - (self.lines.len() as f32 * step + if small.is_empty() && self.ad.is_empty() { 0.0 } else { u * 0.27 })) / 2.0;
            x = Some(u * 0.3 + self.sign.w + self.sign.gap(u));
        }
        let at = |t: &str, st: Style| x.unwrap_or_else(|| (w - text::width(t, st)) / 2.0);
        if !self.tall && !self.ad.is_empty() { put(&mut pm, w - u * 0.24 - text::width(&self.ad, self.label), y + self.small.px * 0.9, &self.ad, self.label, look) }
        if !small.is_empty() {
            let line = text::fit(small, self.small, self.text_w);
            put(&mut pm, at(&line, self.small), y + self.small.px * 0.95, &line, self.small, look);
        }
        if !small.is_empty() || (!self.tall && !self.ad.is_empty()) { y += u * 0.27 }
        for l in &self.lines {
            put(&mut pm, at(l, self.big), y + self.big.px * 0.86, l, self.big, look);
            y += step;
        }
        if self.tall && !self.ad.is_empty() { put(&mut pm, at(&self.ad, self.label), y + u * 0.18, &self.ad, self.label, look) }
        Some(pm)
    }
}

/// Every message as a finished picture. All have the same size, so the transitions and the place in the scene stay simple;
/// what a narrow one doesn't need is empty
pub fn cards(messages: &[Message], look: Look, ad: &str, width: u32, shape: Shape, side: f32, solid: f32) -> Vec<Pixmap> {
    let u = height(width) as f32;
    let all: Vec<Pixmap> = match shape {
        Shape::Wide => return messages.iter().filter_map(|m| card(m, look, ad, width, solid)).collect(),
        Shape::Fit => messages.iter().filter_map(|m| fitted(m, look, ad, u, solid)).collect(),
        Shape::Compact | Shape::Tall => {
            let tall = shape == Shape::Tall;
            let b: Vec<Block> = messages.iter().map(|m| Block::new(m, look, ad, u, tall)).collect();
            let (w, h) = b.iter().fold((0f32, 0f32), |a, b| (a.0.max(b.w), a.1.max(b.h)));
            messages.iter().zip(&b).filter_map(|(m, b)| b.draw(m, look, if tall { w } else { b.w }, h, solid)).collect()
        }
    };
    let (w, h) = all.iter().fold((1, 1), |a, p| (a.0.max(p.width()), a.1.max(p.height())));
    all.into_iter().filter_map(|p| {
        if (p.width(), p.height()) == (w, h) { return Some(p) }
        let mut out = Pixmap::new(w, h)?;
        let (x, y) = (((w - p.width()) as f32 * side).round() as i32, ((h - p.height()) / 2) as i32);
        out.draw_pixmap(x, y, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        Some(out)
    }).collect()
}

/// Text; without a background it gets a dark edge, so it can be read on any picture
pub(crate) fn put(pm: &mut Pixmap, x: f32, y: f32, t: &str, st: Style, look: Look) {
    if look == Look::Text {
        let (dark, d) = (Style { color: [0, 0, 0, 255], ..st }, (st.px * 0.05).max(1.0));
        for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (d, d), (-d, d), (d, -d), (-d, -d), (0.0, d * 2.0)] {
            text::draw(pm, x + dx, y + dy, t, dark, 0.5);
        }
    }
    text::draw(pm, x, y, t, st, 1.0);
}

fn picture(path: &str) -> Option<Pixmap> {
    if path.is_empty() || std::fs::metadata(path).ok()?.len() > 20_000_000 { return None }
    let mut img = image::open(path).ok()?;
    if img.width() > 1200 || img.height() > 600 { img = img.resize(1200, 600, image::imageops::FilterType::Triangle) }
    let img = img.into_rgba8();
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] { *c = ((*c as u32 * a + 127) / 255) as u8 }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

/// The picture between two messages, `t` from 0 to 1. `from` or `to` is None when the banner comes or goes.
pub fn between(from: Option<&Pixmap>, to: Option<&Pixmap>, how: Change, t: f32) -> Option<Pixmap> {
    let one = from.or(to)?;
    let (w, h) = (one.width() as f32, one.height() as f32);
    let mut pm = Pixmap::new(one.width(), one.height())?;
    let t = t.clamp(0.0, 1.0);
    let e = crate::bezier(0.65, 0.0, 0.15, 1.0, t);
    let mut lay = |p: Option<&Pixmap>, tr: Transform, opacity: f32, mask: Option<&Mask>| {
        if let (Some(p), true) = (p, opacity > 0.004) {
            // whole pixels and full size stay sharp
            let quality = if tr.is_translate() || tr.is_identity() { FilterQuality::Nearest } else { FilterQuality::Bilinear };
            pm.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint { opacity: opacity.min(1.0), quality, ..Default::default() }, tr, mask);
        }
    };
    let scaled = |sx: f32, sy: f32| Transform::from_scale(sx, sy).post_translate(w * (1.0 - sx) / 2.0, h * (1.0 - sy) / 2.0);
    match how {
        Change::SlideUp => {
            let gap = h * 0.12;
            lay(from, Transform::from_translate(0.0, (-(h + gap) * e).round()), 1.0, None);
            lay(to, Transform::from_translate(0.0, ((h + gap) * (1.0 - e)).round()), 1.0, None);
        }
        Change::SlideLeft => {
            let gap = h * 0.25;
            lay(from, Transform::from_translate((-(w + gap) * e).round(), 0.0), 1.0, None);
            lay(to, Transform::from_translate(((w + gap) * (1.0 - e)).round(), 0.0), 1.0, None);
        }
        // the old one is gone before the new one is there: two texts on top of each other can't be read
        Change::Fade => if to.is_some() && from.is_some() {
            lay(from, Transform::identity(), 1.0 - crate::ease_out((t * 2.0).min(1.0)), None);
            lay(to, Transform::identity(), crate::ease_out(((t - 0.4) / 0.6).max(0.0)), None);
        } else {
            lay(from, Transform::identity(), 1.0 - e, None);
            lay(to, Transform::identity(), e, None);
        },
        Change::Wipe => {
            let (lean, edge) = (h * 0.7, (w + h * 0.7) * e);
            let mut b = PathBuilder::new();
            b.move_to(0.0, 0.0);
            b.line_to(edge, 0.0);
            b.line_to(edge - lean, h);
            b.line_to(0.0, h);
            b.close();
            let mut new = Mask::new(one.width(), one.height())?;
            if let Some(p) = b.finish() { new.fill_path(&p, FillRule::Winding, true, Transform::identity()) }
            let mut old = new.clone();
            old.invert();
            lay(from, Transform::identity(), 1.0, Some(&old));
            lay(to, Transform::identity(), 1.0, Some(&new));
        }
        Change::Flip => {
            let turn = (e * std::f32::consts::PI).cos();
            lay(if turn >= 0.0 { from } else { to }, scaled(1.0, turn.abs().max(0.001)), 1.0, None);
        }
        Change::Pop => {
            let out = (t / 0.4).min(1.0);
            let back = ((t - 0.35) / 0.65).max(0.0);
            lay(from, scaled(1.0 - 0.12 * out, 1.0 - 0.12 * out), 1.0 - out, None);
            // a little too big for a moment would leave the picture, so it starts small and overshoots only up to its size
            let k = 0.82 + 0.18 * crate::bezier(0.2, 0.9, 0.25, 1.0, back);
            lay(to, scaled(k, k), (back * 2.5).min(1.0), None);
        }
    }
    Some(pm)
}

/// What the banner does right now
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase { Stay(usize), Moving { from: Option<usize>, to: Option<usize>, how: Change }, Away { next: usize } }

struct State {
    setup: Setup,
    cards: Vec<Pixmap>,
    phase: Phase,
    since: Instant,
    turns: usize,
    /// the picture to put on the graphics card next
    ready: Option<Pixmap>,
    drawn: bool,
    tex: Option<Tex>,
    /// "Next message" was pressed
    next: bool,
}

impl State {
    fn new(setup: Setup) -> State {
        let mut s = State { cards: Vec::new(), phase: Phase::Away { next: 0 }, since: Instant::now(), turns: 0, ready: None, drawn: false, tex: None, next: true, setup };
        s.draw_cards();
        s
    }
    fn draw_cards(&mut self) {
        let s = &self.setup;
        self.cards = cards(&s.messages, s.look, ADS[s.ad].1, s.width, s.shape, s.side, s.solid);
        self.drawn = false;
    }
    fn size(&self) -> (u32, u32) { self.cards.first().map_or((self.setup.width, height(self.setup.width)), |c| (c.width(), c.height())) }
    fn empty(&self) -> Option<Pixmap> { let (w, h) = self.size(); Pixmap::new(w, h) }
    fn go(&mut self, from: Option<usize>, to: Option<usize>, now: Instant) {
        // when it comes or goes, "Flip" and the others work the same way, only with nothing on the other side
        let how = self.setup.change.unwrap_or(CHANGES[self.turns % CHANGES.len()].1);
        self.turns += 1;
        self.phase = Phase::Moving { from, to, how };
        self.since = now;
    }
    /// Moves on by the clock; true when `ready` holds a new picture
    fn step(&mut self, now: Instant) {
        if self.cards.is_empty() {
            if !self.drawn { self.ready = self.empty(); self.drawn = true }
            return;
        }
        let n = self.cards.len();
        let gone = now.duration_since(self.since).as_secs_f32();
        let pressed = std::mem::take(&mut self.next);
        match self.phase {
            Phase::Stay(i) if i >= n => self.go(None, Some(0), now),
            Phase::Stay(i) => {
                if (pressed || gone >= self.setup.stay) && (n > 1 || self.setup.pause > 0.0 || pressed) {
                    if self.setup.pause > 0.0 && !pressed { self.go(Some(i), None, now) } else { self.go(Some(i), Some((i + 1) % n), now) }
                } else if !self.drawn {
                    self.ready = Some(self.cards[i].clone());
                    self.drawn = true;
                }
            }
            Phase::Away { next } => {
                if pressed || gone >= self.setup.pause { self.go(None, Some(next % n), now) }
                else if !self.drawn { self.ready = self.empty(); self.drawn = true }
            }
            Phase::Moving { from, to, .. } if gone >= self.setup.speed => {
                self.phase = match (from, to) { (_, Some(i)) => Phase::Stay(i % n), (Some(i), None) => Phase::Away { next: (i + 1) % n }, _ => Phase::Away { next: 0 } };
                self.since = now;
                self.drawn = false;
                return self.step(now);
            }
            Phase::Moving { .. } => {}
        }
        if let Phase::Moving { from, to, how } = self.phase {
            let t = now.duration_since(self.since).as_secs_f32() / self.setup.speed;
            self.ready = between(from.and_then(|i| self.cards.get(i)), to.and_then(|i| self.cards.get(i)), how, t);
        }
    }
}

struct Source { state: Mutex<State> }

const OWN: [(&CStr, &CStr, &CStr, &CStr, &CStr); 2] = [
    (c"own1_big", c"own1_small", c"own1_color", c"own1_picture", c"own1_ad"),
    (c"own2_big", c"own2_small", c"own2_color", c"own2_picture", c"own2_ad"),
];

unsafe fn read(settings: *mut c_void) -> Setup {
    let api = obs::api();
    let int = |k: &CStr| (api.obs_data_get_int)(settings, k.as_ptr());
    let on = |k: &CStr| (api.obs_data_get_bool)(settings, k.as_ptr());
    let text = |k: &CStr| {
        let p = (api.obs_data_get_string)(settings, k.as_ptr());
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string() }
    };
    let file = |k: &CStr| {
        let p = (api.obs_data_get_string)(settings, k.as_ptr());
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
    };
    let mut messages: Vec<Message> = presets().into_iter().filter(|p| on(p.0)).map(|p| p.2).collect();
    for o in OWN {
        let big = text(o.0);
        if !big.is_empty() {
            let color = COLORS[(int(o.2).max(0) as usize).min(COLORS.len() - 1)].1;
            messages.push(Message { small: text(o.1), big, color, icon: Icon::Dot, picture: file(o.3), ad: on(o.4) });
        }
    }
    Setup {
        messages,
        look: LOOKS[(int(c"look").max(0) as usize).min(LOOKS.len() - 1)].1,
        solid: 1.0 - int(c"see_through").clamp(0, 100) as f32 / 100.0,
        shape: SHAPES[(int(c"shape").max(0) as usize).min(SHAPES.len() - 1)].1,
        side: SIDES[(int(c"side").max(0) as usize).min(SIDES.len() - 1)].1,
        ad: (int(c"ad").max(0) as usize).min(ADS.len() - 1),
        width: int(c"width").clamp(240, 1920) as u32,
        change: CHANGES.get(int(c"change").max(0) as usize).map(|c| c.1),
        speed: int(c"speed").clamp(200, 2000) as f32 / 1000.0,
        stay: int(c"stay").clamp(2, 600) as f32,
        pause: int(c"pause").clamp(0, 1800) as f32,
    }
}

unsafe extern "C" fn name(_: *mut c_void) -> *const c_char { c"Banner: sponsor or reminder (native)".as_ptr() }
unsafe extern "C" fn create(settings: *mut c_void, _: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| Box::into_raw(Box::new(Source { state: Mutex::new(State::new(read(settings))) })) as *mut c_void)).unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let setup = read(settings);
        let Ok(mut st) = s.state.lock() else { return };
        if setup == st.setup { return }
        let redraw = setup.messages != st.setup.messages || setup.look != st.setup.look || setup.solid != st.setup.solid || setup.ad != st.setup.ad || setup.width != st.setup.width || setup.shape != st.setup.shape || setup.side != st.setup.side;
        // another transition or speed: show it at once
        let show = setup.change != st.setup.change || setup.speed != st.setup.speed;
        st.setup = setup;
        if redraw { st.draw_cards() }
        if show { st.next = true }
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
unsafe fn size(data: *mut c_void) -> (u32, u32) {
    if data.is_null() { return (0, 0) }
    (*(data as *const Source)).state.lock().map(|s| s.size()).unwrap_or((0, 0))
}
unsafe extern "C" fn width_of(data: *mut c_void) -> u32 { size(data).0 }
unsafe extern "C" fn height_of(data: *mut c_void) -> u32 { size(data).1 }
unsafe extern "C" fn defaults(settings: *mut c_void) {
    let api = obs::api();
    for (k, v) in [(c"width", 640), (c"speed", 700), (c"stay", 12), (c"pause", 0), (c"change", 0), (c"look", 0), (c"see_through", 0), (c"shape", 1), (c"side", 0), (c"ad", 1), (c"own1_color", 2), (c"own2_color", 4)] {
        (api.obs_data_set_default_int)(settings, k.as_ptr(), v);
    }
    for k in [c"p_sponsor", c"p_sub"] {
        (api.obs_data_set_default_bool)(settings, k.as_ptr(), true);
    }
}
unsafe extern "C" fn pressed(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    if !data.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| if let Ok(mut st) = (*(data as *const Source)).state.lock() { st.next = true }));
    }
    false
}
unsafe extern "C" fn properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        let list = |k: &CStr, label: &CStr, names: &mut dyn Iterator<Item = &'static CStr>| {
            let l = (api.obs_properties_add_list)(p, k.as_ptr(), label.as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
            for (i, n) in names.enumerate() { (api.obs_property_list_add_int)(l, n.as_ptr(), i as i64); }
        };
        let tick = |k: &CStr, label: &CStr| { (api.obs_properties_add_bool)(p, k.as_ptr(), label.as_ptr()); };
        let write = |k: &CStr, label: &CStr| { (api.obs_properties_add_text)(p, k.as_ptr(), label.as_ptr(), obs::OBS_TEXT_DEFAULT); };
        for (k, label, _) in presets() { tick(k, label) }
        list(c"change", c"Transition", &mut CHANGES.iter().map(|c| c.0).chain([c"A different one each time"]));
        (api.obs_properties_add_button)(p, c"next".as_ptr(), c"Show the next message now".as_ptr(), pressed);
        (api.obs_properties_add_int_slider)(p, c"speed".as_ptr(), c"Length of the transition (ms)".as_ptr(), 200, 2000, 50);
        (api.obs_properties_add_int_slider)(p, c"stay".as_ptr(), c"Show each message for (seconds)".as_ptr(), 2, 120, 1);
        (api.obs_properties_add_int_slider)(p, c"pause".as_ptr(), c"Hide in between for (seconds, 0 = always there)".as_ptr(), 0, 900, 5);
        list(c"shape", c"Shape", &mut SHAPES.iter().map(|c| c.0));
        (api.obs_properties_add_int_slider)(p, c"width".as_ptr(), c"Size (of the wide shape: its width)".as_ptr(), 240, 1920, 10);
        list(c"side", c"Narrow messages stand", &mut SIDES.iter().map(|c| c.0));
        list(c"look", c"Look", &mut LOOKS.iter().map(|c| c.0));
        (api.obs_properties_add_int_slider)(p, c"see_through".as_ptr(), c"See-through background (%)".as_ptr(), 0, 100, 5);
        list(c"ad", c"Label on advertising", &mut ADS.iter().map(|c| c.0));
        let labels = [
            [c"Own message 1", c"Small line above it", c"Color", c"Logo (optional)", c"Message 1 is advertising"],
            [c"Own message 2", c"Small line above it", c"Color", c"Logo (optional)", c"Message 2 is advertising"],
        ];
        for (o, l) in OWN.iter().zip(labels) {
            write(o.0, l[0]);
            write(o.1, l[1]);
            list(o.2, l[2], &mut COLORS.iter().map(|c| c.0));
            (api.obs_properties_add_path)(p, o.3.as_ptr(), l[3].as_ptr(), obs::OBS_PATH_FILE, c"Pictures (*.png *.webp)".as_ptr(), std::ptr::null());
            tick(o.4, l[4]);
        }
        p
    })
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn tick(data: *mut c_void, _: f32) {
    if data.is_null() { return }
    let _ = catch_unwind(AssertUnwindSafe(|| if let Ok(mut st) = (*(data as *const Source)).state.lock() { st.step(Instant::now()) }));
}
unsafe extern "C" fn render(data: *mut c_void, _: *mut c_void) {
    if data.is_null() { return }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut st) = (*(data as *const Source)).state.lock() else { return };
        if let Some(pm) = st.ready.take() { Tex::upload(&mut st.tex, &pm) }
        if let Some(t) = &st.tex { crate::draw_texture(t, 0.0, 0.0) }
    }));
}

pub fn register() {
    crate::register_source(c"floppa_banner", obs::OBS_ICON_TYPE_TEXT, crate::Calls {
        name, create, destroy, width: width_of, height: height_of, defaults, properties, update, tick, render,
    });
}

/// The messages that come with it (for the preview example)
pub fn examples() -> Vec<Message> { presets().into_iter().map(|p| p.2).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn setup(n: usize, pause: f32) -> Setup {
        Setup { messages: examples().into_iter().take(n).collect(), look: Look::Dark, solid: 1.0, shape: Shape::Wide, side: 0.5, ad: 1, width: 640, change: None, speed: 0.5, stay: 3.0, pause }
    }
    #[test]
    fn every_change_starts_and_ends_exactly() {
        let e = examples();
        for look in LOOKS {
            let (a, b) = (card(&e[0], look.1, "AD", 640, 1.0).unwrap(), card(&e[1], look.1, "", 640, 1.0).unwrap());
            assert_eq!((a.width(), a.height()), (640, 102));
            for (_, how) in CHANGES {
                assert!(between(Some(&a), Some(&b), how, 0.0).unwrap().data() == a.data(), "{how:?} start");
                assert!(between(Some(&a), Some(&b), how, 1.0).unwrap().data() == b.data(), "{how:?} end");
                assert!(between(None, Some(&b), how, 0.0).unwrap().data().iter().all(|v| *v == 0), "{how:?} comes from nothing");
            }
        }
    }
    #[test]
    fn takes_turns_and_rests() {
        let mut s = State::new(setup(2, 0.0));
        let t0 = s.since;
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        s.step(at(0.0));
        assert!(matches!(s.phase, Phase::Moving { from: None, to: Some(0), .. }));
        s.step(at(0.6));
        assert_eq!(s.phase, Phase::Stay(0));
        assert!(s.ready.take().is_some());
        s.step(at(1.0));
        assert!(s.ready.is_none(), "nothing is drawn while a message stands still");
        s.step(at(3.7));
        assert!(matches!(s.phase, Phase::Moving { from: Some(0), to: Some(1), .. }));
        s.step(at(4.3));
        assert_eq!(s.phase, Phase::Stay(1));
        // fewer messages while it runs: no crash, starts over
        s.setup.messages.truncate(1);
        s.draw_cards();
        s.step(at(4.4));
        s.step(at(5.0));
        assert_eq!(s.phase, Phase::Stay(0));
        s.step(at(99.0));
        assert_eq!(s.phase, Phase::Stay(0), "one message alone just stays");
    }
    #[test]
    fn hides_in_between() {
        let mut s = State::new(setup(2, 10.0));
        let t0 = s.since;
        let mut seen = Vec::new();
        for i in 0..400 {
            s.step(t0 + Duration::from_millis(i * 100));
            if seen.last() != Some(&s.phase) { seen.push(s.phase) }
        }
        assert!(seen.contains(&Phase::Away { next: 1 }) && seen.contains(&Phase::Stay(1)));
    }
    /// (first, last) column with something in it
    fn filled(p: &Pixmap) -> (u32, u32) {
        let on = |x: &u32| (0..p.height()).any(|y| p.pixel(*x, y).unwrap().alpha() > 0);
        ((0..p.width()).find(on).unwrap(), (0..p.width()).rev().find(on).unwrap())
    }
    #[test]
    fn dynamic_ones_are_as_wide_as_their_text() {
        let e = examples();
        for look in LOOKS {
            let c = cards(&e, look.1, "AD", 640, Shape::Fit, 0.0, 1.0);
            assert!(c.iter().all(|p| (p.width(), p.height()) == (c[0].width(), 102)));
            let w: Vec<u32> = c.iter().map(|p| { let f = filled(p); f.1 - f.0 }).collect();
            assert!(w[3] < w[0] && w[0] < w[1] && w[1] < 640, "{w:?}"); // "Leave a like" < "finals-data.app" < "Don't forget to drop a sub"
            let right = cards(&e, look.1, "AD", 640, Shape::Fit, 1.0, 1.0);
            assert!(filled(&right[3]).0 > filled(&c[3]).0 + 50, "stands on the right");
        }
        // alone it takes no more room than it needs
        assert!(cards(&e[3..], Look::Dark, "", 640, Shape::Fit, 0.5, 1.0)[0].width() < 420);
    }
    #[test]
    fn compact_and_tall_get_narrower() {
        let e = examples();
        let w = |s| cards(&e, Look::Dark, "PAID PROMOTION", 640, s, 0.5, 1.0);
        let (fit, compact, tall) = (w(Shape::Fit), w(Shape::Compact), w(Shape::Tall));
        assert!(compact[0].width() < fit[0].width() && tall[0].width() < compact[0].width(), "{} {} {}", fit[0].width(), compact[0].width(), tall[0].width());
        assert!(tall[0].height() > tall[0].width() * 7 / 10);
        for c in [compact, tall] {
            assert!(c.iter().all(|p| (p.width(), p.height()) == (c[0].width(), c[0].height())));
        }
    }
    #[test]
    fn lines_are_balanced() {
        let st = Style { face: Face::B, px: 40.0, color: [0; 4], spacing: 0.0 };
        assert_eq!(balanced("Don't forget to drop a sub", st, 2), ["Don't forget", "to drop a sub"]);
        assert_eq!(balanced("Hi", st, 3), ["Hi"]);
        assert_eq!(balanced("", st, 2).concat(), "");
        assert_eq!(balanced("a b c", st, 3), ["a", "b", "c"]);
    }
    #[test]
    fn any_own_message_fits_any_shape() {
        let m = |big: &str, small: &str, ad| Message { small: small.into(), big: big.into(), color: 0xf4f4f6, icon: Icon::Dot, picture: String::new(), ad };
        let odd = [m("x", "", false), m(&"W".repeat(120), &"small ".repeat(20), true), m(&"many words in here ".repeat(6), "", true)];
        for (_, shape) in SHAPES {
            for (_, look) in LOOKS {
                for width in [240, 640, 1920] {
                    let c = cards(&odd, look, "PAID PROMOTION", width, shape, 0.5, 1.0);
                    assert_eq!(c.len(), 3);
                    assert!(c[0].width() <= 1920 && c[0].height() <= 1920, "{shape:?} {}x{}", c[0].width(), c[0].height());
                }
            }
        }
        assert!(cards(&[], Look::Dark, "", 640, Shape::Tall, 0.5, 1.0).is_empty());
    }
    #[test]
    fn long_text_stays_inside() {
        let m = Message { small: "s".repeat(120), big: "A very long own message that can never fit in here ".repeat(2), color: RED, icon: Icon::Dot, picture: "/nope.png".into(), ad: true };
        let pm = card(&m, Look::Text, "PAID PROMOTION", 640, 1.0).unwrap();
        assert!((0..102).all(|y| pm.pixel(639, y).unwrap().alpha() == 0));
    }

    #[test]
    fn a_box_to_see_through() {
        let e = examples();
        for (_, look) in LOOKS {
            let at = |solid: f32| cards(&e, look, "AD", 640, Shape::Fit, 0.0, solid).remove(0);
            let sum = |p: &Pixmap| p.data().chunks(4).map(|c| c[3] as u64).sum::<u64>();
            let (full, half, none) = (at(1.0), at(0.5), at(0.0));
            assert_eq!((full.width(), full.height()), (none.width(), none.height()));
            if look != Look::Text { assert!(sum(&full) > sum(&half) && sum(&half) > sum(&none)) }
            assert!(sum(&none) > 1000, "the letters stay");
            if let Ok(d) = std::env::var("BANNER_PICTURES") {
                for (p, n) in [(&full, 0), (&half, 50), (&none, 100)] { std::fs::write(format!("{d}/see-{}-{n}-{}x{}.raw", look as u8, p.width(), p.height()), p.data()).unwrap() }
            }
        }
    }
}
