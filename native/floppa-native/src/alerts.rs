//! "Stream alerts (native)": subs, gifts, raids, bits, follows, Super Chats and TikTok gifts of the streamer's own
//! channels, drawn by Floppa Studio itself instead of a StreamElements browser source (docs/NATIVE.md).
//!
//! The alerts come from Floppa StreamChat on this PC (http://127.0.0.1:17565/alerts, server-sent events, one JSON per
//! alert; Settings, OBS overlay in StreamChat has a test button). One alert at a time, the others wait in line. Each
//! alert is one small picture, drawn again only while it moves in or out. An optional sound (MP3, WAV, OGG, FLAC)
//! plays with each alert through the source's own audio, so it shows up in the mixer and can be turned down there.
//!
//! Safety: every OBS callback is wrapped in catch_unwind; the connection only reads from 127.0.0.1; a missing app or
//! a broken sound file only means no alert or no sound.

use crate::draw::rrect;
use crate::obs;
use crate::text::{self, Face, Style};
use crate::Tex;
use serde_json::Value;
use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CStr};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, Paint, Pixmap, Transform};

pub const PORT: u16 = 17_565;

/// One alert as Floppa StreamChat sends it
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub kind: String,
    pub platform: String,
    pub color: u32,
    pub name: String,
    pub title: String,
    pub text: String,
    /// a preview while the source's settings are open: no sound
    pub silent: bool,
    /// the platform's icon (StreamChat's "Platform icons", on by default), shown instead of the text tag; the
    /// picture comes from StreamChat's /img like the native chat's
    pub icon: String,
}

impl Alert {
    pub fn from_json(v: &Value) -> Option<Alert> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").chars().take(300).collect::<String>();
        let color = u32::from_str_radix(s("color").trim_start_matches('#'), 16).unwrap_or(0x9146ff);
        let a = Alert { kind: s("kind"), platform: s("platform"), color, name: s("name"), title: s("title"), text: s("text"), silent: false, icon: s("icon") };
        (!a.title.is_empty() || !a.name.is_empty()).then_some(a)
    }

    /// The big word on top of the card
    fn label(&self) -> &'static str {
        match self.kind.as_str() {
            "sub" => "NEW SUB",
            "gift" => "GIFT",
            "raid" => "RAID",
            "bits" => "BITS",
            "follow" => "NEW FOLLOWER",
            "superchat" => "SUPER CHAT",
            "member" => "NEW MEMBER",
            "paid" => "SUPPORT",
            _ => "ALERT",
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// connection to Floppa StreamChat

struct Link {
    stop: Arc<AtomicBool>,
    queue: Arc<Mutex<VecDeque<Alert>>>,
    /// connected to Floppa StreamChat right now (shown in the source's settings)
    connected: Arc<AtomicBool>,
}

fn start() -> Link {
    let link = Link {
        stop: Arc::new(AtomicBool::new(false)),
        queue: Arc::new(Mutex::new(VecDeque::new())),
        connected: Arc::new(AtomicBool::new(false)),
    };
    let (stop, queue, connected) = (link.stop.clone(), link.queue.clone(), link.connected.clone());
    let _ = std::thread::Builder::new().name("floppa-native alerts".into()).spawn(move || {
        let mut said = false;
        while !stop.load(Ordering::Relaxed) {
            let r = listen(&stop, &queue, &connected);
            connected.store(false, Ordering::Relaxed);
            match r {
                Ok(()) => {}
                Err(e) if !said => {
                    obs::log(obs::LOG_INFO, &format!("alerts: Floppa StreamChat not reachable ({e}), trying again every 5 s"));
                    said = true;
                }
                Err(_) => {}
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

fn listen(stop: &AtomicBool, queue: &Mutex<VecDeque<Alert>>, connected: &AtomicBool) -> Result<(), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(1)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
    write!(s, "GET /alerts HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nAccept: text/event-stream\r\n\r\n").map_err(|e| e.to_string())?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    let mut header_done = false;
    let mut data = String::new();
    let mut quiet = Instant::now();
    obs::log(obs::LOG_INFO, "alerts: connected to Floppa StreamChat");
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // StreamChat says something at least every 15 s: silence for a minute means it is gone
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
                return Err(format!("Floppa StreamChat answered {l}"));
            }
            header_done = l.is_empty();
            if header_done {
                connected.store(true, Ordering::Relaxed);
            }
            continue;
        }
        if l.is_empty() {
            if let Some(a) = serde_json::from_str::<Value>(&data).ok().as_ref().and_then(Alert::from_json) {
                if let Ok(mut q) = queue.lock() {
                    if q.len() < 50 {
                        q.push_back(a);
                    }
                }
            }
            data.clear();
        } else if let Some(v) = l.strip_prefix("data:") {
            data.push_str(v.strip_prefix(' ').unwrap_or(v));
            if data.len() > 64 * 1024 {
                return Err("alert too big".into());
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the card

pub const CARD_W: f32 = 640.0;
const PAD: f32 = 26.0;

// kianfloppa.pages.dev's colors (index.html :root): card, card2, text, muted, accent, accent2
const CARD: u32 = 0x17171b;
const CARD2: u32 = 0x202026;
const TEXT: u32 = 0xf4f4f6;
const MUTED: u32 = 0xa6a6b0;
const GOLD: u32 = 0xffcf3f;
const ORANGE: u32 = 0xff8a3d;

fn rgba(c: u32, a: f32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0).round() as u8)
}

fn col(c: u32) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

struct Lines {
    name: String,
    title: Vec<String>,
    text: Vec<String>,
}

/// The font of the name: 0 Inter (default), 1 Sniglet (Floppa games), 2 Barlow Condensed
fn name_face(font: i64) -> (Face, f32) {
    match font {
        1 => (Face::S, 50.0),
        2 => (Face::B, 54.0),
        _ => (Face::I6, 44.0),
    }
}

/// label pill text, name, event line, message
fn styles(s: f32, font: i64) -> (Style, Style, Style, Style) {
    let label = Style { face: Face::I6, px: 17.0 * s, color: col(0x2a1d00), spacing: 1.2 * s };
    let (face, px) = name_face(font);
    let name = Style { face, px: px * s, color: col(TEXT), spacing: 0.0 };
    let title = Style { face: Face::I6, px: 21.0 * s, color: col(MUTED), spacing: 0.0 };
    let text = Style { face: Face::I4, px: 21.0 * s, color: col(TEXT), spacing: 0.0 };
    (label, name, title, text)
}

fn layout(a: &Alert, s: f32, font: i64) -> Lines {
    let (_, name_st, title_st, text_st) = styles(s, font);
    let inner = (CARD_W - 2.0 * PAD) * s;
    let mut title = text::wrap(&a.title, title_st, inner);
    title.truncate(3);
    let mut body = if a.text.trim().is_empty() { Vec::new() } else { text::wrap(a.text.trim(), text_st, inner - 28.0 * s) };
    body.truncate(3);
    Lines { name: text::fit(&a.name, name_st, inner), title, text: body }
}

/// The card's height in its own (unscaled) pixels
pub fn card_height(a: &Alert, font: i64) -> f32 {
    let l = layout(a, 1.0, font);
    let mut h = PAD + 34.0 + 64.0;
    h += l.title.len() as f32 * 29.0;
    if !l.text.is_empty() {
        h += 14.0 + l.text.len() as f32 * 28.0 + 16.0;
    }
    h + PAD
}

/// Room around the card for its golden glow
pub const GLOW: f32 = 24.0;

/// Draws one alert card at scale `s`, faded by `alpha`, in kianfloppa.pages.dev's style (like its Patreon card:
/// dark card, golden border and glow, gold-to-orange pill, Sniglet). `shine` (0..1) is the light sweeping across once.
pub fn card(a: &Alert, s: f32, alpha: f32, shine: Option<f32>, font: i64) -> Option<Pixmap> {
    let g = GLOW * s;
    let w = (CARD_W * s).ceil();
    let h = (card_height(a, font) * s).ceil();
    let mut pm = Pixmap::new((w + 2.0 * g) as u32, (h + 2.0 * g) as u32)?;
    let alpha = alpha.clamp(0.0, 1.0);
    let (x0, y0) = (g, g);
    let r = 18.0 * s;
    let mut paint = Paint::default();
    paint.anti_alias = true;
    // golden glow: a few soft rings behind the card (box-shadow 0 8px 30px rgba(255,180,40,.12))
    for i in (1..=8).rev() {
        let k = i as f32 / 8.0;
        let spread = g * k;
        if let Some(p) = rrect(x0 - spread, y0 - spread + 6.0 * s * k, w + 2.0 * spread, h + 2.0 * spread, [r + spread; 4]) {
            paint.set_color(rgba(0xffb428, 0.035 * (1.0 - k * 0.7) * alpha));
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    // the card: a dark gradient (#2a2110 -> #1c1709 on the site's Patreon card) under the site's card color
    let Some(body) = rrect(x0, y0, w, h, [r; 4]) else { return Some(pm) };
    if let Some(sh) = tiny_skia::LinearGradient::new(
        tiny_skia::Point::from_xy(x0, y0),
        tiny_skia::Point::from_xy(x0 + w, y0 + h),
        vec![tiny_skia::GradientStop::new(0.0, rgba(0x241d12, 0.97 * alpha)), tiny_skia::GradientStop::new(1.0, rgba(CARD, 0.97 * alpha))],
        tiny_skia::SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = sh;
        pm.fill_path(&body, &paint, FillRule::Winding, Transform::identity(), None);
        paint.shader = tiny_skia::Shader::SolidColor(Color::BLACK);
    }
    // golden border (1px rgba(255,207,63,.55))
    let mut stroke = tiny_skia::Stroke::default();
    stroke.width = (1.5 * s).max(1.0);
    paint.set_color(rgba(GOLD, 0.55 * alpha));
    pm.stroke_path(&body, &paint, &stroke, Transform::identity(), None);
    // the light sweeping across once (the site's kfshine)
    if let Some(t) = shine {
        let mut mask = tiny_skia::Mask::new(pm.width(), pm.height())?;
        mask.fill_path(&body, FillRule::Winding, true, Transform::identity());
        let band = w * 0.4;
        let cx = x0 - band + (w + 2.0 * band) * t;
        if let Some(sh) = tiny_skia::LinearGradient::new(
            tiny_skia::Point::from_xy(cx - band / 2.0, y0),
            tiny_skia::Point::from_xy(cx + band / 2.0, y0 + h * 0.35),
            vec![
                tiny_skia::GradientStop::new(0.0, rgba(0xffe696, 0.0)),
                tiny_skia::GradientStop::new(0.5, rgba(0xffe696, 0.16 * alpha)),
                tiny_skia::GradientStop::new(1.0, rgba(0xffe696, 0.0)),
            ],
            tiny_skia::SpreadMode::Pad,
            Transform::identity(),
        ) {
            paint.shader = sh;
            pm.fill_path(&body, &paint, FillRule::Winding, Transform::identity(), Some(&mask));
            paint.shader = tiny_skia::Shader::SolidColor(Color::BLACK);
        }
    }
    let (label_st, name_st, title_st, text_st) = styles(s, font);
    let l = layout(a, s, font);
    let x = x0 + PAD * s;
    let mut y = y0 + PAD * s;
    // the label as a gold-to-orange pill ("NEW SUB"), then the platform tag in its own color
    let lw = text::width(a.label(), label_st) + 22.0 * s;
    let ph = 28.0 * s;
    if let Some(p) = rrect(x, y, lw, ph, [ph / 2.0; 4]) {
        if let Some(sh) = tiny_skia::LinearGradient::new(
            tiny_skia::Point::from_xy(x, y),
            tiny_skia::Point::from_xy(x + lw, y + ph),
            vec![tiny_skia::GradientStop::new(0.0, rgba(0xffd75e, alpha)), tiny_skia::GradientStop::new(1.0, rgba(0xe8a317, alpha))],
            tiny_skia::SpreadMode::Pad,
            Transform::identity(),
        ) {
            paint.shader = sh;
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
            paint.shader = tiny_skia::Shader::SolidColor(Color::BLACK);
        }
    }
    let (la, ld) = text::ascent_descent(label_st.face, label_st.px);
    let base = y + (ph + la - ld) / 2.0;
    text::draw(&mut pm, x + 11.0 * s, base, a.label(), label_st, alpha);
    let icon = (!a.icon.is_empty()).then(|| crate::chat::image(&a.icon)).flatten();
    if let Some(img) = icon {
        // the platform's icon, as big as the label pill
        if let Some(src) = tiny_skia::PixmapRef::from_bytes(&img.frames[0], img.w, img.h) {
            let t = Transform::from_scale(ph / img.w as f32, ph / img.h as f32).post_translate(x + lw + 8.0 * s, y);
            let paint = tiny_skia::PixmapPaint { opacity: alpha.clamp(0.0, 1.0), quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
            pm.draw_pixmap(0, 0, src, &paint, t, None);
        }
    } else if !a.platform.is_empty() {
        let lum = 0.299 * ((a.color >> 16) & 255) as f32 + 0.587 * ((a.color >> 8) & 255) as f32 + 0.114 * (a.color & 255) as f32;
        let tag_st = Style { face: Face::I6, px: 15.0 * s, color: col(if lum > 160.0 { 0x101010 } else { 0xffffff }), spacing: 0.8 * s };
        let tx = x + lw + 8.0 * s;
        let tw = text::width(&a.platform, tag_st) + 16.0 * s;
        if let Some(p) = rrect(tx, y, tw, ph, [ph / 2.0; 4]) {
            paint.set_color(rgba(a.color, alpha));
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        let (ta, td) = text::ascent_descent(tag_st.face, tag_st.px);
        text::draw(&mut pm, tx + 8.0 * s, y + (ph + ta - td) / 2.0, &a.platform, tag_st, alpha);
    }
    y += 34.0 * s;
    // the name (Inter by default; Sniglet or Barlow Condensed in the source's settings)
    let (na, _) = text::ascent_descent(name_st.face, name_st.px);
    text::draw(&mut pm, x, y + na + 4.0 * s, &l.name, name_st, alpha);
    y += 64.0 * s;
    let (ta, _) = text::ascent_descent(title_st.face, title_st.px);
    for t in &l.title {
        text::draw(&mut pm, x, y + ta, t, title_st, alpha);
        y += 29.0 * s;
    }
    if !l.text.is_empty() {
        // the message in its own inner box (the site's card2), with a gold bar on its left
        y += 14.0 * s;
        let bh = l.text.len() as f32 * 28.0 * s + 16.0 * s;
        if let Some(p) = rrect(x, y, w - 2.0 * PAD * s, bh, [10.0 * s; 4]) {
            paint.set_color(rgba(CARD2, 0.95 * alpha));
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        if let Some(p) = rrect(x, y, 4.0 * s, bh, [10.0 * s, 0.0, 0.0, 10.0 * s]) {
            paint.set_color(rgba(ORANGE, alpha));
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        let (xa, _) = text::ascent_descent(text_st.face, text_st.px);
        let mut ty = y + 8.0 * s;
        for t in &l.text {
            text::draw(&mut pm, x + 16.0 * s, ty + xa, t, text_st, alpha);
            ty += 28.0 * s;
        }
    }
    Some(pm)
}

// ---------------------------------------------------------------------------------------------------------------
// sound: decoded once per file, played through the source's own audio in small, timed pieces

struct Sound {
    rate: u32,
    /// stereo, interleaved
    samples: Arc<Vec<f32>>,
}

fn decode(path: &str) -> Result<Sound, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = std::path::Path::new(path).extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("no audio in the file")?.clone();
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
    let rate = track.codec_params.sample_rate.ok_or("no sample rate")?;
    let mut out: Vec<f32> = Vec::new();
    // at most 30 s of sound
    let max = rate as usize * 2 * 30;
    while out.len() < max {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => break,
        };
        if packet.track_id() != track.id {
            continue;
        }
        let buf = match dec.decode(&packet) {
            Ok(b) => b,
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *buf.spec();
        let ch = spec.channels.count().max(1);
        let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        for frame in sb.samples().chunks(ch) {
            let l = frame[0];
            let r = if ch > 1 { frame[1] } else { frame[0] };
            out.push(l);
            out.push(r);
        }
    }
    if out.is_empty() {
        return Err("no sound decoded".into());
    }
    Ok(Sound { rate, samples: Arc::new(out) })
}

/// Plays `snd` on `source` at `volume` (0..1) from now, in 20 ms pieces with their own times, on its own thread
fn play(source: usize, snd: &Sound, volume: f32, stop: Arc<AtomicBool>) {
    let (rate, samples) = (snd.rate, snd.samples.clone());
    let _ = std::thread::Builder::new().name("floppa-native alert sound".into()).spawn(move || {
        let api = obs::api();
        let chunk = (rate / 50).max(1) as usize; // 20 ms
        let start_ns = unsafe { (api.os_gettime_ns)() };
        let begun = Instant::now();
        let mut buf: Vec<f32> = Vec::with_capacity(chunk * 2);
        let mut frame = 0usize;
        let total = samples.len() / 2;
        while frame < total && !stop.load(Ordering::Relaxed) {
            let n = chunk.min(total - frame);
            buf.clear();
            buf.extend(samples[frame * 2..(frame + n) * 2].iter().map(|v| v * volume));
            let mut data = [std::ptr::null::<u8>(); 8];
            data[0] = buf.as_ptr() as *const u8;
            let a = obs::obs_source_audio {
                data,
                frames: n as u32,
                speakers: obs::SPEAKERS_STEREO,
                format: obs::AUDIO_FORMAT_FLOAT,
                samples_per_sec: rate,
                timestamp: start_ns + (frame as u64 * 1_000_000_000 / rate as u64),
            };
            unsafe { (api.obs_source_output_audio)(source as *mut c_void, &a) };
            frame += n;
            // stay about 100 ms ahead of real time
            let due = Duration::from_nanos(frame as u64 * 1_000_000_000 / rate as u64);
            let ahead = due.saturating_sub(begun.elapsed());
            if ahead > Duration::from_millis(100) {
                std::thread::sleep(ahead - Duration::from_millis(100));
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// the source

const IN_S: f32 = 0.5;
const OUT_S: f32 = 0.4;

struct Showing {
    alert: Alert,
    born: Instant,
    leaving: Option<Instant>,
    pm: Option<Pixmap>,
    tex: Option<Tex>,
    /// what the picture was last drawn for (scale, alpha step); None = draw again
    drawn: Option<(f32, u32)>,
    alpha: f32,
    slide: f32,
}

/// The alert types with their settings keys: on/off "show_<key>", sound "sound_<key>"
pub(crate) const KINDS: &[(&str, &CStr, &CStr, &CStr, &CStr)] = &[
    ("follow", c"show_follow", c"sound_follow", c"Follows", c"pick_follow"),
    ("sub", c"show_sub", c"sound_sub", c"Subs", c"pick_sub"),
    ("gift", c"show_gift", c"sound_gift", c"Gift subs and TikTok gifts", c"pick_gift"),
    ("raid", c"show_raid", c"sound_raid", c"Raids", c"pick_raid"),
    ("bits", c"show_bits", c"sound_bits", c"Bits", c"pick_bits"),
    ("superchat", c"show_superchat", c"sound_superchat", c"Super Chats, members and other paid messages", c"pick_superchat"),
];

/// Built-in sounds (sounds/CREDITS.md): value in the settings, name in the list, file next to floppa-native.dll
pub(crate) const BUILTIN: &[(&CStr, &CStr, &str)] = &[
    (c"rise", c"Rise", "rhea.ogg"),
    (c"spark", c"Spark", "carme.ogg"),
    (c"bright", c"Bright", "tethys.ogg"),
    (c"pop", c"Pop", "europa.ogg"),
    (c"chime", c"Chime", "ariel.ogg"),
    (c"steel", c"Steel drums", "steel.ogg"),
    (c"pizzicato", c"Pizzicato", "pizzicato.ogg"),
    (c"sax", c"Sax", "sax.ogg"),
    (c"8bit", c"8-bit", "8bit.ogg"),
];

/// The built-in sound for every alert until one is picked
pub(crate) const DEFAULT_SOUND: &CStr = c"rise";

/// Folder of the built-in sounds: floppa-native-sounds next to floppa-native.dll
fn sounds_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
            fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
        }
        // GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT
        let mut module: *mut c_void = std::ptr::null_mut();
        let mut buf = [0u16; 1024];
        let n = unsafe {
            if GetModuleHandleExW(0x4 | 0x2, sounds_dir as *const u16, &mut module) == 0 {
                0
            } else {
                GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32)
            }
        };
        if n > 0 && (n as usize) < buf.len() {
            let dll = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]));
            if let Some(dir) = dll.parent() {
                return dir.join("floppa-native-sounds");
            }
        }
    }
    #[cfg(not(windows))]
    {
        // the folder of this module's own .so file
        let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
        if unsafe { libc::dladdr(sounds_dir as *const c_void, &mut info) } != 0 && !info.dli_fname.is_null() {
            let so = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) }.to_string_lossy().into_owned();
            if let Some(dir) = std::path::Path::new(&so).parent() {
                return dir.join("floppa-native-sounds");
            }
        }
    }
    std::path::PathBuf::from("floppa-native-sounds")
}

/// The sound file for a list value: None for no sound, Some("") for "the same as every alert"
pub(crate) fn pick_path(pick: &str, own: &str) -> Option<String> {
    match pick {
        "none" => None,
        "file" => (!own.is_empty()).then(|| own.to_string()),
        "same" => Some(String::new()),
        v => BUILTIN.iter().find(|b| b.0.to_bytes() == v.as_bytes()).map(|b| sounds_dir().join(b.2).to_string_lossy().into_owned()),
    }
}

/// Which KINDS entry an alert kind belongs to (members and other paid messages go with Super Chats)
fn kind_key(kind: &str) -> &'static str {
    match kind {
        "follow" | "sub" | "gift" | "raid" | "bits" => KINDS.iter().find(|k| k.0 == kind).map(|k| k.0).unwrap_or("superchat"),
        _ => "superchat",
    }
}

struct Settings {
    seconds: f32,
    /// 0 top, 1 middle, 2 bottom
    position: i64,
    /// card size in percent
    size: f32,
    /// font of the name (name_face)
    font: i64,
    /// sound for every alert without its own (None: no sound)
    sound_path: Option<String>,
    volume: f32,
    /// per KINDS entry: shown, its sound (Some(""): the same as every alert)
    kinds: Vec<(bool, Option<String>)>,
}

impl Settings {
    fn shows(&self, kind: &str) -> bool {
        let k = kind_key(kind);
        KINDS.iter().position(|e| e.0 == k).map(|i| self.kinds[i].0).unwrap_or(true)
    }
    fn sound_for(&self, kind: &str) -> String {
        let k = kind_key(kind);
        let own = KINDS.iter().position(|e| e.0 == k).map(|i| self.kinds[i].1.clone()).unwrap_or(Some(String::new()));
        match own {
            Some(p) if p.is_empty() => self.sound_path.clone().unwrap_or_default(),
            Some(p) => p,
            None => String::new(),
        }
    }
}

struct State {
    /// version of the shared setup in `settings`
    setup_ver: u64,
    /// the source's settings window was opened lately: changes there show a preview
    editing_until: Option<Instant>,
    size: (u32, u32),
    showing: Option<Showing>,
    settings: Settings,
    sound: Option<(String, Option<Sound>)>,
    trash: Vec<Tex>,
}

struct Source {
    link: Link,
    source: usize,
    sound_stop: Arc<AtomicBool>,
    state: Mutex<State>,
}

/// The setup from 0.7.0 and 0.7.1, when each source had all settings itself (the first source brings it over once)
fn legacy_setup(data: *mut c_void) -> Option<crate::alert_setup::Setup> {
    let api = obs::api();
    unsafe {
        let user = |k: &CStr| (api.obs_data_has_user_value)(data, k.as_ptr());
        let any = [c"seconds", c"font", c"volume", c"sound", c"sound_pick"].iter().any(|k| user(k)) || KINDS.iter().any(|k| user(k.1) || user(k.2) || user(k.4));
        if !any {
            return None;
        }
        let string = |k: &CStr| {
            let p = (api.obs_data_get_string)(data, k.as_ptr());
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        };
        let pick = |pick: &CStr, path: &CStr, default: &str| {
            let own = string(path);
            let p = if user(pick) { string(pick) } else if !own.is_empty() { "file".into() } else { default.to_string() };
            if p == "file" { if own.is_empty() { "none".into() } else { format!("file:{own}") } } else { p }
        };
        let d = crate::alert_setup::Setup::default();
        Some(crate::alert_setup::Setup {
            seconds: if user(c"seconds") { (api.obs_data_get_int)(data, c"seconds".as_ptr()).clamp(2, 30) } else { d.seconds },
            font: (api.obs_data_get_int)(data, c"font".as_ptr()).clamp(0, 2),
            volume: if user(c"volume") { (api.obs_data_get_int)(data, c"volume".as_ptr()).clamp(0, 100) } else { d.volume },
            sound: pick(c"sound_pick", c"sound", &d.sound),
            kinds: KINDS.iter().map(|k| (!user(k.1) || (api.obs_data_get_bool)(data, k.1.as_ptr()), pick(k.4, k.2, "same"))).collect(),
        })
    }
}

/// The source's own settings (size, position) and the shared setup (alert_setup.rs)
fn read_settings(data: *mut c_void) -> Settings {
    let api = obs::api();
    let mut st = Settings {
        seconds: 6.0,
        position: unsafe { (api.obs_data_get_int)(data, c"position".as_ptr()) }.clamp(0, 2),
        size: (unsafe { (api.obs_data_get_int)(data, c"size".as_ptr()) } as f32).clamp(40.0, 250.0),
        font: 0,
        sound_path: None,
        volume: 0.8,
        kinds: Vec::new(),
    };
    apply_setup(&mut st, &crate::alert_setup::get().1);
    st
}

fn apply_setup(st: &mut Settings, s: &crate::alert_setup::Setup) {
    use crate::alert_setup::Setup;
    st.seconds = s.seconds as f32;
    st.font = s.font;
    st.volume = s.volume as f32 / 100.0;
    st.sound_path = Setup::path_of(&s.sound).filter(|p| !p.is_empty());
    st.kinds = s.kinds.iter().map(|(on, v)| (*on, Setup::path_of(v))).collect();
}

unsafe extern "C" fn a_name(_: *mut c_void) -> *const c_char {
    c"Stream alerts (native)".as_ptr()
}

unsafe extern "C" fn a_defaults(data: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        // only the source's own settings; the rest is the shared setup (alert_setup.rs)
        (api.obs_data_set_default_int)(data, c"position".as_ptr(), 0);
        (api.obs_data_set_default_int)(data, c"size".as_ptr(), 100);
    }));
}

/// The line on top of the settings: connected or not
fn status_text(connected: bool) -> &'static CStr {
    if connected {
        c"Connected to Floppa StreamChat. Alerts of your own channels show up here (the ones named like your Twitch login)."
    } else {
        c"Floppa StreamChat is not running on this PC (it needs version 0.5.18 or newer). Start it and this source connects by itself within 5 seconds."
    }
}

unsafe extern "C" fn a_check(props: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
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

unsafe extern "C" fn a_test(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if data.is_null() {
            return;
        }
        let s = &*(data as *const Source);
        if let Ok(mut q) = s.link.queue.lock() {
            if q.len() < 50 {
                q.push_back(crate::alert_setup::example("sub"));
            }
        }
    }));
    false
}

/// While the settings window is open, a quiet example shows the size and position (when nothing else is showing)
fn preview(s: &Source) {
    let busy = s.state.lock().map(|st| st.showing.is_some()).unwrap_or(true);
    if let Ok(mut q) = s.link.queue.lock() {
        if !busy && q.is_empty() {
            let mut a = crate::alert_setup::example("sub");
            a.silent = true;
            q.push_back(a);
        }
    }
}

unsafe extern "C" fn a_properties(data: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        let src = (!data.is_null()).then(|| &*(data as *const Source));
        let connected = src.is_some_and(|s| s.link.connected.load(Ordering::Relaxed));
        if let Some(s) = src {
            if let Ok(mut st) = s.state.lock() {
                st.editing_until = Some(Instant::now() + Duration::from_secs(600));
            }
            preview(s);
        }
        (api.obs_properties_add_text)(p, c"info".as_ptr(), status_text(connected).as_ptr(), obs::OBS_TEXT_INFO);
        (api.obs_properties_add_button)(p, c"check".as_ptr(), c"Check the connection again".as_ptr(), a_check);
        (api.obs_properties_add_button)(p, c"test".as_ptr(), c"Show a test alert".as_ptr(), a_test);
        (api.obs_properties_add_int_slider)(p, c"size".as_ptr(), c"Size (%)".as_ptr(), 40, 250, 5);
        let pos = (api.obs_properties_add_list)(p, c"position".as_ptr(), c"Position".as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
        (api.obs_property_list_add_int)(pos, c"Top".as_ptr(), 0);
        (api.obs_property_list_add_int)(pos, c"Middle".as_ptr(), 1);
        (api.obs_property_list_add_int)(pos, c"Bottom".as_ptr(), 2);
        (api.obs_properties_add_text)(
            p,
            c"more".as_ptr(),
            c"Which alerts, sounds, seconds on screen and the font: Settings, Stream alerts (the same for every alerts source, with export and import).".as_ptr(),
            obs::OBS_TEXT_INFO,
        );
        p
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn a_create(settings: *mut c_void, source: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        // 0.7.0/0.7.1 kept the setup in each source: the first one brings it over to the shared setup once
        if !crate::alert_setup::saved() {
            if let Some(old) = legacy_setup(settings) {
                obs::log(obs::LOG_INFO, "alerts: setup taken over from the source's own settings (0.7.0/0.7.1)");
                crate::alert_setup::set(old);
            }
        }
        let (ver, _) = crate::alert_setup::get();
        let s = Box::new(Source {
            link: start(),
            source: source as usize,
            sound_stop: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(State {
                setup_ver: ver,
                editing_until: None,
                size: obs::canvas_size(),
                showing: None,
                settings: read_settings(settings),
                sound: None,
                trash: Vec::new(),
            }),
        });
        let raw = Box::into_raw(s);
        crate::alert_setup::add_source(raw as usize, (*raw).link.queue.clone(), (*raw).link.connected.clone());
        raw as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn a_update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let editing = if let Ok(mut st) = s.state.lock() {
            st.settings = read_settings(settings);
            st.setup_ver = crate::alert_setup::get().0;
            st.editing_until.is_some_and(|t| Instant::now() < t)
        } else {
            false
        };
        if editing {
            preview(s);
        }
    }));
}

unsafe extern "C" fn a_destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        crate::alert_setup::remove_source(data as usize);
        let s = Box::from_raw(data as *mut Source);
        s.link.stop.store(true, Ordering::Relaxed);
        s.sound_stop.store(true, Ordering::Relaxed);
        let api = obs::api();
        (api.obs_enter_graphics)();
        if let Ok(mut st) = s.state.lock() {
            let mut all: Vec<Tex> = st.trash.drain(..).collect();
            if let Some(sh) = st.showing.as_mut() {
                all.extend(sh.tex.take());
            }
            for t in all {
                (api.gs_texture_destroy)(t.tex);
            }
        }
        (api.obs_leave_graphics)();
    }));
}

unsafe extern "C" fn a_width(data: *mut c_void) -> u32 {
    if data.is_null() {
        return 0;
    }
    (*(data as *const Source)).state.lock().map(|st| st.size.0).unwrap_or(1920)
}

unsafe extern "C" fn a_height(data: *mut c_void) -> u32 {
    if data.is_null() {
        return 0;
    }
    (*(data as *const Source)).state.lock().map(|st| st.size.1).unwrap_or(1080)
}

unsafe extern "C" fn a_tick(data: *mut c_void, _: f32) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| tick(s)));
}

unsafe extern "C" fn a_render(data: *mut c_void, _: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| render(s)));
}

fn tick(s: &Source) {
    let Ok(mut st) = s.state.lock() else { return };
    st.size = obs::canvas_size();
    // the shared setup changed (Settings, Stream alerts)
    let (ver, setup) = crate::alert_setup::get();
    if ver != st.setup_ver {
        st.setup_ver = ver;
        apply_setup(&mut st.settings, &setup);
    }
    let now = Instant::now();
    // the current alert's time is over: it leaves; gone: the next one comes
    let seconds = st.settings.seconds;
    if let Some(sh) = st.showing.as_mut() {
        if sh.leaving.is_none() && now.duration_since(sh.born).as_secs_f32() >= IN_S + seconds {
            sh.leaving = Some(now);
        }
    }
    let gone = st.showing.as_ref().and_then(|sh| sh.leaving).is_some_and(|l| now.duration_since(l).as_secs_f32() >= OUT_S);
    if gone {
        if let Some(t) = st.showing.take().and_then(|sh| sh.tex) {
            st.trash.push(t);
        }
    }
    if st.showing.is_none() {
        let next = s.link.queue.lock().ok().and_then(|mut q| {
            while let Some(a) = q.pop_front() {
                if st.settings.shows(&a.kind) {
                    return Some(a);
                }
            }
            None
        });
        if let Some(alert) = next {
            st.showing = Some(Showing { alert, born: now, leaving: None, pm: None, tex: None, drawn: None, alpha: 0.0, slide: 0.0 });
            start_sound(s, &mut st);
        }
    }
    let scale = st.size.1 as f32 / 1080.0 * st.settings.size / 100.0;
    let font = st.settings.font;
    let Some(sh) = st.showing.as_mut() else { return };
    let age = now.duration_since(sh.born).as_secs_f32();
    let (mut alpha, mut slide) = (1.0f32, 0.0f32);
    if age < IN_S {
        let e = crate::bezier(0.2, 0.9, 0.25, 1.15, age / IN_S);
        alpha = e.clamp(0.0, 1.0);
        slide = 40.0 * (1.0 - e);
    }
    if let Some(l) = sh.leaving {
        let e = crate::ease_in(now.duration_since(l).as_secs_f32() / OUT_S);
        alpha = 1.0 - e;
        slide = -30.0 * e;
    }
    sh.alpha = alpha;
    sh.slide = slide * scale;
    // the light sweeps across once after the card is in (.5 s + 1.2 s), like the site's Patreon card
    let shine = if (IN_S..IN_S + 1.2).contains(&age) { Some(crate::ease_out((age - IN_S) / 1.2)) } else { None };
    // the picture changes with its fade and the sweep; otherwise it is drawn once (steps of 1/64 are invisible)
    // drawn again once the platform icon has arrived (until then: its text tag)
    let icon_ready = !sh.alert.icon.is_empty() && crate::chat::image(&sh.alert.icon).is_some();
    let step = (alpha * 64.0).round() as u32 + shine.map(|t| 1000 + (t * 200.0) as u32).unwrap_or(0) + font as u32 * 100_000 + icon_ready as u32 * 1_000_000;
    if sh.drawn.is_none_or(|(ds, dst)| (ds - scale).abs() > 1e-3 || dst != step) {
        sh.pm = card(&sh.alert, scale, alpha, shine, font);
        sh.drawn = Some((scale, step));
    }
}

fn start_sound(s: &Source, st: &mut State) {
    if st.showing.as_ref().is_some_and(|sh| sh.alert.silent) {
        return;
    }
    let kind = st.showing.as_ref().map(|sh| sh.alert.kind.clone()).unwrap_or_default();
    let path = st.settings.sound_for(&kind);
    if path.is_empty() || st.settings.volume <= 0.0 {
        return;
    }
    if st.sound.as_ref().map(|(p, _)| p != &path).unwrap_or(true) {
        let decoded = match decode(&path) {
            Ok(d) => Some(d),
            Err(e) => {
                obs::log(obs::LOG_INFO, &format!("alerts: can't play {path} ({e})"));
                None
            }
        };
        st.sound = Some((path, decoded));
    }
    if let Some((_, Some(snd))) = &st.sound {
        play(s.source, snd, st.settings.volume, s.sound_stop.clone());
    }
}

fn render(s: &Source) {
    let Ok(mut st) = s.state.lock() else { return };
    let api = obs::api();
    let (cw, ch) = (st.size.0 as f32, st.size.1 as f32);
    let position = st.settings.position;
    let size_pct = st.settings.size;
    unsafe {
        for t in st.trash.drain(..) {
            (api.gs_texture_destroy)(t.tex);
        }
        let Some(sh) = st.showing.as_mut() else { return };
        if let Some(p) = sh.pm.take() {
            Tex::upload(&mut sh.tex, &p);
        }
        let Some(t) = sh.tex.as_ref() else { return };
        let g = GLOW * ch / 1080.0 * size_pct / 100.0;
        let (w, h) = (t.w as f32 - 2.0 * g, t.h as f32 - 2.0 * g);
        let margin = 40.0 * ch / 1080.0;
        let x = ((cw - w) / 2.0).round();
        let y = match position {
            1 => (ch - h) / 2.0,
            2 => ch - margin - h,
            _ => margin,
        } + sh.slide;
        let effect = (api.obs_get_base_effect)(obs::OBS_EFFECT_DEFAULT);
        let image = (api.gs_effect_get_param_by_name)(effect, c"image".as_ptr());
        // our pictures already hold screen colors: without this, windows that draw in linear light (the preview in a
        // source's settings) show them washed out
        let srgb = (api.gs_framebuffer_srgb_enabled)();
        (api.gs_enable_framebuffer_srgb)(false);
        (api.gs_blend_state_push)();
        (api.gs_enable_blending)(true);
        (api.gs_blend_function)(obs::GS_BLEND_ONE, obs::GS_BLEND_INVSRCALPHA);
        (api.gs_matrix_push)();
        (api.gs_matrix_translate3f)(x - g, (y - g).round(), 0.0);
        (api.gs_effect_set_texture)(image, t.tex);
        while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
            (api.gs_draw_sprite)(t.tex, 0, t.w, t.h);
        }
        (api.gs_matrix_pop)();
        (api.gs_blend_state_pop)();
        (api.gs_enable_framebuffer_srgb)(srgb);
    }
}

/// Registers "Stream alerts (native)" (called from obs_module_load after obs::init)
pub fn register() {
    crate::alert_setup::register_procs();
    let info = obs::obs_source_info {
        id: c"floppa_stream_alerts".as_ptr(),
        type_: obs::OBS_SOURCE_TYPE_INPUT,
        output_flags: obs::OBS_SOURCE_VIDEO | obs::OBS_SOURCE_AUDIO | obs::OBS_SOURCE_CUSTOM_DRAW,
        get_name: Some(a_name),
        create: Some(a_create),
        destroy: Some(a_destroy),
        get_width: Some(a_width),
        get_height: Some(a_height),
        get_defaults: Some(a_defaults),
        get_properties: Some(a_properties),
        update: Some(a_update),
        activate: None,
        deactivate: None,
        show: None,
        hide: None,
        video_tick: Some(a_tick),
        video_render: Some(a_render),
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
    fn sound_picks() {
        assert_eq!(pick_path("none", "x.mp3"), None);
        assert_eq!(pick_path("same", ""), Some(String::new()));
        assert_eq!(pick_path("file", "C:/a.mp3").as_deref(), Some("C:/a.mp3"));
        assert_eq!(pick_path("file", ""), None);
        assert!(pick_path("rise", "").unwrap().ends_with("rhea.ogg"));
        for b in BUILTIN {
            assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds").join(b.2).exists(), "{}", b.2);
        }
        let mut st = Settings { seconds: 6.0, position: 0, size: 100.0, font: 0, sound_path: Some("all.ogg".into()), volume: 1.0, kinds: vec![(true, Some(String::new())); KINDS.len()] };
        assert_eq!(st.sound_for("sub"), "all.ogg");
        st.kinds[1].1 = None;
        assert_eq!(st.sound_for("sub"), "");
        st.kinds[3].1 = Some("raid.ogg".into());
        assert_eq!(st.sound_for("raid"), "raid.ogg");
        // every built-in sound decodes
        for b in BUILTIN {
            let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds").join(b.2);
            let snd = decode(f.to_str().unwrap()).unwrap();
            assert!(snd.samples.len() > snd.rate as usize, "{}", b.2);
        }
    }

    #[test]
    fn parses_and_draws() {
        let v: Value = serde_json::from_str(
            r##"{"kind":"sub","platform":"TW","color":"#9146ff","name":"FloppaFan","title":"FloppaFan subscribed at Tier 1. They've subscribed for 3 months!","text":"Test alert"}"##,
        )
        .unwrap();
        let a = Alert::from_json(&v).unwrap();
        assert_eq!(a.color, 0x9146ff);
        assert_eq!(a.label(), "NEW SUB");
        for f in 0..3 {
            assert!(card(&a, 1.0, 1.0, Some(0.5), f).is_some());
        }
        let pm = card(&a, 1.0, 1.0, Some(0.5), 0).unwrap();
        assert!(pm.width() > 600 && pm.height() > 150);
        assert!(Alert::from_json(&serde_json::json!({})).is_none());
    }
}
