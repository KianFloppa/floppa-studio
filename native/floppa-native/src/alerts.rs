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
}

impl Alert {
    pub fn from_json(v: &Value) -> Option<Alert> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").chars().take(300).collect::<String>();
        let color = u32::from_str_radix(s("color").trim_start_matches('#'), 16).unwrap_or(0x9146ff);
        let a = Alert { kind: s("kind"), platform: s("platform"), color, name: s("name"), title: s("title"), text: s("text") };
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
}

fn start() -> Link {
    let link = Link { stop: Arc::new(AtomicBool::new(false)), queue: Arc::new(Mutex::new(VecDeque::new())) };
    let (stop, queue) = (link.stop.clone(), link.queue.clone());
    let _ = std::thread::Builder::new().name("floppa-native alerts".into()).spawn(move || {
        let mut said = false;
        while !stop.load(Ordering::Relaxed) {
            match listen(&stop, &queue) {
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

fn listen(stop: &AtomicBool, queue: &Mutex<VecDeque<Alert>>) -> Result<(), String> {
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

fn styles(s: f32, color: u32) -> (Style, Style, Style, Style) {
    let label = Style { face: Face::B, px: 24.0 * s, color: col(color), spacing: 1.5 * s };
    let name = Style { face: Face::B, px: 54.0 * s, color: col(0xffffff), spacing: 0.0 };
    let title = Style { face: Face::I6, px: 22.0 * s, color: col(0xd8d8d8), spacing: 0.0 };
    let text = Style { face: Face::I4, px: 21.0 * s, color: col(0xf0f0f0), spacing: 0.0 };
    (label, name, title, text)
}

fn layout(a: &Alert, s: f32) -> Lines {
    let (_, name_st, title_st, text_st) = styles(s, a.color);
    let inner = (CARD_W - 2.0 * PAD - 10.0) * s;
    let mut title = text::wrap(&a.title, title_st, inner);
    title.truncate(3);
    let mut body = if a.text.trim().is_empty() { Vec::new() } else { text::wrap(&format!("\u{201c}{}\u{201d}", a.text.trim()), text_st, inner) };
    body.truncate(3);
    Lines { name: text::fit(&a.name, name_st, inner), title, text: body }
}

/// The card's height in its own (unscaled) pixels
pub fn card_height(a: &Alert) -> f32 {
    let l = layout(a, 1.0);
    let mut h = PAD + 30.0 + 60.0;
    h += l.title.len() as f32 * 30.0;
    if !l.text.is_empty() {
        h += 10.0 + l.text.len() as f32 * 28.0;
    }
    h + PAD
}

/// Draws one alert card at scale `s`, faded by `alpha`
pub fn card(a: &Alert, s: f32, alpha: f32) -> Option<Pixmap> {
    let w = (CARD_W * s).ceil();
    let h = (card_height(a) * s).ceil();
    let mut pm = Pixmap::new(w as u32 + 2, h as u32 + 2)?;
    let alpha = alpha.clamp(0.0, 1.0);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    // body
    if let Some(p) = rrect(1.0, 1.0, w, h, [18.0 * s; 4]) {
        paint.set_color(rgba(0x0e0e10, 0.94 * alpha));
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    // platform color: a bar on the left
    if let Some(p) = rrect(1.0, 1.0, 10.0 * s, h, [18.0 * s, 0.0, 0.0, 18.0 * s]) {
        paint.set_color(rgba(a.color, alpha));
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    let (label_st, name_st, title_st, text_st) = styles(s, a.color);
    let l = layout(a, s);
    let x = (PAD + 10.0) * s;
    let mut y = PAD * s;
    // label line: "NEW SUB", with the platform tag after it
    let (asc, _) = text::ascent_descent(Face::B, label_st.px);
    text::draw(&mut pm, x, y + asc, a.label(), label_st, alpha);
    if !a.platform.is_empty() {
        // dark text on light platform colors (TikTok's cyan), white on dark ones
        let lum = 0.299 * ((a.color >> 16) & 255) as f32 + 0.587 * ((a.color >> 8) & 255) as f32 + 0.114 * (a.color & 255) as f32;
        let tag_st = Style { face: Face::B, px: 18.0 * s, color: col(if lum > 160.0 { 0x101010 } else { 0xffffff }), spacing: 1.0 * s };
        let tx = x + text::width(a.label(), label_st) + 12.0 * s;
        let tw = text::width(&a.platform, tag_st) + 12.0 * s;
        if let Some(p) = rrect(tx, y + 2.0 * s, tw, 24.0 * s, [5.0 * s; 4]) {
            paint.set_color(rgba(a.color, alpha));
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        let (ta, _) = text::ascent_descent(Face::B, tag_st.px);
        text::draw(&mut pm, tx + 6.0 * s, y + 2.0 * s + (24.0 * s + ta * 0.72) / 2.0, &a.platform, tag_st, alpha);
    }
    y += 30.0 * s;
    let (na, _) = text::ascent_descent(Face::B, name_st.px);
    text::draw(&mut pm, x, y + na, &l.name, name_st, alpha);
    y += 60.0 * s;
    let (ta, _) = text::ascent_descent(Face::I6, title_st.px);
    for t in &l.title {
        text::draw(&mut pm, x, y + ta, t, title_st, alpha);
        y += 30.0 * s;
    }
    if !l.text.is_empty() {
        y += 10.0 * s;
        let (xa, _) = text::ascent_descent(Face::I4, text_st.px);
        for t in &l.text {
            text::draw(&mut pm, x, y + xa, t, text_st, alpha);
            y += 28.0 * s;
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

struct Settings {
    seconds: f32,
    /// 0 top, 1 middle, 2 bottom
    position: i64,
    sound_path: String,
    volume: f32,
}

struct State {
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

fn read_settings(data: *mut c_void) -> Settings {
    let api = obs::api();
    unsafe {
        let path = (api.obs_data_get_string)(data, c"sound".as_ptr());
        let path = if path.is_null() { String::new() } else { CStr::from_ptr(path).to_string_lossy().into_owned() };
        Settings {
            seconds: ((api.obs_data_get_int)(data, c"seconds".as_ptr()) as f32).clamp(2.0, 30.0),
            position: (api.obs_data_get_int)(data, c"position".as_ptr()).clamp(0, 2),
            sound_path: path,
            volume: ((api.obs_data_get_int)(data, c"volume".as_ptr()) as f32 / 100.0).clamp(0.0, 1.0),
        }
    }
}

unsafe extern "C" fn a_name(_: *mut c_void) -> *const c_char {
    c"Stream alerts (native)".as_ptr()
}

unsafe extern "C" fn a_defaults(data: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        (api.obs_data_set_default_int)(data, c"seconds".as_ptr(), 6);
        (api.obs_data_set_default_int)(data, c"position".as_ptr(), 0);
        (api.obs_data_set_default_int)(data, c"volume".as_ptr(), 80);
    }));
}

unsafe extern "C" fn a_properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        (api.obs_properties_add_int_slider)(p, c"seconds".as_ptr(), c"Seconds on screen".as_ptr(), 2, 30, 1);
        let pos = (api.obs_properties_add_list)(p, c"position".as_ptr(), c"Position".as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
        (api.obs_property_list_add_int)(pos, c"Top".as_ptr(), 0);
        (api.obs_property_list_add_int)(pos, c"Middle".as_ptr(), 1);
        (api.obs_property_list_add_int)(pos, c"Bottom".as_ptr(), 2);
        (api.obs_properties_add_path)(
            p,
            c"sound".as_ptr(),
            c"Sound (optional)".as_ptr(),
            obs::OBS_PATH_FILE,
            c"Sound files (*.mp3 *.wav *.ogg *.flac);;All files (*.*)".as_ptr(),
            std::ptr::null(),
        );
        (api.obs_properties_add_int_slider)(p, c"volume".as_ptr(), c"Sound volume".as_ptr(), 0, 100, 1);
        p
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn a_create(settings: *mut c_void, source: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let s = Box::new(Source {
            link: start(),
            source: source as usize,
            sound_stop: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(State { size: obs::canvas_size(), showing: None, settings: read_settings(settings), sound: None, trash: Vec::new() }),
        });
        Box::into_raw(s) as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn a_update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(mut st) = s.state.lock() {
            st.settings = read_settings(settings);
        }
    }));
}

unsafe extern "C" fn a_destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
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
        let next = s.link.queue.lock().ok().and_then(|mut q| q.pop_front());
        if let Some(alert) = next {
            st.showing = Some(Showing { alert, born: now, leaving: None, pm: None, tex: None, drawn: None, alpha: 0.0, slide: 0.0 });
            start_sound(s, &mut st);
        }
    }
    let scale = st.size.1 as f32 / 1080.0;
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
    // the picture only changes with its fade; steps of 1/64 are invisible and save most redraws
    let step = (alpha * 64.0).round() as u32;
    if sh.drawn.is_none_or(|(ds, dst)| (ds - scale).abs() > 1e-3 || dst != step) {
        sh.pm = card(&sh.alert, scale, alpha);
        sh.drawn = Some((scale, step));
    }
}

fn start_sound(s: &Source, st: &mut State) {
    let path = st.settings.sound_path.clone();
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
    unsafe {
        for t in st.trash.drain(..) {
            (api.gs_texture_destroy)(t.tex);
        }
        let Some(sh) = st.showing.as_mut() else { return };
        if let Some(p) = sh.pm.take() {
            Tex::upload(&mut sh.tex, &p);
        }
        let Some(t) = sh.tex.as_ref() else { return };
        let (w, h) = (t.w as f32, t.h as f32);
        let margin = 40.0 * ch / 1080.0;
        let x = ((cw - w) / 2.0).round();
        let y = match position {
            1 => (ch - h) / 2.0,
            2 => ch - margin - h,
            _ => margin,
        } + sh.slide;
        let effect = (api.obs_get_base_effect)(obs::OBS_EFFECT_DEFAULT);
        let image = (api.gs_effect_get_param_by_name)(effect, c"image".as_ptr());
        (api.gs_blend_state_push)();
        (api.gs_enable_blending)(true);
        (api.gs_blend_function)(obs::GS_BLEND_ONE, obs::GS_BLEND_INVSRCALPHA);
        (api.gs_matrix_push)();
        (api.gs_matrix_translate3f)(x, y.round(), 0.0);
        (api.gs_effect_set_texture)(image, t.tex);
        while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
            (api.gs_draw_sprite)(t.tex, 0, t.w, t.h);
        }
        (api.gs_matrix_pop)();
        (api.gs_blend_state_pop)();
    }
}

/// Registers "Stream alerts (native)" (called from obs_module_load after obs::init)
pub fn register() {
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
    fn parses_and_draws() {
        let v: Value = serde_json::from_str(
            r##"{"kind":"sub","platform":"TW","color":"#9146ff","name":"FloppaFan","title":"FloppaFan subscribed at Tier 1. They've subscribed for 3 months!","text":"Test alert"}"##,
        )
        .unwrap();
        let a = Alert::from_json(&v).unwrap();
        assert_eq!(a.color, 0x9146ff);
        assert_eq!(a.label(), "NEW SUB");
        let pm = card(&a, 1.0, 1.0).unwrap();
        assert!(pm.width() > 600 && pm.height() > 150);
        assert!(Alert::from_json(&serde_json::json!({})).is_none());
    }
}
