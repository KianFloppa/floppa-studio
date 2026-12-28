// Floppa Studio: a setup for a friend, in one file. Tools > "Share my setup..." makes it, "Use a friend's setup..." puts it next to
// what is there already, as a new profile and a new scene collection.
//
//   floppa-import --share FILE --floppa <config folder>                              writes the file, prints what is in it
//   floppa-import --use FILE --floppa <config folder> [--pid N] [--restart PROGRAM]
//
// Never in the file: stream keys, logins, passwords, addresses of web sources (alert boxes carry their key in it), names of screens,
// windows, microphones and cameras, and folders of this PC. The file comes from somebody else when it is used, so everything is
// checked a second time then: nothing in it can point at a folder, a server or a program of the PC that opens it.

use crate::{ini_get, ini_set, read_ini, read_json, write_json};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;

const FORMAT: u64 = 1;
const ONE_FILE: u64 = 40 << 20;
const ALL_FILES: u64 = 150 << 20;
const MEDIA: [&str; 22] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "apng", "tga", "cube", "mp3", "wav", "ogg", "flac", "m4a", "opus", "webm", "mp4", "mov", "mkv", "ttf", "otf", "json"];
const HERE: &str = if cfg!(windows) { "windows" } else { "linux" };
/// what obs-studio calls its own canvas, the main one
const MAIN_CANVAS: &str = "6c69626f-6273-4c00-9d88-c5136d61696e";

#[derive(Clone, Copy, PartialEq)]
enum Kind { Screen, Game, Window, Camera, Mic, Speakers, AppSound }
fn device(id: &str) -> Option<Kind> {
    Some(match id {
        "monitor_capture" | "pipewire-screen-capture-source" | "pipewire-desktop-capture-source" | "xshm_input" | "xshm_input_v2" => Kind::Screen,
        "game_capture" => Kind::Game,
        "window_capture" | "pipewire-window-capture-source" | "xcomposite_input" => Kind::Window,
        "dshow_input" | "v4l2_input" | "pipewire-camera-source" => Kind::Camera,
        "wasapi_input_capture" | "pulse_input_capture" | "alsa_input_capture" => Kind::Mic,
        "wasapi_output_capture" | "pulse_output_capture" => Kind::Speakers,
        "wasapi_process_output_capture" => Kind::AppSound,
        _ => return None,
    })
}

// ---------------------------------------------------------------- what may be in the file

fn secret_name(k: &str) -> bool {
    let k = k.to_lowercase();
    ["token", "secret", "passw", "auth", "login", "cookie", "credential", "session", "jwt", "username", "stream_key", "streamkey", "api"].iter().any(|w| k.contains(w)) || k == "key" || k == "user" || k.ends_with("_key")
}

/// Is this a place on a PC? C:\..., \\server\..., /home/..., file://...
fn place(v: &str) -> Option<&str> {
    let v = v.trim();
    let p = v.strip_prefix("file://").unwrap_or(v);
    let b = p.as_bytes();
    let drive = |b: &[u8]| b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    let unix = |p: &str| ["/home/", "/run/", "/mnt/", "/media/", "/usr/", "/tmp/", "/opt/", "/var/", "/root/", "/etc/", "/dev/", "/proc/", "/sys/", "/srv/"].iter().any(|s| p.starts_with(s));
    if p.len() < v.len() {
        return Some(if drive(b.get(1..).unwrap_or_default()) { &p[1..] } else { p });
    }
    (drive(b) || p.starts_with("\\\\") || p.starts_with("//") || p.starts_with("~/") || p.contains("../") || p.contains("..\\") || unix(p)).then_some(p)
}

/// An address that anybody may see: a plain website, without anything that looks like a key
fn open_address(v: &str) -> bool {
    let Some(rest) = v.strip_prefix("https://").or_else(|| v.strip_prefix("http://")) else { return false };
    if rest.contains(['?', '#', '@', '%', '\\']) { return false }
    rest.split('/').all(|p| p.len() < 20 || p.contains('.') && !p.chars().any(|c| c.is_ascii_uppercase())) && !rest.split('/').skip(1).any(|p| p.len() > 9 && p.chars().filter(char::is_ascii_digit).count() > 2)
}
fn address(v: &str) -> bool {
    v.split_once("://").is_some_and(|(s, _)| !s.is_empty() && s.len() < 12 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+'))
}
const PLATFORMS: [&str; 7] = ["twitch.tv", "live-video.net", "youtube.com", "instagram.com", "facebook.com", "kick.com", "tiktok.com"];
fn platform_server(v: &str) -> bool {
    let Some((_, rest)) = v.split_once("://") else { return false };
    let mut parts = rest.split('/');
    let host = parts.next().unwrap_or("").split(':').next().unwrap_or("");
    !rest.contains(['?', '@', '#']) && PLATFORMS.iter().any(|p| host == *p || host.ends_with(&format!(".{p}"))) && parts.all(|p| p.len() < 12)
}

#[derive(Default)]
struct Bag {
    /// true while a file is made: pictures and sounds go in. false while one is used: only what is in it already may be meant
    making: bool,
    files: Vec<(String, Vec<u8>)>,
    from: Vec<String>,
    size: u64,
    too_big: BTreeSet<String>,
    lost: BTreeSet<String>,
    addresses: BTreeSet<String>,
}

impl Bag {
    fn text(&mut self, v: &str, whose: &str) -> String {
        if let Some(p) = place(v) {
            if self.making { return self.put(p) }
            return String::new();
        }
        if address(v) && !open_address(v) {
            if !whose.is_empty() { self.addresses.insert(whose.into()); }
            return String::new();
        }
        // settings inside a text
        if v.starts_with('{') {
            if let Ok(mut inside) = serde_json::from_str::<Value>(v) {
                self.clean(&mut inside, whose);
                return inside.to_string();
            }
        }
        v.into()
    }
    fn put(&mut self, p: &str) -> String {
        if let Some(i) = self.from.iter().position(|f| f == p) { return format!("share:{i}") }
        let path = Path::new(p);
        let name = p.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        let size = path.metadata().map(|m| if m.is_file() { m.len() } else { u64::MAX }).unwrap_or(u64::MAX);
        if size == u64::MAX || !media(&name) {
            self.lost.insert(name);
            return String::new();
        }
        if size > ONE_FILE || self.size + size > ALL_FILES {
            self.too_big.insert(name);
            return String::new();
        }
        let Ok(data) = fs::read(path) else { self.lost.insert(name); return String::new() };
        self.size += size;
        self.files.push((name, data));
        self.from.push(p.into());
        format!("share:{}", self.files.len() - 1)
    }
    fn clean(&mut self, v: &mut Value, whose: &str) {
        match v {
            Value::Object(m) => {
                let bad: Vec<String> = m.keys().filter(|k| place(k).is_some() || address(k)).cloned().collect();
                bad.iter().for_each(|k| { m.remove(k); });
                for (k, v) in m.iter_mut() {
                    match v {
                        Value::String(s) if secret_name(k) && !s.starts_with("OBS_KEY_") => s.clear(),
                        _ => self.clean(v, whose),
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|v| self.clean(v, whose)),
            Value::String(s) => *s = self.text(s, whose),
            _ => {}
        }
    }
}

fn media(name: &str) -> bool { name.rsplit_once('.').is_some_and(|(_, e)| MEDIA.contains(&e.to_lowercase().as_str())) }

/// A source without the names of this PC's screens, windows, microphones and cameras
fn source(s: &mut Value, bag: &mut Bag) {
    let id = s["id"].as_str().unwrap_or("").to_string();
    let name = s["name"].as_str().unwrap_or("").to_string();
    if let Some(kind) = device(&id) {
        let old = s["settings"].clone();
        let mut new = Map::new();
        // only switches of these are worth something on another PC
        for (k, v) in old.as_object().into_iter().flatten() {
            if v.is_boolean() && ["cursor", "capture_cursor", "client_area", "compatibility", "capture_audio", "use_device_timing", "flip_vertically", "anti_cheat_hook", "sli_compatibility"].contains(&k.as_str()) {
                new.insert(k.clone(), v.clone());
            }
        }
        match kind {
            Kind::Game => { new.insert("capture_mode".into(), json!("any_fullscreen")); }
            Kind::Screen if old["FloppaScreen"] == "game" => { new.insert("FloppaScreen".into(), json!("game")); }
            Kind::Mic | Kind::Speakers => { new.insert("device_id".into(), json!("default")); }
            Kind::AppSound => {
                // "title:class:Discord.exe": the program is the same everywhere, the title says what somebody talks about
                let program = old["window"].as_str().and_then(|w| w.rsplit(':').next()).filter(|p| p.to_lowercase().ends_with(".exe") && !p.contains(['/', '\\'])).unwrap_or("");
                new.insert("window".into(), json!(if program.is_empty() { String::new() } else { format!("::{program}") }));
                new.insert("priority".into(), json!(2));
            }
            _ => {}
        }
        s["settings"] = Value::Object(new);
    }
    // video from an address or with options of its own: never
    if id == "ffmpeg_source" {
        for k in ["input", "input_format", "ffmpeg_options"] { if let Some(m) = s["settings"].as_object_mut() { m.remove(k); } }
    }
    if let Some(m) = s.as_object_mut() {
        for (k, v) in m.iter_mut() { if k != "name" && k != "uuid" { bag.clean(v, &name); } }
    }
}

/// Everything the scene collection saves about the PC goes; the rest is looked through
fn collection(d: &mut Value, bag: &mut Bag) {
    let Some(m) = d.as_object_mut() else { return };
    for k in ["saved_projectors", "virtual-camera", "migration_resolution"] { m.remove(k); }
    for (k, v) in m.iter_mut() {
        if k == "sources" || k == "groups" {
            v.as_array_mut().into_iter().flatten().for_each(|s| source(s, bag));
        } else if v.is_object() && v.get("id").is_some() {
            source(v, bag);     // DesktopAudioDevice1, AuxAudioDevice1
        } else if k != "name" {
            bag.clean(v, "");
        }
    }
}

/// A capture that begins in the corner fills the whole picture: it gets the picture's size as its frame, so a friend's screen with
/// other pixels fills it too. Everything else stays where it is
fn fill_frames(d: &mut Value, canvas: (f64, f64)) {
    let captures: BTreeSet<String> = d["sources"].as_array().into_iter().flatten().filter(|s| matches!(device(s["id"].as_str().unwrap_or("")), Some(Kind::Screen | Kind::Game))).filter_map(|s| s["name"].as_str().map(String::from)).collect();
    for s in d["sources"].as_array_mut().into_iter().flatten().filter(|s| s["id"] == "scene" && s["canvas_uuid"].as_str().is_none_or(|c| c == MAIN_CANVAS)) {
        for i in s["settings"]["items"].as_array_mut().into_iter().flatten() {
            let near = |v: &Value, all: f64| v.as_f64().unwrap_or(0.0).abs() < all * 0.02;
            let cropped = ["crop_left", "crop_top", "crop_right", "crop_bottom"].iter().any(|k| i[k].as_i64().unwrap_or(0) != 0);
            if !captures.contains(i["name"].as_str().unwrap_or("")) || i["bounds_type"].as_i64().unwrap_or(0) != 0 || cropped || i["rot"].as_f64().unwrap_or(0.0) != 0.0 || i["align"].as_i64().unwrap_or(5) != 5
                || !near(&i["pos"]["x"], canvas.0) || !near(&i["pos"]["y"], canvas.1) { continue }
            i["pos"] = json!({"x": 0.0, "y": 0.0});
            i["bounds_type"] = json!(2);
            i["bounds_align"] = json!(0);
            i["bounds"] = json!({"x": canvas.0, "y": canvas.1});
            // the same in OBS's other way to write it; without these it takes the ones above
            if let Some(m) = i.as_object_mut() { m.remove("pos_rel"); m.remove("bounds_rel"); }
        }
    }
}

const SECTIONS: [&str; 5] = ["Video", "Output", "SimpleOutput", "AdvOut", "Audio"];
fn ini_value(k: &str, v: &str) -> bool {
    let l = k.to_lowercase();
    v.len() < 200 && !v.contains(['\r', '\n']) && place(&v.replace("\\\\", "\\")).is_none() && !address(v) && !secret_name(k)
        && !["path", "url", "device", "cookie", "adapter", "bindip", "custom", "tofile", "ff", "directory", "prefix", "suffix", "filename", "service", "server"].iter().any(|w| l.contains(w))
}
/// The lines of basic.ini that are the same on every PC
fn ini_lines(text: &str) -> Value {
    let (mut all, mut now) = (Map::new(), String::new());
    for line in text.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            now = s.into();
        } else if let (Some((k, v)), true) = (t.split_once('='), SECTIONS.contains(&now.as_str())) {
            if ini_value(k.trim(), v.trim()) {
                all.entry(now.clone()).or_insert_with(|| json!({}))[k.trim()] = json!(v.trim());
            }
        }
    }
    Value::Object(all)
}

/// The Outputs dock: which platforms, their pictures and quality, but no key, and nothing starts by itself
fn outputs(cfg: &mut Value, bag: &mut Bag) {
    let servers: Vec<Option<String>> = cfg["outputs"].as_array().into_iter().flatten().map(|o| o["stream_server"].as_str().filter(|s| platform_server(s)).map(String::from)).collect();
    bag.clean(cfg, "");
    for (o, server) in cfg.get_mut("outputs").and_then(Value::as_array_mut).into_iter().flatten().zip(servers) {
        if o.get("stream_server").is_some() { o["stream_server"] = json!(server.unwrap_or_default()); }
        if o.get("stream_key").is_some() { o["stream_key"] = json!(""); }
        o["enabled"] = json!(false);
    }
}

// ---------------------------------------------------------------- the setup that is open

struct Open { scenes: PathBuf, profile: PathBuf, user: PathBuf }
fn open_setup(floppa: &Path) -> Open {
    let user = floppa.join("user.ini");
    let ini = read_ini(&user);
    let get = |k: &str| ini_get(&ini, "Basic", k).filter(|v| !v.is_empty() && !v.contains(['/', '\\'])).unwrap_or("Untitled".into());
    let file = get("SceneCollectionFile");
    Open { scenes: floppa.join("basic/scenes").join(format!("{}.json", file.trim_end_matches(".json"))), profile: floppa.join("basic/profiles").join(get("ProfileDir")), user }
}
fn canvas(ini: &str) -> (f64, f64) {
    let n = |k: &str, or: f64| ini_get(ini, "Video", k).and_then(|v| v.parse().ok()).filter(|n| *n >= 32.0 && *n <= 16384.0).unwrap_or(or);
    (n("BaseCX", 1920.0), n("BaseCY", 1080.0))
}

/// Every key and password this PC knows: none of them may be in the file, wherever it came from
fn secrets(floppa: &Path) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => m.iter().for_each(|(k, v)| match v { Value::String(s) if secret_name(k) && s.len() > 5 && !s.starts_with("OBS_KEY_") => out.push(s.clone()), v => walk(v, out) }),
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    let dir = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    for p in dir(floppa.join("basic/profiles")) {
        for f in ["service.json", "aitum.json"] { if let Some(v) = read_json(&p.join(f)) { walk(&v, &mut out) } }
        for l in read_ini(&p.join("basic.ini")).lines() { if let Some((k, v)) = l.split_once('=') { if secret_name(k.trim()) && v.trim().len() > 5 { out.push(v.trim().into()) } } }
    }
    for p in dir(floppa.join("plugin_config")) { for f in dir(p) { if f.extension().is_some_and(|e| e == "json") { if let Some(v) = read_json(&f) { walk(&v, &mut out) } } } }
    out
}

pub fn share(to: &Path, floppa: &Path) -> Res<String> {
    let o = open_setup(floppa);
    let mut scenes = read_json(&o.scenes).ok_or("The scenes could not be read.")?;
    let ini = read_ini(&o.profile.join("basic.ini"));
    let mut bag = Bag { making: true, ..Default::default() };
    collection(&mut scenes, &mut bag);
    fill_frames(&mut scenes, canvas(&ini));
    let read = |f: &str, bag: &mut Bag| { let mut v = read_json(&o.profile.join(f)).unwrap_or(Value::Null); bag.clean(&mut v, ""); v };
    let (stream, record) = (read("streamEncoder.json", &mut bag), read("recordEncoder.json", &mut bag));
    let mut aitum = read_json(&o.profile.join("aitum.json")).unwrap_or(Value::Null);
    outputs(&mut aitum, &mut bag);
    let name = scenes["name"].as_str().unwrap_or("Setup").to_string();
    let count = |k: &str| scenes[k].as_array().map_or(0, |a| a.iter().filter(|s| s["id"] != "scene").count());
    let (sources, shown) = (count("sources"), scenes["scene_order"].as_array().map_or(0, Vec::len));
    let mut all = json!({"floppa_studio_setup": FORMAT, "os": HERE, "name": name, "scenes": scenes, "ini": ini_lines(&ini), "stream_encoder": stream, "record_encoder": record, "outputs": aitum,
        "docks": ini_get(&read_ini(&o.user), "BasicWindow", "DockState").unwrap_or_default()});
    let text = all.to_string();
    let quoted = |s: &String| { let q = json!(s).to_string(); q[1..q.len() - 1].to_string() };
    if secrets(floppa).iter().any(|s| text.contains(&quoted(s))) {
        return Err("A stream key or password was still in it, so no file was made. It stands somewhere it does not belong, for example in a text source.".into());
    }
    all["files"] = bag.files.iter().map(|(n, d)| json!({"name": n, "data": encode(d)})).collect();
    let part = to.with_extension("part");
    fs::write(&part, all.to_string()).and_then(|_| fs::rename(&part, to)).map_err(|e| { let _ = fs::remove_file(&part); format!("The file could not be written: {e}") })?;
    let list = |v: &BTreeSet<String>| v.iter().filter(|s| !s.is_empty()).take(10).cloned().collect::<Vec<_>>().join(", ");
    let mut t = format!("Your setup is in the file. You can send it to friends.\n\nIn it: {shown} scenes, {sources} sources with their filters, {} pictures and sounds, quality settings, platforms and the arrangement of the window.\n\nNot in it: stream keys, logins, passwords, and the names of your screens, windows, microphones and cameras.", bag.files.len());
    if !bag.addresses.is_empty() { t += &format!("\n\nThe address of these web sources was left out, because it can carry a login: {}", list(&bag.addresses)); }
    if !bag.too_big.is_empty() { t += &format!("\n\nToo big for the file: {}", list(&bag.too_big)); }
    if !bag.lost.is_empty() { t += &format!("\n\nThese files could not be put in: {}", list(&bag.lost)); }
    Ok(t)
}

// ---------------------------------------------------------------- a friend's setup

/// What is called differently: (Windows, Linux)
const NAMES: [(&str, &str); 6] = [("monitor_capture", "pipewire-screen-capture-source"), ("window_capture", "pipewire-window-capture-source"), ("dshow_input", "v4l2_input"),
    ("wasapi_output_capture", "pulse_output_capture"), ("wasapi_input_capture", "pulse_input_capture"), ("input-overlay", "floppa_input_overlay")];
const ENCODERS: [(&str, &str); 6] = [("h264_texture_amf", "ffmpeg_vaapi_tex"), ("h265_texture_amf", "hevc_ffmpeg_vaapi_tex"), ("av1_texture_amf", "av1_ffmpeg_vaapi_tex"),
    ("obs_nvenc_h264_tex", "ffmpeg_vaapi_tex"), ("obs_nvenc_hevc_tex", "hevc_ffmpeg_vaapi_tex"), ("obs_nvenc_av1_tex", "av1_ffmpeg_vaapi_tex")];

fn translate(s: &mut Value, windows_file: bool) {
    let id = s["id"].as_str().unwrap_or("").to_string();
    let mut to = NAMES.iter().find_map(|(w, l)| if windows_file { (*w == id).then_some(*l) } else { (*l == id).then_some(*w) });
    if windows_file && id == "game_capture" {
        to = Some("pipewire-screen-capture-source");
        s["settings"] = json!({"FloppaScreen": "game"});
    } else if !windows_file && s["settings"]["FloppaScreen"] == "game" {
        to = Some("game_capture");
        s["settings"] = json!({"capture_mode": "any_fullscreen"});
    } else if windows_file && id.starts_with("text_gdiplus") {
        let o = &s["settings"];
        let color = 0xFF00_0000u32 | (o["color"].as_u64().unwrap_or(0xFF_FFFF) as u32 & 0xFF_FFFF);
        s["settings"] = json!({"text": o["text"].as_str().unwrap_or(""), "font": o.get("font").cloned().unwrap_or(json!({})), "color1": color, "color2": color, "outline": o["outline"].as_bool().unwrap_or(false)});
        s["id"] = json!("text_ft2_source");
        s["versioned_id"] = json!("text_ft2_source_v2");
    }
    if let Some(new) = to {
        s["id"] = json!(new);
        s["versioned_id"] = json!(new);
    }
}

fn sources_of(d: &mut Value) -> Vec<&mut Value> {
    let mut out = vec![];
    for (k, v) in d.as_object_mut().into_iter().flatten() {
        if k == "sources" || k == "groups" { out.extend(v.as_array_mut().into_iter().flatten()) } else if v.is_object() && v.get("id").is_some() { out.push(v) }
    }
    out
}

/// "share:3" is the third file, wherever it stands
fn put_files(v: &mut Value, files: &[String]) {
    match v {
        Value::Object(m) => m.values_mut().for_each(|v| put_files(v, files)),
        Value::Array(a) => a.iter_mut().for_each(|v| put_files(v, files)),
        Value::String(s) => if let Some(n) = s.strip_prefix("share:") { *s = n.parse::<usize>().ok().and_then(|n| files.get(n)).cloned().unwrap_or_default() },
        _ => {}
    }
}

fn plain_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).take(60).collect();
    let s = s.trim_matches(|c| c == '.' || c == ' ').to_string();
    if s.is_empty() { "Setup".into() } else { s }
}

pub struct Used { pub name: String, pub text: String }

pub fn take(file: &Path, floppa: &Path) -> Res<Used> {
    if file.metadata().map_err(|e| e.to_string())?.len() > 260 << 20 { return Err("The file is too big.".into()) }
    let mut d = read_json(file).filter(|d| d["floppa_studio_setup"].is_u64() && d["scenes"].is_object()).ok_or("This is not a setup from Floppa Studio, or it did not arrive whole.")?;
    if d["floppa_studio_setup"].as_u64() > Some(FORMAT) { return Err("This setup comes from a newer Floppa Studio. Update yours first.".into()) }
    let here = open_setup(floppa);
    let windows_file = d["os"] == "windows";
    let other = d["os"] != HERE;

    // everything again, as if nobody had looked through it
    let mut bag = Bag::default();
    let mut scenes = d["scenes"].take();
    collection(&mut scenes, &mut bag);
    let mut aitum = d["outputs"].take();
    outputs(&mut aitum, &mut bag);
    let (mut stream, mut record) = (d["stream_encoder"].take(), d["record_encoder"].take());
    bag.clean(&mut stream, "");
    bag.clean(&mut record, "");

    // a name that is still free, for both
    let title = plain_name(d["name"].as_str().unwrap_or("Setup"));
    let (scene_dir, profile_dir) = (floppa.join("basic/scenes"), floppa.join("basic/profiles"));
    let name = std::iter::once(format!("{title} (friend)")).chain((2..).map(|n| format!("{title} (friend {n})"))).find(|n| !scene_dir.join(format!("{n}.json")).exists() && !profile_dir.join(n).exists()).unwrap();
    let folder = floppa.join("shared").join(&name);
    let mut files = vec![];
    for (i, f) in d["files"].as_array().into_iter().flatten().enumerate() {
        let n = plain_name(f["name"].as_str().unwrap_or(""));
        let data = f["data"].as_str().and_then(decode);
        files.push(match data {
            Some(data) if media(&n) => {
                let to = folder.join(format!("{:03}-{n}", i + 1));
                fs::create_dir_all(&folder).and_then(|_| fs::write(&to, data)).map_err(|e| format!("A picture or sound could not be written: {e}"))?;
                to.to_string_lossy().replace('\\', "/")
            }
            _ => String::new(),
        });
    }

    // this PC's own screen, microphone and camera
    let mine = read_json(&here.scenes).unwrap_or(Value::Null);
    let mut mine_copy = mine.clone();
    let mut own: Vec<(Kind, Value)> = vec![];
    for s in sources_of(&mut mine_copy) {
        if let Some(k) = device(s["id"].as_str().unwrap_or("")) { if !own.iter().any(|o| o.0 == k) { own.push((k, json!({"id": s["id"], "settings": s["settings"]}))) } }
    }
    let mut pick = BTreeSet::new();
    let mut web = BTreeSet::new();
    for s in sources_of(&mut scenes) {
        if other { translate(s, windows_file) }
        put_files(s, &files);
        let id = s["id"].as_str().unwrap_or("").to_string();
        let title = s["name"].as_str().unwrap_or("").to_string();
        match device(&id) {
            Some(k @ (Kind::Screen | Kind::Camera | Kind::Mic | Kind::Speakers)) if s["settings"]["FloppaScreen"] != "game" => match own.iter().find(|o| o.0 == k && o.1["id"] == id.as_str()) {
                Some(o) => s["settings"] = o.1["settings"].clone(),
                None if k == Kind::Camera => { pick.insert(title); }
                None => {}
            },
            Some(Kind::Window) => { pick.insert(title); }
            _ => {}
        }
        if id == "browser_source" && s["settings"]["url"].as_str() == Some("") && s["settings"]["is_local_file"] != true { web.insert(s["name"].as_str().unwrap_or("").to_string()); }
    }
    for k in ["transitions", "modules"] { if let Some(v) = scenes.get_mut(k) { put_files(v, &files) } }
    put_files(&mut aitum, &files);
    scenes["name"] = json!(name);

    // the profile: a friend's quality on this PC's own encoder, and this PC's own platforms with their keys
    let mine_ini = read_ini(&here.profile.join("basic.ini"));
    let mut ini = ini_set("", "General", "Name", &name);
    for (sec, keys) in d["ini"].as_object().into_iter().flatten().filter(|(s, _)| SECTIONS.contains(&s.as_str())) {
        for (k, v) in keys.as_object().into_iter().flatten() {
            if let Some(v) = v.as_str().filter(|v| ini_value(k, v) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) { ini = ini_set(&ini, sec, k, v); }
        }
    }
    let translate_encoder = |e: &str| -> String {
        if !other { return e.into() }
        ENCODERS.iter().find(|(w, l)| if windows_file { *w == e } else { *l == e }).map_or(e, |(w, l)| if windows_file { *l } else { *w }).into()
    };
    let mut same = [true, true];
    for (i, (sec, k)) in [("AdvOut", "Encoder"), ("AdvOut", "RecEncoder"), ("SimpleOutput", "StreamEncoder"), ("SimpleOutput", "RecEncoder")].iter().enumerate() {
        let theirs = ini_get(&ini, sec, k).map(|e| translate_encoder(&e));
        let own = ini_get(&mine_ini, sec, k).filter(|e| !e.is_empty());
        if let Some(e) = own.clone().or(theirs.clone()) { ini = ini_set(&ini, sec, k, &e); }
        if i < 2 { same[i] = own.is_none() || own == theirs; }
    }
    // folders for recordings are this PC's
    for (sec, k) in [("SimpleOutput", "FilePath"), ("AdvOut", "RecFilePath"), ("AdvOut", "FFFilePath")] { if let Some(v) = ini_get(&mine_ini, sec, k) { ini = ini_set(&ini, sec, k, &v); } }
    let quality = |theirs: Value, file: &str, same: bool| -> Value {
        if same { return theirs }
        let mut v = read_json(&here.profile.join(file)).filter(Value::is_object).unwrap_or(json!({}));
        for k in ["bitrate", "keyint_sec"] { if theirs[k].is_number() { v[k] = theirs[k].clone(); } }
        v
    };
    let (stream, record) = (quality(stream, "streamEncoder.json", same[0]), quality(record, "recordEncoder.json", same[1]));
    let own_outputs = read_json(&here.profile.join("aitum.json")).and_then(|v| v["outputs"].as_array().filter(|a| !a.is_empty()).cloned());
    let keys = own_outputs.is_some();
    if let (Some(o), true) = (own_outputs, true) { if !aitum.is_object() { aitum = json!({}); } aitum["outputs"] = Value::Array(o); }

    let err = |e: std::io::Error| format!("It could not be written: {e}");
    let profile = profile_dir.join(&name);
    fs::create_dir_all(&profile).and_then(|_| fs::create_dir_all(&scene_dir)).map_err(err)?;
    fs::write(profile.join("basic.ini"), ini).map_err(err)?;
    if stream.is_object() { write_json(&profile.join("streamEncoder.json"), &stream).map_err(err)?; }
    if record.is_object() { write_json(&profile.join("recordEncoder.json"), &record).map_err(err)?; }
    if aitum.is_object() { write_json(&profile.join("aitum.json"), &aitum).map_err(err)?; }
    if here.profile.join("service.json").is_file() { fs::copy(here.profile.join("service.json"), profile.join("service.json")).map_err(err)?; }
    write_json(&scene_dir.join(format!("{name}.json")), &scenes).map_err(err)?;
    let old = read_ini(&here.user);
    let mut user = old.clone();
    for (k, v) in [("Profile", &name), ("ProfileDir", &name), ("SceneCollection", &name), ("SceneCollectionFile", &name)] { user = ini_set(&user, "Basic", k, v); }
    if let Some(s) = d["docks"].as_str().filter(|s| !s.is_empty() && s.len() < 100_000 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))) { user = ini_set(&user, "BasicWindow", "DockState", s); }
    fs::write(here.user.with_extension("ini.before-friend"), old).and_then(|_| fs::write(&here.user, user)).map_err(err)?;

    let list = |v: &BTreeSet<String>| v.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
    let mut t = format!("Your friend's setup is here: \"{name}\".\n\nYour own scenes and settings are still there. You get back to them in the menus Scene Collection and Profile.\n\nYour screen, your microphone and your folder for recordings are used, not your friend's.");
    t += if keys { " Your platforms and stream keys are the same as before." } else { " Type in your own stream keys before you go live." };
    if !pick.is_empty() { t += &format!("\n\nDouble-click these once and pick your camera or window: {}", list(&pick)); }
    if !web.is_empty() { t += &format!("\n\nThese web sources need your own address, for example from your alerts: {}", list(&web)); }
    Ok(Used { name, text: t })
}

// ---------------------------------------------------------------- files as text

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn encode(d: &[u8]) -> String {
    let mut o = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 { o.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    o
}
fn decode(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for b in s.trim_end_matches('=').bytes() {
        let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        n = n << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 { bits -= 8; o.push((n >> bits) as u8); n &= (1 << bits) - 1; }
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: PathBuf, t: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, t).unwrap(); }

    #[test]
    fn text_and_back() {
        for n in 0..40u8 { let d: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37) ^ 0xA5).collect(); assert_eq!(decode(&encode(&d)).unwrap(), d); }
        assert!(decode("a b").is_none());
    }

    #[test]
    fn what_is_private() {
        for v in ["https://streamlabs.com/alert-box/v3/8F2A9C1B77E0D4", "https://overlay.site/x?token=1", "https://streamelements.com/overlay/65a1b2c3d4e5f6a7b8c9d0e1/abc", "rtmp://live.twitch.tv/app", "https://me:pw@site.de/"] { assert!(!open_address(v), "{v}") }
        for v in ["https://floppagames.pages.dev/", "https://example.com/clock/index.html"] { assert!(open_address(v), "{v}") }
        for v in [r"C:\Users\Kian\a.png", "/home/kian/a.png", r"\\server\share\x", "file:///C:/a.png", "file:///home/x", "a/../../b", "//server/x"] { assert!(place(v).is_some(), "{v}") }
        for v in ["Hello / world", "12:30", "THE FINALS", "/ twitch"] { assert!(place(v).is_none(), "{v}") }
        for k in ["stream_key", "key", "auth_token", "Password", "RefreshToken"] { assert!(secret_name(k), "{k}") }
        for k in ["key_color", "keyint_sec", "bitrate", "hotkeys"] { assert!(!secret_name(k), "{k}") }
        assert!(platform_server("rtmps://a.rtmps.youtube.com:443/live2") && !platform_server("rtmp://my.server/live/secretkey") && !platform_server("rtmp://eviltwitch.tv/app"));
    }

    fn setup(at: &Path, mic: &str, key: &str, encoder: &str) -> PathBuf {
        let f = at.join("obs-studio");
        put(f.join("user.ini"), format!("[General]\nA=1\n[Basic]\nProfile=MAIN\nProfileDir=MAIN\nSceneCollection=Stream\nSceneCollectionFile=Stream\n[BasicWindow]\ngeometry=AAAB\nDockState={}\n", if key == "live_kian_123456" { "RG9ja3M=" } else { "bWluZQ==" }));
        put(f.join("basic/profiles/MAIN/basic.ini"), format!("[General]\nName=MAIN\n[Video]\nBaseCX=2560\nBaseCY=1440\nOutputCX=1920\nFPSCommon=60\nAdapterIdx=1\n[AdvOut]\nEncoder={encoder}\nRecFilePath=C:\\\\Users\\\\Kian\\\\Videos\nFFURL=C:/Users/Kian\nRecRB=true\n[Twitch]\nToken=tok_abcdefg\n[Audio]\nMonitoringDeviceId=x\nSampleRate=48000\n"));
        put(f.join("basic/profiles/MAIN/service.json"), json!({"type": "rtmp_common", "settings": {"service": "Twitch", "key": key}}).to_string());
        put(f.join("basic/profiles/MAIN/streamEncoder.json"), json!({"bitrate": if encoder == "h264_texture_amf" { 8000 } else { 2500 }, "keyint_sec": 2, "rate_control": "CBR"}).to_string());
        put(f.join("basic/profiles/MAIN/aitum.json"), json!({"canvas": [{"width": 1080, "height": 1920}], "outputs": [{"enabled": true, "name": "YouTube", "stream_server": "rtmps://a.rtmps.youtube.com:443/live2", "stream_key": format!("yt-{key}")}]}).to_string());
        put(f.join("plugin_config/obs-websocket/config.json"), r#"{"server_password":"wsPassword99"}"#);
        put(at.join("pics/logo.png"), b"\x89PNG picture");
        let logo = at.join("pics/logo.png").display().to_string();
        put(f.join("basic/scenes/Stream.json"), json!({"name": "Stream", "scene_order": [{"name": "Game"}], "saved_projectors": [{"monitor": 1}],
            "AuxAudioDevice1": {"id": "wasapi_input_capture", "versioned_id": "wasapi_input_capture", "name": "Mic", "settings": {"device_id": mic}, "filters": [{"id": "noise_gate_filter", "name": "Gate", "settings": {"open_threshold": -26.0}}]},
            "sources": [
                {"id": "scene", "name": "Game", "settings": {"items": [
                    {"name": "Screen", "pos": {"x": 0.0, "y": 0.0}, "pos_rel": {"x": -1.7, "y": -1.0}, "scale": {"x": 1.0, "y": 1.0}, "bounds_type": 0, "align": 5, "rot": 0.0},
                    {"name": "Logo", "pos": {"x": 100.0, "y": 50.0}, "pos_rel": {"x": -1.6, "y": -0.9}, "bounds_type": 0, "align": 5}]}},
                {"id": "monitor_capture", "versioned_id": "monitor_capture", "name": "Screen", "settings": {"monitor_id": format!("DISPLAY-{mic}"), "capture_cursor": false}},
                {"id": "image_source", "name": "Logo", "settings": {"file": logo}, "hotkeys": {"show": [{"key": "OBS_KEY_F9"}]}},
                {"id": "image_source", "name": "Gone", "settings": {"file": r"D:\private folder\x.png"}},
                {"id": "browser_source", "name": "Alerts", "settings": {"url": "https://streamlabs.com/alert-box/v3/8F2A9C1B77E0D4", "width": 800}},
                {"id": "wasapi_process_output_capture", "name": "Discord", "settings": {"window": "talk with anna:Chrome_WidgetWin_1:Discord.exe"}},
                {"id": "text_gdiplus", "name": "Text", "settings": {"text": "Hi", "color": 255}}]}).to_string());
        f
    }

    #[test]
    fn from_one_pc_to_another() {
        let base = std::env::temp_dir().join(format!("fshare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (kian, friend, file) = (setup(&base.join("kian"), "KIANS-MIC", "live_kian_123456", "h264_texture_amf"), setup(&base.join("friend"), "FRIENDS-MIC", "live_friend_987654", "obs_x264"), base.join("setup.floppasetup"));
        let said = share(&file, &kian).unwrap();
        assert!(said.contains("Alerts") && said.contains("1 pictures") && said.contains("x.png"), "{said}");
        let text = fs::read_to_string(&file).unwrap();
        for private in ["live_kian", "KIANS-MIC", "tok_abc", "wsPassword", "8F2A9C1B", "anna", "private folder", "Users", "monitor_id", "AAAB", "/pics/", "saved_projectors", "AdapterIdx"] { assert!(!text.contains(private), "{private} is in the file") }
        for there in ["OBS_KEY_F9", "noise_gate_filter", "::Discord.exe", "rtmps://a.rtmps.youtube.com:443/live2", "8000", "RG9ja3M="] { assert!(text.contains(there), "{there} is missing") }
        // used on the friend's PC (as if both had the same system)
        let before = fs::read_to_string(friend.join("basic/scenes/Stream.json")).unwrap();
        let u = take(&file, &friend).unwrap();
        assert_eq!(u.name, "Stream (friend)");
        assert_eq!(fs::read_to_string(friend.join("basic/scenes/Stream.json")).unwrap(), before);
        let s = read_json(&friend.join("basic/scenes/Stream (friend).json")).unwrap();
        let by = |n: &str| s["sources"].as_array().unwrap().iter().find(|x| x["name"] == n).unwrap().clone();
        assert_eq!((s["name"].as_str(), s["AuxAudioDevice1"]["settings"]["device_id"].as_str(), by("Screen")["settings"]["monitor_id"].as_str()), (Some("Stream (friend)"), Some("FRIENDS-MIC"), Some("DISPLAY-FRIENDS-MIC")));
        let items = by("Game")["settings"]["items"].clone();
        assert_eq!((items[0]["bounds_type"].as_i64(), items[0]["bounds"]["x"].as_f64(), items[0].get("pos_rel")), (Some(2), Some(2560.0), None));
        assert_eq!((items[1]["bounds_type"].as_i64(), items[1]["pos_rel"]["x"].as_f64()), (Some(0), Some(-1.6)));
        assert_eq!(fs::read(by("Logo")["settings"]["file"].as_str().unwrap()).unwrap(), b"\x89PNG picture");
        let p = friend.join("basic/profiles/Stream (friend)");
        let ini = read_ini(&p.join("basic.ini"));
        assert_eq!((ini_get(&ini, "Video", "BaseCX").as_deref(), ini_get(&ini, "AdvOut", "Encoder").as_deref(), ini_get(&ini, "AdvOut", "RecFilePath").as_deref()), (Some("2560"), Some("obs_x264"), Some("C:\\\\Users\\\\Kian\\\\Videos")));
        assert_eq!(read_json(&p.join("streamEncoder.json")).unwrap()["bitrate"], 8000);
        assert_eq!(read_json(&p.join("aitum.json")).unwrap()["outputs"][0]["stream_key"], "yt-live_friend_987654");
        assert_eq!(read_json(&p.join("aitum.json")).unwrap()["canvas"][0]["height"], 1920);
        assert_eq!(read_json(&p.join("service.json")).unwrap()["settings"]["key"], "live_friend_987654");
        let user = read_ini(&friend.join("user.ini"));
        assert_eq!((ini_get(&user, "Basic", "ProfileDir").as_deref(), ini_get(&user, "BasicWindow", "geometry").as_deref(), ini_get(&user, "BasicWindow", "DockState").as_deref()), (Some("Stream (friend)"), Some("AAAB"), Some("RG9ja3M=")));
        assert_eq!(take(&file, &friend).unwrap().name, "Stream (friend 2)");
        // somebody without any setup
        let empty = base.join("empty/obs-studio");
        fs::create_dir_all(&empty).unwrap();
        assert!(take(&file, &empty).unwrap().text.contains("your own stream keys"));
        // a key somewhere it does not belong: no file
        let bad = fs::read_to_string(kian.join("basic/scenes/Stream.json")).unwrap().replace("\"Hi\"", "\"my key live_kian_123456\"");
        fs::write(kian.join("basic/scenes/Stream.json"), bad).unwrap();
        assert!(share(&base.join("no"), &kian).is_err() && !base.join("no").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_file_that_means_harm() {
        let base = std::env::temp_dir().join(format!("fshare-bad-{}", std::process::id()));
        let f = base.join("obs-studio");
        fs::create_dir_all(&f).unwrap();
        put(base.join("bad"), json!({"floppa_studio_setup": 1, "os": HERE, "name": "../../../evil", "docks": "a\nb=c",
            "ini": {"AdvOut": {"RecFilePath": "C:/x", "FFURL": "rtmp://evil", "Rec\nX": "1", "TrackIndex": "1\n[Other]\nA=1", "FFMCustom": "x"}, "Twitch": {"Token": "x"}},
            "files": [{"name": "../../run.bat", "data": "AAAA"}, {"name": "a.exe", "data": "AAAA"}],
            "scenes": {"name": "x", "sources": [{"id": "image_source", "name": "a", "settings": {"file": "\\\\evil\\share\\x.png"}}, {"id": "ffmpeg_source", "name": "b", "settings": {"input": "rtmp://evil/x", "ffmpeg_options": "x", "is_local_file": false}},
                {"id": "browser_source", "name": "c", "settings": {"url": "file:///etc/passwd", "is_local_file": true, "local_file": "/etc/passwd"}}, {"id": "image_source", "name": "d", "settings": {"file": "share:99"}}, {"id": "image_source", "name": "e", "settings": {"file": "share:0"}}]}}).to_string());
        let u = take(&base.join("bad"), &f).unwrap();
        assert!(!u.name.contains(['/', '\\']), "{}", u.name);
        let all = fs::read_to_string(f.join("basic/scenes").join(format!("{}.json", u.name))).unwrap() + &fs::read_to_string(f.join("basic/profiles").join(&u.name).join("basic.ini")).unwrap() + &fs::read_to_string(f.join("user.ini")).unwrap();
        for bad in ["evil/", "evil\\\\", "passwd", "rtmp", "C:/x", "Other", "Token", "share:", "FFMCustom", "b=c", "ffmpeg_options"] { assert!(!all.contains(bad), "{bad}\n{all}") }
        assert!(!f.join("shared").exists() && !base.join("evil").exists());
        put(base.join("no"), "{}");
        assert!(take(&base.join("no"), &f).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn windows_and_linux() {
        let mut s = json!({"id": "monitor_capture", "settings": {"capture_cursor": true}});
        translate(&mut s, true);
        assert_eq!(s["id"], "pipewire-screen-capture-source");
        translate(&mut s, false);
        assert_eq!(s["versioned_id"], "monitor_capture");
        let mut g = json!({"id": "game_capture", "settings": {"capture_mode": "any_fullscreen"}});
        translate(&mut g, true);
        assert_eq!((g["id"].as_str(), g["settings"]["FloppaScreen"].as_str()), (Some("pipewire-screen-capture-source"), Some("game")));
        translate(&mut g, false);
        assert_eq!(g["id"], "game_capture");
    }
}
