//! "StreamChat chat (native)": the chat of every platform Floppa StreamChat reads (Twitch, YouTube, Kick, TikTok,
//! Instagram), drawn by Floppa Studio itself instead of a ChatIS or other chat browser source (docs/NATIVE.md).
//! The chat itself stays in Floppa StreamChat; this source only shows what StreamChat's overlay sends.
//!
//! Data: StreamChat's overlay stream on this PC (http://127.0.0.1:17564/events, the same messages as its OBS overlay
//! page), and the emote and badge pictures through StreamChat too (/img: from its cache, already decoded), so this
//! module never goes on the internet. The look is ChatIS's (size 1-3, bold text, shadow, outline, fade), with the
//! same numbers as StreamChat's overlay page (src/overlay/overlay.css).
//!
//! Drawing: each message is laid out once (and again when the width or look changes, or a picture's size becomes
//! known) into one picture for its text, badges as labels and platform tag; pictures (emotes, image badges) are their
//! own textures, uploaded once per frame of an animation and drawn on top, so animated emotes cost no redrawing.
//! While a message fades out it is drawn into one picture with its pictures and faded (OBS's default shader can't
//! fade a texture's transparency).

use crate::obs;
use crate::text::{self, Face, Style};
use crate::Tex;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_void, CStr};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, Paint, Pixmap, PixmapPaint, Transform};

pub const PORT: u16 = 17_564;
const PAD: f32 = 10.0;
const FADE_OUT: f32 = 0.45;
const BOTS: &[&str] = &[
    "nightbot", "streamelements", "streamlabs", "moobot", "fossabot", "wizebot", "botrixoficial", "kicklet", "sery_bot",
    "soundalerts", "pokemoncommunitygame",
];

// ---------------------------------------------------------------------------------------------------------------
// connection to Floppa StreamChat's overlay stream

enum Ev {
    Msg(Value),
    Reset,
    Del { src: String, id: String },
    ClearUser { src: String, uid: String },
    Clear(String),
}

struct Link {
    stop: Arc<AtomicBool>,
    queue: Arc<Mutex<VecDeque<Ev>>>,
    connected: Arc<AtomicBool>,
}

fn start() -> Link {
    let link = Link {
        stop: Arc::new(AtomicBool::new(false)),
        queue: Arc::new(Mutex::new(VecDeque::new())),
        connected: Arc::new(AtomicBool::new(false)),
    };
    let (stop, queue, connected) = (link.stop.clone(), link.queue.clone(), link.connected.clone());
    let _ = std::thread::Builder::new().name("floppa-native chat".into()).spawn(move || {
        let mut said = false;
        while !stop.load(Ordering::Relaxed) {
            let r = listen(&stop, &queue, &connected);
            connected.store(false, Ordering::Relaxed);
            if let Err(e) = r {
                if !said {
                    obs::log(obs::LOG_INFO, &format!("chat: Floppa StreamChat's overlay not reachable ({e}), trying again every 5 s"));
                    said = true;
                }
            }
            for _ in 0..50 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    link
}

fn event(v: Value) -> Option<Ev> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if v.get("style").is_some() {
        return None; // the app's own look ("same as the app" overlay); this source has the ChatIS look
    }
    if v.get("reset").is_some() {
        return Some(Ev::Reset);
    }
    if v.get("del").is_some() {
        return Some(Ev::Del { src: s("src"), id: s("del") });
    }
    if v.get("clearUser").is_some() {
        return Some(Ev::ClearUser { src: s("src"), uid: s("clearUser") });
    }
    if v.get("clear").is_some() {
        return Some(Ev::Clear(s("clear")));
    }
    Some(Ev::Msg(v))
}

fn listen(stop: &AtomicBool, queue: &Mutex<VecDeque<Ev>>, connected: &AtomicBool) -> Result<(), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(1)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
    write!(s, "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nAccept: text/event-stream\r\n\r\n").map_err(|e| e.to_string())?;
    let mut r = BufReader::new(s);
    let (mut line, mut data) = (String::new(), String::new());
    let mut header_done = false;
    let mut quiet = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if quiet.elapsed() > Duration::from_secs(60) {
            return Err("no answer for a minute".into());
        }
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) => return Err("connection closed".into()),
            Ok(_) => quiet = Instant::now(),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        }
        let l = line.trim_end_matches(['\r', '\n']);
        if !header_done {
            if l.starts_with("HTTP/") && !l.contains(" 200") {
                return Err(format!("StreamChat answered {l}"));
            }
            header_done = l.is_empty();
            if header_done {
                connected.store(true, Ordering::Relaxed);
                obs::log(obs::LOG_INFO, "chat: connected to Floppa StreamChat");
            }
            continue;
        }
        if l.is_empty() {
            if let Some(ev) = serde_json::from_str::<Value>(&data).ok().and_then(event) {
                if let Ok(mut q) = queue.lock() {
                    if q.len() < 1000 {
                        q.push_back(ev);
                    }
                }
            }
            data.clear();
        } else if let Some(v) = l.strip_prefix("data:") {
            data.push_str(v.strip_prefix(' ').unwrap_or(v));
            if data.len() > 256 * 1024 {
                return Err("message too big".into());
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// pictures (emotes, badges) from StreamChat's /img, shared by every chat source

pub struct Img {
    pub w: u32,
    pub h: u32,
    /// premultiplied RGBA per frame, and when each frame ends (ms, from the start of the animation)
    pub frames: Vec<Vec<u8>>,
    pub ends: Vec<u64>,
}

impl Img {
    fn frame_at(&self, ms: u64) -> usize {
        match self.ends.last() {
            Some(&total) if total > 0 && self.frames.len() > 1 => {
                let t = ms % total;
                self.ends.partition_point(|&e| e <= t).min(self.frames.len() - 1)
            }
            _ => 0,
        }
    }
}

/// A frame on the GPU; only created, drawn and destroyed in the graphics context (render), so it may sit in the
/// shared picture list
struct GpuTex(Tex);
unsafe impl Send for GpuTex {}

enum ImgState {
    Loading,
    /// when it was last asked for, and how often that went wrong
    Failed(Instant, u32),
    Ready(Arc<Img>, Vec<Option<GpuTex>>, Instant),
}

struct Images {
    map: Mutex<HashMap<String, ImgState>>,
    tx: Mutex<Sender<String>>,
    /// goes up when a picture arrives, so layouts waiting for its size are redone
    gen: std::sync::atomic::AtomicU64,
}

fn images() -> &'static Images {
    static I: OnceLock<Images> = OnceLock::new();
    I.get_or_init(|| {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        for i in 0..3 {
            let rx: Arc<Mutex<Receiver<String>>> = rx.clone();
            let _ = std::thread::Builder::new().name(format!("floppa-native chat images {i}")).spawn(move || loop {
                let url = match rx.lock().map(|r| r.recv()) {
                    Ok(Ok(u)) => u,
                    _ => return,
                };
                let got = fetch(&url);
                let im = images();
                if let Ok(mut m) = im.map.lock() {
                    let tries = match m.get(&url) {
                        Some(ImgState::Failed(_, n)) => n + 1,
                        _ => 1,
                    };
                    m.insert(url, match got {
                        Some(img) => ImgState::Ready(Arc::new(img), Vec::new(), Instant::now()),
                        None => ImgState::Failed(Instant::now(), tries),
                    });
                }
                im.gen.fetch_add(1, Ordering::Relaxed);
            });
        }
        Images { map: Mutex::new(HashMap::new()), tx: Mutex::new(tx), gen: 0.into() }
    })
}

/// Asks StreamChat for a picture that isn't there yet, and again for one that went wrong: after 5 s, 10 s, 20 s ... 5 min
fn ask(m: &mut HashMap<String, ImgState>, tx: &Mutex<Sender<String>>, url: &str) {
    match m.get_mut(url) {
        None => {
            m.insert(url.to_string(), ImgState::Loading);
        }
        Some(ImgState::Failed(at, tries)) if at.elapsed() >= Duration::from_secs((5u64 << (*tries - 1).min(6)).min(300)) => {
            *at = Instant::now();
        }
        _ => return,
    }
    let _ = tx.lock().map(|t| t.send(url.to_string()));
}

/// The picture if it is there; starts loading it otherwise
pub(crate) fn image(url: &str) -> Option<Arc<Img>> {
    let im = images();
    let mut m = im.map.lock().ok()?;
    match m.get_mut(url) {
        Some(ImgState::Ready(i, _, used)) => {
            *used = Instant::now();
            Some(i.clone())
        }
        _ => {
            ask(&mut m, &im.tx, url);
            None
        }
    }
}

/// StreamChat couldn't give this picture (then a platform icon falls back to its text tag)
fn image_failed(url: &str) -> bool {
    images().map.lock().is_ok_and(|m| matches!(m.get(url), Some(ImgState::Failed(..))))
}

fn escape(u: &str) -> String {
    let mut out = String::new();
    for b in u.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GET http://127.0.0.1:17564/img?u=... ("FRM1", w, h, n, n durations, n RGBA frames; StreamChat images.rs)
fn fetch(url: &str) -> Option<Img> {
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(1)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    write!(s, "GET /img?u={} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n", escape(url)).ok()?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    if !line.contains(" 200") {
        return None;
    }
    let mut len = 0usize;
    loop {
        line.clear();
        r.read_line(&mut line).ok()?;
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().ok()?;
        }
    }
    if len < 16 || len > 64 * 1024 * 1024 {
        return None;
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).ok()?;
    parse_frames(&body)
}

pub fn parse_frames(b: &[u8]) -> Option<Img> {
    if b.len() < 16 || &b[0..4] != b"FRM1" {
        return None;
    }
    let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (w, h, n) = (u(4), u(8), u(12) as usize);
    if w == 0 || h == 0 || w > 4096 || h > 4096 || n == 0 || n > 1000 {
        return None;
    }
    let size = (w * h * 4) as usize;
    if b.len() < 16 + n * 4 + n * size {
        return None;
    }
    let mut ends = Vec::with_capacity(n);
    let mut t = 0u64;
    for i in 0..n {
        t += u(16 + i * 4) as u64;
        ends.push(t);
    }
    let base = 16 + n * 4;
    let frames = (0..n)
        .map(|i| {
            let mut f = b[base + i * size..base + (i + 1) * size].to_vec();
            for px in f.chunks_exact_mut(4) {
                let a = px[3] as u16;
                for c in &mut px[..3] {
                    *c = ((*c as u16 * a + 127) / 255) as u8;
                }
            }
            f
        })
        .collect();
    Some(Img { w, h, frames, ends })
}

// ---------------------------------------------------------------------------------------------------------------
// look and layout

#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub width: u32,
    pub height: u32,
    /// 1-3 like ChatIS
    pub size: i64,
    pub font: i64,
    pub shadow: i64,
    pub outline: i64,
    pub fade: f32,
    pub tags: bool,
    pub badges: bool,
    pub bots: bool,
    pub commands: bool,
    pub caps: bool,
    pub max: usize,
}

impl Default for Look {
    fn default() -> Self {
        // Kian's ChatIS link: size=3, font=11, shadow=1, fade=30 (800x600 browser source)
        Look { width: 800, height: 600, size: 3, font: 0, shadow: 1, outline: 0, fade: 30.0, tags: true, badges: true, bots: true, commands: true, caps: false, max: 100 }
    }
}

/// The numbers of overlay.css .s1 .s2 .s3: font, line, badge, badge margin, tag margin, colon margin, emote max h,
/// emote max w, emote margin
struct Sizes {
    font: f32,
    line: f32,
    badge: f32,
    badge_mr: f32,
    tag_mr: f32,
    colon_mr: f32,
    emote_h: f32,
    emote_w: f32,
    emote_mr: f32,
}

fn sizes(size: i64) -> Sizes {
    match size {
        1 => Sizes { font: 20.0, line: 30.0, badge: 16.0, badge_mr: 2.0, tag_mr: 3.0, colon_mr: 8.0, emote_h: 25.0, emote_w: 75.0, emote_mr: -3.0 },
        2 => Sizes { font: 34.0, line: 55.0, badge: 28.0, badge_mr: 4.0, tag_mr: 6.0, colon_mr: 14.0, emote_h: 42.0, emote_w: 128.0, emote_mr: -6.0 },
        _ => Sizes { font: 48.0, line: 75.0, badge: 40.0, badge_mr: 5.0, tag_mr: 8.0, colon_mr: 20.0, emote_h: 60.0, emote_w: 180.0, emote_mr: -8.0 },
    }
}

fn face(font: i64) -> Face {
    match font {
        1 => Face::B,
        2 => Face::S,
        _ => Face::I8,
    }
}

fn hex(s: &str, d: [u8; 4]) -> [u8; 4] {
    let t = s.trim_start_matches('#');
    if t.len() == 6 {
        if let Ok(v) = u32::from_str_radix(t, 16) {
            return [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255];
        }
    }
    d
}

/// A picture placed in a message (emote or image badge), in pixels from the message's top left
#[derive(Clone, Debug)]
pub struct Place {
    pub url: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

enum Piece {
    Text { x: f32, base: f32, text: String, st: Style },
    Pill { x: f32, y: f32, w: f32, h: f32, bg: [u8; 4], text: String, st: Style, tx: f32, base: f32 },
}

pub struct Row {
    pub h: f32,
    pieces: Vec<Piece>,
    pub places: Vec<Place>,
    /// pictures whose size wasn't known yet (laid out as squares; done again when they arrive)
    pub waiting: bool,
}

struct Cursor {
    x: f32,
    line: usize,
    max_x: f32,
}

impl Cursor {
    /// room for `w` more on this line, else a new line
    fn fit(&mut self, w: f32) {
        if self.x > 0.0 && self.x + w > self.max_x {
            self.x = 0.0;
            self.line += 1;
        }
    }
}

/// Lays out one message (overlay.js add(): sys line, then tag, badges, name, colon, then the parts)
pub fn layout(m: &Value, look: &Look) -> Row {
    let z = sizes(look.size);
    let f = face(look.font);
    let avail = (look.width as f32 - 2.0 * PAD).max(z.font * 2.0);
    let white = [255, 255, 255, 255];
    let caps = |t: &str| if look.caps { t.to_uppercase() } else { t.to_string() };
    let mut pieces = Vec::new();
    let mut places = Vec::new();
    let mut waiting = false;
    let mut top = 0.0f32;

    let sys = m["sys"].as_str().unwrap_or("");
    if !sys.is_empty() {
        let st = Style { face: f, px: z.font * 0.55, color: [0xd9, 0xd0, 0xff, 255], spacing: 0.0 };
        let lh = st.px * 1.5;
        let (a, d) = text::ascent_descent(f, st.px);
        for l in text::wrap(sys, st, avail) {
            pieces.push(Piece::Text { x: 0.0, base: top + (lh - (a + d)) / 2.0 + a, text: l, st });
            top += lh;
        }
    }
    let parts = m["parts"].as_array().cloned().unwrap_or_default();
    let name = m["name"].as_str().unwrap_or("");
    let has_body = !parts.is_empty();
    if !(has_body || (sys.is_empty() && !name.is_empty())) {
        return Row { h: top, pieces, places, waiting };
    }
    let (asc, desc) = text::ascent_descent(f, z.font);
    let base_of = |line: usize| top + line as f32 * z.line + (z.line - (asc + desc)) / 2.0 + asc;
    let mid_of = |line: usize| top + line as f32 * z.line + z.line / 2.0;
    let mut c = Cursor { x: 0.0, line: 0, max_x: avail };

    // the info group (tag, badges, name, colon) stays together, like .info (inline-block)
    if !name.is_empty() {
        let tag_st = Style { face: f, px: z.font * 0.42, color: hex(m["tagFg"].as_str().unwrap_or(""), white), spacing: z.font * 0.42 * 0.03 };
        let tag = m["tag"].as_str().unwrap_or("");
        // StreamChat's "Platform icons" setting (on by default) sends the platform's icon; its text tag otherwise
        let tag_icon = m["tagIcon"].as_str().filter(|u| u.starts_with("https://") && !image_failed(u));
        let pill = |t: &str, st: Style| {
            let tw = text::width(t, st);
            (tw + 2.0 * 0.38 * st.px, st.px + 2.0 * 0.32 * st.px)
        };
        let name_st = Style { face: f, px: z.font, color: hex(m["color"].as_str().unwrap_or(""), white), spacing: 0.0 };
        let name_t = caps(name);
        let me = m["me"].as_bool().unwrap_or(false);
        let colon = if has_body && !me { ":" } else { "" };
        let mut group = 0.0;
        if look.tags && tag_icon.is_some() {
            group += z.badge + z.tag_mr;
        } else if look.tags && !tag.is_empty() {
            group += pill(tag, tag_st).0 + z.tag_mr;
        }
        let badges = if look.badges { m["badges"].as_array().cloned().unwrap_or_default() } else { Vec::new() };
        let label_st = |_: &Value| Style { face: f, px: z.font * 0.42, color: white, spacing: 0.0 };
        for b in &badges {
            if b["u"].as_str().is_some_and(|u| u.starts_with("https://")) {
                group += z.badge + z.badge_mr;
            } else if let Some(l) = b["l"].as_str() {
                group += pill(l, label_st(b)).0 + z.badge_mr;
            }
        }
        group += text::width(&name_t, name_st) + text::width(colon, name_st) + if has_body { z.colon_mr } else { 0.0 };
        c.fit(group);
        if let (true, Some(u)) = (look.tags, tag_icon) {
            if image(u).is_none() {
                waiting = true; // laid out again when it arrives (or as text if it can't)
            }
            places.push(Place { url: u.to_string(), x: c.x, y: mid_of(c.line) - z.badge / 2.0 - z.tag_mr / 2.0, w: z.badge, h: z.badge });
            c.x += z.badge + z.tag_mr;
        } else if look.tags && !tag.is_empty() {
            let (w, h) = pill(tag, tag_st);
            let y = mid_of(c.line) - h / 2.0 - z.tag_mr / 2.0;
            let (ta, td) = text::ascent_descent(f, tag_st.px);
            pieces.push(Piece::Pill {
                x: c.x,
                y,
                w,
                h,
                bg: hex(m["tagBg"].as_str().unwrap_or(""), [0x91, 0x46, 0xff, 255]),
                text: tag.to_string(),
                st: tag_st,
                tx: c.x + 0.38 * tag_st.px,
                base: y + (h - (ta + td)) / 2.0 + ta,
            });
            c.x += w + z.tag_mr;
        }
        for b in &badges {
            if let Some(u) = b["u"].as_str().filter(|u| u.starts_with("https://")) {
                places.push(Place { url: u.to_string(), x: c.x, y: mid_of(c.line) - z.badge / 2.0 - z.badge_mr / 2.0, w: z.badge, h: z.badge });
                c.x += z.badge + z.badge_mr;
            } else if let Some(l) = b["l"].as_str() {
                let st = label_st(b);
                let (w, h) = pill(l, st);
                let y = mid_of(c.line) - h / 2.0 - z.badge_mr / 2.0;
                let (ta, td) = text::ascent_descent(f, st.px);
                pieces.push(Piece::Pill {
                    x: c.x,
                    y,
                    w,
                    h,
                    bg: hex(b["c"].as_str().unwrap_or(""), [0x55, 0x55, 0x55, 255]),
                    text: l.to_string(),
                    st,
                    tx: c.x + 0.38 * st.px,
                    base: y + (h - (ta + td)) / 2.0 + ta,
                });
                c.x += w + z.badge_mr;
            }
        }
        pieces.push(Piece::Text { x: c.x, base: base_of(c.line), text: format!("{name_t}{colon}"), st: name_st });
        c.x += text::width(&name_t, name_st) + text::width(colon, name_st);
        if has_body {
            c.x += if me { text::width(" ", name_st) } else { z.colon_mr };
        }
    }

    // the message: words and emotes (.msg)
    let me = m["me"].as_bool().unwrap_or(false);
    let color = if me {
        hex(m["color"].as_str().unwrap_or(""), white)
    } else if m["notice"].as_bool().unwrap_or(false) {
        [0xe9, 0xe3, 0xff, 255]
    } else {
        white
    };
    let st = Style { face: f, px: z.font, color, spacing: 0.0 };
    let space = text::width(" ", st);
    let mut glue = false;
    let mut first = true;
    let mut last_emote: Option<usize> = None;
    for p in &parts {
        if p["g"].as_i64().unwrap_or(0) == 1 {
            glue = true;
            continue;
        }
        if !glue && !first {
            c.x += space;
        }
        glue = false;
        first = false;
        if let Some(u) = p["e"].as_str().filter(|u| u.starts_with("https://")) {
            // the picture's shape: from the message (w, h), else the picture once loaded, else a square for now
            let (pw, ph) = (p["w"].as_f64().unwrap_or(0.0) as f32, p["h"].as_f64().unwrap_or(0.0) as f32);
            let ratio = if pw > 0.0 && ph > 0.0 {
                pw / ph
            } else if let Some(i) = image(u) {
                i.w as f32 / i.h as f32
            } else {
                waiting = true;
                1.0
            };
            let h = z.emote_h;
            let w = (h * ratio).min(z.emote_w);
            let h = w / ratio;
            if p["z"].as_i64().unwrap_or(0) == 1 {
                // zero-width: on top of the emote before it, centered
                if let Some(i) = last_emote {
                    let b: &Place = &places[i];
                    let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
                    places.push(Place { url: u.to_string(), x: cx - w / 2.0, y: cy - h / 2.0, w, h });
                    continue;
                }
            }
            c.fit(w);
            places.push(Place { url: u.to_string(), x: c.x, y: mid_of(c.line) - h / 2.0, w, h });
            last_emote = Some(places.len() - 1);
            c.x += w + z.emote_mr;
            continue;
        }
        last_emote = None;
        let t = caps(p["t"].as_str().or(p["n"].as_str()).unwrap_or(""));
        for (i, word) in t.split(' ').enumerate() {
            if i > 0 {
                c.x += space;
            }
            if word.is_empty() {
                continue;
            }
            let w = text::width(word, st);
            if w <= avail {
                c.fit(w);
                pieces.push(Piece::Text { x: c.x, base: base_of(c.line), text: word.to_string(), st });
                c.x += w;
            } else {
                // longer than a line: broken anywhere (word-break: break-word)
                let mut chunk = String::new();
                for ch in word.chars() {
                    let mut next = chunk.clone();
                    next.push(ch);
                    if c.x + text::width(&next, st) > avail && !chunk.is_empty() {
                        pieces.push(Piece::Text { x: c.x, base: base_of(c.line), text: std::mem::take(&mut chunk), st });
                        c.x = 0.0;
                        c.line += 1;
                        next = ch.to_string();
                    }
                    chunk = next;
                }
                if !chunk.is_empty() {
                    pieces.push(Piece::Text { x: c.x, base: base_of(c.line), text: chunk.clone(), st });
                    c.x += text::width(&chunk, st);
                }
            }
        }
    }
    Row { h: top + (c.line + 1) as f32 * z.line, pieces, places, waiting }
}

// ---------------------------------------------------------------------------------------------------------------
// drawing a row: text with outline, labels, and the drop shadow

/// The extra room around a row's picture for the shadow (offset 2 px + blur)
fn shadow_blur(shadow: i64) -> f32 {
    match shadow {
        1 => 3.2,
        2 => 5.6,
        3 => 8.0,
        _ => 0.0,
    }
}

pub const MARGIN: f32 = 12.0;

/// The row's own picture (MARGIN around it for the shadow); `images`: also draw the pictures (for fading out)
pub fn draw_row(row: &Row, look: &Look, images_too: Option<u64>) -> Option<Pixmap> {
    let w = look.width as f32 + 2.0 * MARGIN;
    let h = row.h + 2.0 * MARGIN;
    let mut pm = Pixmap::new(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32)?;
    let o = MARGIN;
    let px = PAD;
    let stroke = match look.outline {
        1 => 1.0,
        2 => 2.0,
        3 => 4.0,
        4 => 6.0,
        _ => 0.0,
    };
    let text_out = |pm: &mut Pixmap, x: f32, base: f32, t: &str, st: Style| {
        if stroke > 0.0 {
            let black = Style { color: [0, 0, 0, 255], ..st };
            let steps = 16;
            for i in 0..steps {
                let a = i as f32 / steps as f32 * std::f32::consts::TAU;
                text::draw(pm, x + a.cos() * stroke, base + a.sin() * stroke, t, black, 1.0);
            }
        }
        text::draw(pm, x, base, t, st, 1.0);
    };
    for p in &row.pieces {
        match p {
            Piece::Text { x, base, text, st } => text_out(&mut pm, o + px + x, o + base, text, *st),
            Piece::Pill { x, y, w, h, bg, text, st, tx, base } => {
                if let Some(path) = crate::draw::rrect(o + px + x, o + y, *w, *h, [4.0; 4]) {
                    let mut paint = Paint::default();
                    paint.set_color(Color::from_rgba8(bg[0], bg[1], bg[2], bg[3]));
                    paint.anti_alias = true;
                    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
                text::draw(&mut pm, o + px + tx, o + base, text, *st, 1.0);
            }
        }
    }
    if let Some(ms) = images_too {
        for pl in &row.places {
            if let Some(img) = image(&pl.url) {
                let i = img.frame_at(ms);
                if let Some(src) = tiny_skia::PixmapRef::from_bytes(&img.frames[i], img.w, img.h) {
                    let t = Transform::from_scale(pl.w / img.w as f32, pl.h / img.h as f32).post_translate(o + px + pl.x, o + pl.y);
                    pm.draw_pixmap(0, 0, src, &PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, t, None);
                }
            }
        }
    }
    let blur = shadow_blur(look.shadow);
    if blur > 0.0 {
        pm = with_shadow(&pm, blur)?;
    }
    Some(pm)
}

/// CSS drop-shadow(2px 2px <blur> black): the picture's alpha, blurred, moved by 2 px, black, under the picture
fn with_shadow(pm: &Pixmap, blur: f32) -> Option<Pixmap> {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let src = pm.data();
    let mut a: Vec<f32> = (0..w * h).map(|i| src[i * 4 + 3] as f32).collect();
    // three box blurs come close to a gaussian; CSS's blur value is twice the deviation
    let r = ((blur / 2.0) * 1.2).round().max(1.0) as usize;
    let mut tmp = vec![0f32; w * h];
    for _ in 0..3 {
        box_blur(&a, &mut tmp, w, h, r, true);
        box_blur(&tmp, &mut a, w, h, r, false);
    }
    let mut out = Pixmap::new(w as u32, h as u32)?;
    let d = out.data_mut();
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x as i64 - 2, y as i64 - 2);
            let sa = if sx >= 0 && sy >= 0 { a[sy as usize * w + sx as usize] } else { 0.0 };
            d[(y * w + x) * 4 + 3] = sa.round().clamp(0.0, 255.0) as u8;
        }
    }
    out.draw_pixmap(0, 0, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(out)
}

fn box_blur(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, horizontal: bool) {
    let (n, m) = if horizontal { (h, w) } else { (w, h) };
    let idx = |a: usize, b: usize| if horizontal { a * w + b } else { b * w + a };
    let k = 1.0 / (2 * r + 1) as f32;
    for a in 0..n {
        let mut sum = 0.0;
        for b in 0..=r.min(m - 1) {
            sum += src[idx(a, b)];
        }
        for b in 0..m {
            dst[idx(a, b)] = sum * k;
            if b + r + 1 < m {
                sum += src[idx(a, b + r + 1)];
            }
            if b >= r {
                sum -= src[idx(a, b - r)];
            }
        }
    }
}

/// Fades a picture (premultiplied: every channel)
fn faded(pm: &Pixmap, alpha: f32) -> Option<Pixmap> {
    let mut out = pm.clone();
    let a = alpha.clamp(0.0, 1.0);
    for v in out.data_mut() {
        *v = (*v as f32 * a).round() as u8;
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------------------------
// the source

struct Msg {
    json: Value,
    src: String,
    id: String,
    uid: String,
    born: Instant,
    row: Option<Row>,
    /// image generation the layout was made with (redone when a waited-for picture arrives)
    gen: u64,
    pm: Option<Pixmap>,
    tex: Option<Tex>,
    /// fading out: step of the faded picture now on the GPU
    fade_step: Option<u32>,
}

struct State {
    look: Look,
    msgs: VecDeque<Msg>,
    trash: Vec<Tex>,
    started: Instant,
}

struct Source {
    link: Link,
    state: Mutex<State>,
}

fn read_look(data: *mut c_void) -> Look {
    let api = obs::api();
    unsafe {
        let int = |k: &CStr| (api.obs_data_get_int)(data, k.as_ptr());
        let b = |k: &CStr| (api.obs_data_get_bool)(data, k.as_ptr());
        Look {
            width: int(c"width").clamp(100, 4096) as u32,
            height: int(c"height").clamp(100, 4096) as u32,
            size: int(c"size").clamp(1, 3),
            font: int(c"font").clamp(0, 2),
            shadow: int(c"shadow").clamp(0, 3),
            outline: int(c"outline").clamp(0, 4),
            fade: int(c"fade").clamp(0, 3600) as f32,
            tags: b(c"tags"),
            badges: b(c"badges"),
            bots: !b(c"hide_bots"),
            commands: !b(c"hide_commands"),
            caps: b(c"caps"),
            max: int(c"max").clamp(5, 200) as usize,
        }
    }
}

/// Is this message shown with these settings? (hidden bots and !commands)
pub fn shown(m: &Value, look: &Look) -> bool {
    if m["deleted"].as_bool().unwrap_or(false) {
        return false;
    }
    let user = m["user"].as_str().unwrap_or("").to_lowercase();
    if !look.bots && BOTS.contains(&user.as_str()) {
        return false;
    }
    if !look.commands && m["parts"][0]["t"].as_str().is_some_and(|t| t.starts_with('!')) {
        return false;
    }
    true
}

unsafe extern "C" fn c_name(_: *mut c_void) -> *const c_char {
    c"StreamChat chat (native)".as_ptr()
}

unsafe extern "C" fn c_defaults(data: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        let d = Look::default();
        let int = |k: &CStr, v: i64| (api.obs_data_set_default_int)(data, k.as_ptr(), v);
        int(c"width", d.width as i64);
        int(c"height", d.height as i64);
        int(c"size", d.size);
        int(c"font", d.font);
        int(c"shadow", d.shadow);
        int(c"outline", d.outline);
        int(c"fade", d.fade as i64);
        int(c"max", d.max as i64);
        (api.obs_data_set_default_bool)(data, c"tags".as_ptr(), true);
        (api.obs_data_set_default_bool)(data, c"badges".as_ptr(), true);
    }));
}

fn status_text(connected: bool) -> &'static CStr {
    if connected {
        c"Connected to Floppa StreamChat: the chat of every channel its OBS overlay shows (Settings, OBS overlay there decides which tab)."
    } else {
        c"Floppa StreamChat is not running on this PC (or its OBS overlay is switched off). Start it and this source connects by itself within 5 seconds."
    }
}

unsafe extern "C" fn c_check(props: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        if data.is_null() {
            return false;
        }
        let s = &*(data as *const Source);
        let api = obs::api();
        let info = (api.obs_properties_get)(props, c"info".as_ptr());
        if !info.is_null() {
            (api.obs_property_set_description)(info, status_text(s.link.connected.load(Ordering::Relaxed)).as_ptr());
        }
        true
    }))
    .unwrap_or(false)
}

/// Example messages (the overlay page's demo), so the look can be set without a live chat
pub fn examples() -> Vec<Value> {
    let m = |tag: &str, bg: &str, fg: &str, name: &str, color: &str, badge: Option<(&str, &str)>, words: &[&str]| {
        serde_json::json!({
            "id": format!("demo-{name}-{}", words.join("")), "src": "demo", "tag": tag, "tagBg": bg, "tagFg": fg,
            "name": name, "user": name, "color": color,
            "badges": badge.map(|(l, c)| vec![serde_json::json!({"l": l, "c": c})]).unwrap_or_default(),
            "parts": words.iter().map(|w| serde_json::json!({"t": w})).collect::<Vec<_>>(),
        })
    };
    vec![
        m("TW", "#9146ff", "#ffffff", "pixel_otter", "#ff7f50", Some(("MOD", "#2f9e44")), &["that", "clutch", "was", "clean"]),
        m("YT", "#e51a1a", "#ffffff", "Mara Lindqvist", "#7fd1ff", None, &["hello", "from", "YouTube!"]),
        m("KK", "#53fc18", "#101010", "sleepyfrog_", "#c18cff", Some(("SUB", "#2e8b57")), &["gg", "from", "kick"]),
        m("TT", "#25f4ee", "#101010", "nightowl88", "#ffd54f", None, &["watching", "on", "tiktok"]),
        m("IG", "#d62976", "#ffffff", "floppa.fan", "#00ff7f", None, &["LETS", "GO"]),
    ]
}

unsafe extern "C" fn c_examples(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if data.is_null() {
            return;
        }
        let s = &*(data as *const Source);
        if let Ok(mut q) = s.link.queue.lock() {
            for m in examples() {
                q.push_back(Ev::Msg(m));
            }
        }
    }));
    false
}

unsafe extern "C" fn c_properties(data: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        let connected = !data.is_null() && (*(data as *const Source)).link.connected.load(Ordering::Relaxed);
        (api.obs_properties_add_text)(p, c"info".as_ptr(), status_text(connected).as_ptr(), obs::OBS_TEXT_INFO);
        (api.obs_properties_add_button)(p, c"check".as_ptr(), c"Check the connection again".as_ptr(), c_check);
        (api.obs_properties_add_button)(p, c"examples".as_ptr(), c"Show example messages".as_ptr(), c_examples);
        (api.obs_properties_add_int)(p, c"width".as_ptr(), c"Width".as_ptr(), 100, 4096, 10);
        (api.obs_properties_add_int)(p, c"height".as_ptr(), c"Height".as_ptr(), 100, 4096, 10);
        let list = |key: &CStr, label: &CStr, items: &[(&CStr, i64)]| {
            let l = (api.obs_properties_add_list)(p, key.as_ptr(), label.as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
            for (name, v) in items {
                (api.obs_property_list_add_int)(l, name.as_ptr(), *v);
            }
        };
        list(c"size", c"Size", &[(c"Small", 1), (c"Medium", 2), (c"Large", 3)]);
        list(c"font", c"Font", &[(c"Inter (bold)", 0), (c"Barlow Condensed (bold, narrow)", 1), (c"Sniglet (round)", 2)]);
        list(c"shadow", c"Shadow", &[(c"None", 0), (c"Small", 1), (c"Medium", 2), (c"Large", 3)]);
        list(c"outline", c"Outline", &[(c"None", 0), (c"Thin", 1), (c"Medium", 2), (c"Thick", 3), (c"Very thick", 4)]);
        (api.obs_properties_add_int)(p, c"fade".as_ptr(), c"Fade out after (seconds, 0 = never)".as_ptr(), 0, 3600, 1);
        (api.obs_properties_add_int)(p, c"max".as_ptr(), c"Most messages kept".as_ptr(), 5, 200, 1);
        (api.obs_properties_add_bool)(p, c"tags".as_ptr(), c"Platform icons (or TW, YT text tags: StreamChat, Settings, Appearance)".as_ptr());
        (api.obs_properties_add_bool)(p, c"badges".as_ptr(), c"Badges".as_ptr());
        (api.obs_properties_add_bool)(p, c"hide_bots".as_ptr(), c"Hide bots (Nightbot, StreamElements, ...)".as_ptr());
        (api.obs_properties_add_bool)(p, c"hide_commands".as_ptr(), c"Hide !commands".as_ptr());
        (api.obs_properties_add_bool)(p, c"caps".as_ptr(), c"Upper case".as_ptr());
        p
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn c_create(settings: *mut c_void, _source: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let s = Box::new(Source {
            link: start(),
            state: Mutex::new(State { look: read_look(settings), msgs: VecDeque::new(), trash: Vec::new(), started: Instant::now() }),
        });
        Box::into_raw(s) as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn c_update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(mut st) = s.state.lock() {
            let look = read_look(settings);
            if look != st.look {
                st.look = look;
                let look = st.look.clone();
                st.msgs.retain(|m| shown(&m.json, &look));
                for m in st.msgs.iter_mut() {
                    m.row = None; // laid out again with the new look
                }
            }
        }
    }));
}

unsafe extern "C" fn c_destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = Box::from_raw(data as *mut Source);
        s.link.stop.store(true, Ordering::Relaxed);
        let api = obs::api();
        (api.obs_enter_graphics)();
        if let Ok(mut st) = s.state.lock() {
            let mut all: Vec<Tex> = st.trash.drain(..).collect();
            for m in st.msgs.iter_mut() {
                all.extend(m.tex.take());
            }
            for t in all {
                (api.gs_texture_destroy)(t.tex);
            }
        }
        (api.obs_leave_graphics)();
    }));
}

unsafe extern "C" fn c_width(data: *mut c_void) -> u32 {
    if data.is_null() {
        return 0;
    }
    (*(data as *const Source)).state.lock().map(|s| s.look.width).unwrap_or(0)
}

unsafe extern "C" fn c_height(data: *mut c_void) -> u32 {
    if data.is_null() {
        return 0;
    }
    (*(data as *const Source)).state.lock().map(|s| s.look.height).unwrap_or(0)
}

unsafe extern "C" fn c_tick(data: *mut c_void, _: f32) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| tick(s)));
}

unsafe extern "C" fn c_render(data: *mut c_void, _: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| render(s)));
}

fn retire(st: &mut State, m: Msg) {
    if let Some(t) = m.tex {
        st.trash.push(t);
    }
}

fn tick(s: &Source) {
    let events: Vec<Ev> = s.link.queue.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
    let Ok(mut st) = s.state.lock() else { return };
    let now = Instant::now();
    for ev in events {
        match ev {
            Ev::Reset => {
                let old: Vec<Msg> = st.msgs.drain(..).collect();
                for m in old {
                    retire(&mut st, m);
                }
            }
            Ev::Msg(v) => {
                if !shown(&v, &st.look) {
                    continue;
                }
                let s_ = |k: &str| v[k].as_str().unwrap_or("").to_string();
                let m = Msg { src: s_("src"), id: s_("id"), uid: s_("uid"), json: v, born: now, row: None, gen: 0, pm: None, tex: None, fade_step: None };
                st.msgs.push_back(m);
            }
            Ev::Del { src, id } => {
                let (keep, gone): (VecDeque<Msg>, VecDeque<Msg>) = st.msgs.drain(..).partition(|m| !(m.src == src && m.id == id && !id.is_empty()));
                st.msgs = keep;
                for m in gone {
                    retire(&mut st, m);
                }
            }
            Ev::ClearUser { src, uid } => {
                let (keep, gone): (VecDeque<Msg>, VecDeque<Msg>) = st.msgs.drain(..).partition(|m| !(m.src == src && m.uid == uid && !uid.is_empty()));
                st.msgs = keep;
                for m in gone {
                    retire(&mut st, m);
                }
            }
            Ev::Clear(src) => {
                let (keep, gone): (VecDeque<Msg>, VecDeque<Msg>) = st.msgs.drain(..).partition(|m| m.src != src);
                st.msgs = keep;
                for m in gone {
                    retire(&mut st, m);
                }
            }
        }
    }
    let look = st.look.clone();
    // faded out or too many: gone
    while st.msgs.len() > look.max {
        if let Some(m) = st.msgs.pop_front() {
            retire(&mut st, m);
        }
    }
    if look.fade > 0.0 {
        while st.msgs.front().is_some_and(|m| now.duration_since(m.born).as_secs_f32() >= look.fade + FADE_OUT) {
            if let Some(m) = st.msgs.pop_front() {
                retire(&mut st, m);
            }
        }
    }
    // lay out what is new or changed, newest first, only as far up as the source shows
    let gen = images().gen.load(Ordering::Relaxed);
    let ms = now.duration_since(st.started).as_millis() as u64;
    let mut used = 0.0;
    let limit = look.height as f32;
    for m in st.msgs.iter_mut().rev() {
        if used > limit + 200.0 {
            break;
        }
        let redo = m.row.is_none() || (m.row.as_ref().is_some_and(|r| r.waiting) && m.gen != gen);
        if redo {
            let row = layout(&m.json, &look);
            m.gen = gen;
            m.pm = draw_row(&row, &look, None);
            m.row = Some(row);
            m.fade_step = None;
        }
        used += m.row.as_ref().map(|r| r.h).unwrap_or(0.0);
        // fading out: one picture with the pictures in it, faded in 16 steps
        if look.fade > 0.0 {
            let age = now.duration_since(m.born).as_secs_f32();
            if age >= look.fade {
                let step = (((age - look.fade) / FADE_OUT).clamp(0.0, 1.0) * 16.0).round() as u32;
                if m.fade_step != Some(step) {
                    m.fade_step = Some(step);
                    if let Some(row) = m.row.as_ref() {
                        m.pm = draw_row(row, &look, Some(ms)).and_then(|p| faded(&p, 1.0 - step as f32 / 16.0));
                    }
                }
            }
        }
    }
}

fn render(s: &Source) {
    let Ok(mut st) = s.state.lock() else { return };
    let api = obs::api();
    let ms = st.started.elapsed().as_millis() as u64;
    let look = st.look.clone();
    unsafe {
        for t in st.trash.drain(..) {
            (api.gs_texture_destroy)(t.tex);
        }
        let effect = (api.obs_get_base_effect)(obs::OBS_EFFECT_DEFAULT);
        let image_param = (api.gs_effect_get_param_by_name)(effect, c"image".as_ptr());
        // our pictures already hold screen colors: without this, windows that draw in linear light (the preview in a
        // source's settings) show them washed out
        let srgb = (api.gs_framebuffer_srgb_enabled)();
        (api.gs_enable_framebuffer_srgb)(false);
        (api.gs_blend_state_push)();
        (api.gs_enable_blending)(true);
        (api.gs_blend_function)(obs::GS_BLEND_ONE, obs::GS_BLEND_INVSRCALPHA);
        let draw = |tex: *mut c_void, x: f32, y: f32, w: u32, h: u32| {
            (api.gs_matrix_push)();
            (api.gs_matrix_translate3f)(x.round(), y.round(), 0.0);
            (api.gs_effect_set_texture)(image_param, tex);
            while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
                (api.gs_draw_sprite)(tex, 0, w, h);
            }
            (api.gs_matrix_pop)();
        };
        // newest at the bottom, older ones above, as far as the source reaches
        let mut y = look.height as f32 - PAD;
        let fade = look.fade;
        let mut im = images().map.lock().ok();
        for m in st.msgs.iter_mut().rev() {
            let Some(h) = m.row.as_ref().map(|r| r.h) else { continue };
            y -= h;
            if y + h < 0.0 {
                break;
            }
            if let Some(p) = m.pm.take() {
                Tex::upload(&mut m.tex, &p);
            }
            if let Some(t) = m.tex.as_ref() {
                draw(t.tex, -MARGIN, y - MARGIN, t.w, t.h);
            }
            let fading = fade > 0.0 && m.born.elapsed().as_secs_f32() >= fade;
            if fading {
                continue; // the pictures are in the faded picture
            }
            let Some(map) = im.as_mut() else { continue };
            for pl in m.row.as_ref().map(|r| r.places.as_slice()).unwrap_or(&[]) {
                // every picture on screen is asked for here: the layout only asks for those whose size it doesn't know
                ask(map, &images().tx, &pl.url);
                if let Some(ImgState::Ready(img, texs, used)) = map.get_mut(&pl.url) {
                    *used = Instant::now();
                    let i = img.frame_at(ms);
                    if texs.len() < img.frames.len() {
                        texs.resize_with(img.frames.len(), || None);
                    }
                    if texs[i].is_none() {
                        let data = [img.frames[i].as_ptr()];
                        let t = (api.gs_texture_create)(img.w, img.h, obs::GS_RGBA, 1, data.as_ptr(), 0);
                        if !t.is_null() {
                            texs[i] = Some(GpuTex(Tex { tex: t, w: img.w, h: img.h }));
                        }
                    }
                    if let Some(GpuTex(t)) = texs[i].as_ref() {
                        (api.gs_matrix_push)();
                        (api.gs_matrix_translate3f)((PAD + pl.x).round(), (y + pl.y).round(), 0.0);
                        (api.gs_effect_set_texture)(image_param, t.tex);
                        while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
                            (api.gs_draw_sprite)(t.tex, 0, pl.w.round().max(1.0) as u32, pl.h.round().max(1.0) as u32);
                        }
                        (api.gs_matrix_pop)();
                    }
                }
            }
        }
        // pictures not shown for 10 minutes are let go
        if let Some(map) = im.as_mut() {
            if ms % 5000 < 20 {
                map.retain(|_, v| match v {
                    ImgState::Ready(_, texs, used) if used.elapsed() > Duration::from_secs(600) => {
                        for GpuTex(t) in texs.drain(..).flatten() {
                            (api.gs_texture_destroy)(t.tex);
                        }
                        false
                    }
                    _ => true,
                });
            }
        }
        drop(im);
        (api.gs_blend_state_pop)();
        (api.gs_enable_framebuffer_srgb)(srgb);
    }
}

/// Registers "StreamChat chat (native)" (called from obs_module_load after obs::init)
pub fn register() {
    let info = obs::obs_source_info {
        id: c"floppa_streamchat_chat".as_ptr(),
        type_: obs::OBS_SOURCE_TYPE_INPUT,
        output_flags: obs::OBS_SOURCE_VIDEO | obs::OBS_SOURCE_CUSTOM_DRAW,
        get_name: Some(c_name),
        create: Some(c_create),
        destroy: Some(c_destroy),
        get_width: Some(c_width),
        get_height: Some(c_height),
        get_defaults: Some(c_defaults),
        get_properties: Some(c_properties),
        update: Some(c_update),
        activate: None,
        deactivate: None,
        show: None,
        hide: None,
        video_tick: Some(c_tick),
        video_render: Some(c_render),
        filter_video: None,
        filter_audio: None,
        enum_active_sources: None,
        save: None,
        load: None,
        mouse_click: None,
        mouse_move: None,
        mouse_wheel: None,
        focus: None,
        key_click: None,
        filter_remove: None,
        type_data: std::ptr::null_mut(),
        free_type_data: None,
        audio_render: None,
        enum_all_sources: None,
        transition_start: None,
        transition_stop: None,
        get_defaults2: None,
        get_properties2: None,
        audio_mix: None,
        icon_type: obs::OBS_ICON_TYPE_BROWSER,
    };
    unsafe { (obs::api().obs_register_source_s)(&info, std::mem::size_of::<obs::obs_source_info>()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_and_draws() {
        let look = Look::default();
        for m in examples() {
            let row = layout(&m, &look);
            assert!(row.h >= 75.0, "{}", row.h);
            assert!(draw_row(&row, &look, None).is_some());
        }
        // a long message wraps into more lines
        let long = serde_json::json!({"name": "a", "color": "#ffffff",
            "parts": (0..40).map(|i| serde_json::json!({"t": format!("word{i}")})).collect::<Vec<_>>()});
        assert!(layout(&long, &look).h >= 3.0 * 75.0);
        // a system line on top
        let sub = serde_json::json!({"sys": "kian subscribed for 3 months", "name": "kian", "parts": [{"t": "hi"}]});
        assert!(layout(&sub, &look).h > 75.0);
        // bots and commands
        let bot = serde_json::json!({"user": "nightbot", "parts": [{"t": "!discord"}]});
        assert!(shown(&bot, &look));
        let strict = Look { bots: false, commands: false, ..Look::default() };
        assert!(!shown(&bot, &strict));
    }

    #[test]
    fn asks_for_missing_and_failed_pictures() {
        let (tx, rx) = channel::<String>();
        let tx = Mutex::new(tx);
        let mut m = HashMap::new();
        ask(&mut m, &tx, "a");
        ask(&mut m, &tx, "a");
        assert_eq!(rx.try_iter().count(), 1); // once while it loads
        m.insert("a".into(), ImgState::Failed(Instant::now(), 1));
        ask(&mut m, &tx, "a");
        assert_eq!(rx.try_iter().count(), 0); // not again at once
        if let Some(old) = Instant::now().checked_sub(Duration::from_secs(6)) {
            m.insert("a".into(), ImgState::Failed(old, 1));
            ask(&mut m, &tx, "a");
            ask(&mut m, &tx, "a");
            assert_eq!(rx.try_iter().count(), 1);
            m.insert("a".into(), ImgState::Failed(old, 2));
            ask(&mut m, &tx, "a");
            assert_eq!(rx.try_iter().count(), 0); // waits longer each time
        }
    }

    #[test]
    fn frames_format() {
        let mut b = b"FRM1".to_vec();
        for v in [2u32, 1, 2, 100, 50] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[255, 0, 0, 255, 0, 0, 255, 128, 1, 2, 3, 0, 9, 9, 9, 255]);
        let i = parse_frames(&b).unwrap();
        assert_eq!((i.w, i.h, i.frames.len()), (2, 1, 2));
        assert_eq!(i.frames[0][4..8], [0, 0, 128, 128]); // premultiplied
        assert_eq!((i.frame_at(0), i.frame_at(120), i.frame_at(160)), (0, 1, 0));
        assert!(parse_frames(b"FRM1").is_none());
        assert_eq!(escape("https://a.b/c d"), "https%3A%2F%2Fa.b%2Fc%20d");
    }
}
