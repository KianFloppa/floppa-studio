//! "Banner: sponsor or reminder (native)": a short strip for below the camera that takes turns between messages, for example
//! "Sponsored by finals-data.gg" and "Don't forget to drop a sub", with a smooth change between them. Only there when it is added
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
        (c"p_sponsor", c"Sponsored by finals-data.gg", m("Sponsored by", "finals-data.gg", RED, Icon::Board, true)),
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

#[derive(Clone, PartialEq)]
struct Setup {
    messages: Vec<Message>,
    look: Look,
    ad: usize,
    width: u32,
    /// None: a different one each time
    change: Option<Change>,
    speed: f32,
    stay: f32,
    /// hidden between two messages for this long; 0: always something there
    pause: f32,
}

fn rgb(c: u32, a: f32) -> Color { Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0).round() as u8) }
fn ink(c: u32) -> [u8; 4] { [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255] }
fn bright(c: u32) -> bool { 299 * ((c >> 16) & 255) + 587 * ((c >> 8) & 255) + 114 * (c & 255) > 150_000 }

pub fn height(width: u32) -> u32 { (width as f32 * 0.16).round() as u32 }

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

/// One message as a finished picture. `ad`: the small word in the corner, for messages that are advertising
pub fn card(m: &Message, look: Look, ad: &str, width: u32) -> Option<Pixmap> {
    let (w, h) = (width as f32, height(width) as f32);
    let mut pm = Pixmap::new(width, height(width))?;
    let id = Transform::identity();
    let (ground, big_c, small_c, mark) = match look {
        Look::Dark => (0x131318, 0xf4f4f6, 0xa6a6b0, m.color),
        Look::Light => (0xf6f6f8, 0x16161b, 0x5d5d68, m.color),
        Look::Color if bright(m.color) => (m.color, 0x141418, 0x33333b, 0x141418),
        Look::Color => (m.color, 0xffffff, 0xf0f0f4, 0xffffff),
        Look::Text => (0, 0xffffff, 0xe2e2e8, m.color),
    };
    let r = h * 0.2;
    if look != Look::Text {
        let body = rrect(0.0, 0.0, w, h, [r; 4])?;
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(rgb(ground, 0.96));
        pm.fill_path(&body, &paint, FillRule::Winding, id, None);
        // the color comes in softly from the left, with a solid edge
        if look != Look::Color {
            let mut mask = Mask::new(width, height(width))?;
            mask.fill_path(&body, FillRule::Winding, true, id);
            let stops = vec![GradientStop::new(0.0, rgb(m.color, 0.34)), GradientStop::new(1.0, rgb(m.color, 0.0))];
            if let Some(g) = LinearGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(w * 0.55, 0.0), stops, SpreadMode::Pad, id) {
                let glow = Paint { shader: g, ..Default::default() };
                pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, w * 0.55, h)?, &glow, id, Some(&mask));
            }
            paint.set_color(rgb(m.color, 1.0));
            pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, h * 0.075, h)?, &paint, id, Some(&mask));
        }
    }
    let side = h * 0.3;
    let size = h * 0.5;
    let mut x = side;
    match picture(&m.picture) {
        Some(p) => {
            let (box_h, most) = (h * 0.68, w * 0.3);
            let k = (box_h / p.height() as f32).min(most / p.width() as f32);
            let (pw, ph) = (p.width() as f32 * k, p.height() as f32 * k);
            let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
            pm.draw_pixmap(0, 0, p.as_ref(), &paint, Transform::from_scale(k, k).post_translate(x, (h - ph) / 2.0), None);
            x += pw + h * 0.26;
        }
        None => {
            icon(&mut pm, m.icon, x, (h - size) / 2.0, size, rgb(mark, 1.0));
            x += size + h * 0.3;
        }
    }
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
    let mut big = Style { face: Face::B, px: h * if two { 0.46 } else { 0.56 }, color: ink(big_c), spacing: 0.0 };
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

/// Text; without a background it gets a dark edge, so it can be read on any picture
fn put(pm: &mut Pixmap, x: f32, y: f32, t: &str, st: Style, look: Look) {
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
        self.cards = s.messages.iter().filter_map(|m| card(m, s.look, ADS[s.ad].1, s.width)).collect();
        self.drawn = false;
    }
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
            if !self.drawn { self.ready = Pixmap::new(self.setup.width, height(self.setup.width)); self.drawn = true }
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
                else if !self.drawn { self.ready = Pixmap::new(self.setup.width, height(self.setup.width)); self.drawn = true }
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
        let redraw = setup.messages != st.setup.messages || setup.look != st.setup.look || setup.ad != st.setup.ad || setup.width != st.setup.width;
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
unsafe fn wide(data: *mut c_void) -> u32 {
    if data.is_null() { return 0 }
    (*(data as *const Source)).state.lock().map(|s| s.setup.width).unwrap_or(0)
}
unsafe extern "C" fn width_of(data: *mut c_void) -> u32 { wide(data) }
unsafe extern "C" fn height_of(data: *mut c_void) -> u32 { height(wide(data)) }
unsafe extern "C" fn defaults(settings: *mut c_void) {
    let api = obs::api();
    for (k, v) in [(c"width", 640), (c"speed", 700), (c"stay", 12), (c"pause", 0), (c"change", 0), (c"look", 0), (c"ad", 1), (c"own1_color", 2), (c"own2_color", 4)] {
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
        list(c"look", c"Look", &mut LOOKS.iter().map(|c| c.0));
        list(c"ad", c"Label on advertising", &mut ADS.iter().map(|c| c.0));
        (api.obs_properties_add_int_slider)(p, c"width".as_ptr(), c"Width".as_ptr(), 240, 1920, 10);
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
        Setup { messages: examples().into_iter().take(n).collect(), look: Look::Dark, ad: 1, width: 640, change: None, speed: 0.5, stay: 3.0, pause }
    }
    #[test]
    fn every_change_starts_and_ends_exactly() {
        let e = examples();
        for look in LOOKS {
            let (a, b) = (card(&e[0], look.1, "AD", 640).unwrap(), card(&e[1], look.1, "", 640).unwrap());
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
    #[test]
    fn long_text_stays_inside() {
        let m = Message { small: "s".repeat(120), big: "A very long own message that can never fit in here ".repeat(2), color: RED, icon: Icon::Dot, picture: "/nope.png".into(), ad: true };
        let pm = card(&m, Look::Text, "PAID PROMOTION", 640).unwrap();
        assert!((0..102).all(|y| pm.pixel(639, y).unwrap().alpha() == 0));
    }
}
