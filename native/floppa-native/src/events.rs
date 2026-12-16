//! Connection to the FINALS DATA app on this PC: the same push channel the /popups browser page uses
//! (http://127.0.0.1:47392/events, server-sent events), and the league icons the app serves (/img/leagues/*.webp).
//! Only 127.0.0.1, only GET. One background thread per source; it stops when the source is removed.

use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const PORT: u16 = 47_392;

/// One message from the app, as the browser page gets it
pub enum Event {
    Toast(Value),
    Panel(Value),
    PanelHide,
    HideWin(String),
}

pub struct Link {
    pub stop: Arc<AtomicBool>,
    pub queue: Arc<Mutex<Vec<Event>>>,
    /// the source's size, sent along when connecting (the app's Overlay page checks the OBS setup with it)
    pub size: Arc<AtomicU32>,
}

fn addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], PORT))
}

/// A league icon in straight RGBA, fetched once from the app and kept for as long as Floppa Studio runs
pub struct Icon {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

fn icons() -> &'static Mutex<HashMap<String, Option<Arc<Icon>>>> {
    static I: OnceLock<Mutex<HashMap<String, Option<Arc<Icon>>>>> = OnceLock::new();
    I.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Puts an icon in the cache by hand (the preview test, which has no app to fetch from)
pub fn insert_icon(name: &str, ic: Icon) {
    if let Ok(mut m) = icons().lock() {
        m.insert(name.to_string(), Some(Arc::new(ic)));
    }
}

pub fn icon(name: &str) -> Option<Arc<Icon>> {
    icons().lock().ok()?.get(name).cloned().flatten()
}

/// Fetches the icons an event names (before the event is handed on, so it is drawn with them)
fn load_icons(names: &[String]) {
    for n in names {
        if n.is_empty() || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || n.len() > 40 {
            continue;
        }
        if icons().lock().map(|m| m.contains_key(n)).unwrap_or(true) {
            continue;
        }
        let got = get(&format!("/img/leagues/{n}.webp"))
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|i| {
                let i = i.to_rgba8();
                Arc::new(Icon { w: i.width(), h: i.height(), rgba: i.into_raw() })
            });
        if let Ok(mut m) = icons().lock() {
            m.insert(n.clone(), got);
        }
    }
}

/// A small GET to the app; None on any problem
fn get(path: &str) -> Option<Vec<u8>> {
    let mut s = TcpStream::connect_timeout(&addr(), Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n").ok()?;
    let mut all = Vec::new();
    s.take(4 << 20).read_to_end(&mut all).ok()?;
    let split = all.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&all[..split]).ok()?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    Some(all[split + 4..].to_vec())
}

fn league_names(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(l) = v.pointer("/t/league").and_then(Value::as_str) {
        out.push(l.to_string());
    }
    if let Some(ps) = v.pointer("/p/players").and_then(Value::as_array) {
        for p in ps {
            if let Some(l) = p.get("league").and_then(Value::as_str) {
                out.push(l.to_string());
            }
        }
    }
    out
}

pub fn start() -> Link {
    let link = Link {
        stop: Arc::new(AtomicBool::new(false)),
        queue: Arc::new(Mutex::new(Vec::new())),
        size: Arc::new(AtomicU32::new(0)),
    };
    let (stop, queue, size) = (link.stop.clone(), link.queue.clone(), link.size.clone());
    let _ = std::thread::Builder::new().name("floppa-native finals-data".into()).spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if let Err(e) = listen(&stop, &queue, &size) {
                crate::obs::log(crate::obs::LOG_INFO, &format!("FINALS DATA app not reachable ({e}), trying again"));
            }
            // the app is closed or restarting: look again soon, like the browser page (5 s)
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

fn listen(stop: &AtomicBool, queue: &Mutex<Vec<Event>>, size: &AtomicU32) -> Result<(), String> {
    let mut s = TcpStream::connect_timeout(&addr(), Duration::from_secs(1)).map_err(|e| e.to_string())?;
    // a short timeout only so the thread notices a removed source; a quiet connection is normal
    s.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
    let packed = size.load(Ordering::Relaxed);
    let (w, h) = if packed == 0 { crate::obs::canvas_size() } else { (packed >> 16, packed & 0xffff) };
    write!(s, "GET /events?w={w}&h={h} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nAccept: text/event-stream\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    let mut header_done = false;
    let (mut kind, mut data) = (String::new(), String::new());
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) => return Err("connection closed".into()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        }
        let l = line.trim_end_matches(['\r', '\n']);
        if !header_done {
            if l.starts_with("HTTP/") && !l.contains(" 200") {
                return Err(format!("the app answered {l}"));
            }
            if l.is_empty() {
                header_done = true;
            }
            continue;
        }
        if l.is_empty() {
            // end of one event
            let ev = match kind.as_str() {
                "toast" | "panel" => serde_json::from_str::<Value>(&data).ok().map(|v| {
                    load_icons(&league_names(&v));
                    if kind == "toast" { Event::Toast(v) } else { Event::Panel(v) }
                }),
                "panelhide" => Some(Event::PanelHide),
                "hidewin" => serde_json::from_str::<Value>(&data)
                    .ok()
                    .map(|v| Event::HideWin(v.get("kind").and_then(Value::as_str).unwrap_or("").to_string())),
                _ => None,
            };
            if let (Some(ev), Ok(mut q)) = (ev, queue.lock()) {
                if q.len() < 64 {
                    q.push(ev);
                }
            }
            kind.clear();
            data.clear();
        } else if let Some(v) = l.strip_prefix("event:") {
            kind = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(v.strip_prefix(' ').unwrap_or(v));
            if data.len() > 1 << 20 {
                return Err("event too big".into());
            }
        }
    }
}
