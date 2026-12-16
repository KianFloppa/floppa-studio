//! The stream alerts setup shared by every "Stream alerts (native)" source (Kian, 2026-12-16: the source itself keeps
//! only its size and position; everything else is on Floppa Studio's Settings page "Stream alerts", with export and
//! import as a .txt file).
//!
//! The setup is one JSON file in the module's config folder (plugin_config/floppa-native/alerts.json). The settings
//! page talks to this module through libobs's global proc handler, so the frontend needs nothing from Rust:
//!
//! - `floppa_alerts_get(out string json)`: {"setup": {...}, "connected": bool, "sources": n, "builtin": [[id, name]],
//!   "types": [[key, name]]}
//! - `floppa_alerts_set(in string json)`: a setup as above ("setup" object or the setup itself); saved at once
//! - `floppa_alerts_test(in string kind)`: an example alert of that kind in every alerts source, with its sound
//!
//! Setup JSON: {"seconds": 6, "font": 0, "volume": 80, "sound": "rise",
//!   "types": {"follow": {"on": true, "sound": "same"}, ...}}
//! A sound is "none", a built-in sound's id, "file:<path>", or (per type) "same" for the sound of every alert.

use crate::alerts::{Alert, BUILTIN, KINDS};
use crate::obs;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// First line of an exported .txt (Import only takes files that start with it)
pub const EXPORT_HEADER: &str = "Floppa Studio stream alerts";

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub seconds: i64,
    pub font: i64,
    pub volume: i64,
    pub sound: String,
    /// per KINDS entry: shown, sound
    pub kinds: Vec<(bool, String)>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            seconds: 6,
            font: 0,
            volume: 80,
            sound: crate::alerts::DEFAULT_SOUND.to_string_lossy().into_owned(),
            kinds: KINDS.iter().map(|_| (true, "same".to_string())).collect(),
        }
    }
}

/// A sound value as the setup keeps it: "none", a built-in id, "file:<path>" (and "same" where `same` is allowed)
fn clean_sound(v: &str, same: bool) -> Option<String> {
    let v = v.trim();
    if v == "none" || (same && v == "same") || BUILTIN.iter().any(|b| b.0.to_bytes() == v.as_bytes()) {
        return Some(v.to_string());
    }
    v.strip_prefix("file:").filter(|p| !p.trim().is_empty() && p.len() < 1024).map(|p| format!("file:{}", p.trim()))
}

impl Setup {
    pub fn to_json(&self) -> Value {
        let mut types = serde_json::Map::new();
        for (k, (on, sound)) in KINDS.iter().zip(&self.kinds) {
            types.insert(k.0.to_string(), json!({ "on": on, "sound": sound }));
        }
        json!({ "seconds": self.seconds, "font": self.font, "volume": self.volume, "sound": self.sound, "types": types })
    }

    /// Takes what is valid and keeps the default for anything missing or wrong
    pub fn from_json(v: &Value) -> Setup {
        let v = if v.get("setup").is_some_and(Value::is_object) { &v["setup"] } else { v };
        let d = Setup::default();
        Setup {
            seconds: v["seconds"].as_i64().unwrap_or(d.seconds).clamp(2, 30),
            font: v["font"].as_i64().unwrap_or(d.font).clamp(0, 2),
            volume: v["volume"].as_i64().unwrap_or(d.volume).clamp(0, 100),
            sound: v["sound"].as_str().and_then(|s| clean_sound(s, false)).unwrap_or(d.sound),
            kinds: KINDS
                .iter()
                .map(|k| {
                    let t = &v["types"][k.0];
                    (t["on"].as_bool().unwrap_or(true), t["sound"].as_str().and_then(|s| clean_sound(s, true)).unwrap_or_else(|| "same".into()))
                })
                .collect(),
        }
    }

    /// The sound file of a setup value: None for no sound, Some("") for "the same as every alert"
    pub fn path_of(v: &str) -> Option<String> {
        match v.strip_prefix("file:") {
            Some(p) => crate::alerts::pick_path("file", p),
            None => crate::alerts::pick_path(v, ""),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the one setup, saved in the module's config folder

static SETUP: Mutex<Option<Setup>> = Mutex::new(None);
/// goes up with every change, so sources notice it in their tick
static VERSION: AtomicU64 = AtomicU64::new(1);

fn config_file() -> Option<std::path::PathBuf> {
    let api = obs::api();
    unsafe {
        let p = (api.obs_module_get_config_path)(crate::module(), c"alerts.json".as_ptr());
        if p.is_null() {
            return None;
        }
        let s = CStr::from_ptr(p).to_string_lossy().into_owned();
        (api.bfree)(p as *mut c_void);
        Some(std::path::PathBuf::from(s))
    }
}

/// Is there a saved setup yet? (no: a source may bring its settings from 0.7.0/0.7.1)
pub fn saved() -> bool {
    config_file().is_some_and(|f| f.exists())
}

/// The setup and its version
pub fn get() -> (u64, Setup) {
    let mut g = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let loaded = config_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| Setup::from_json(&v))
            .unwrap_or_default();
        *g = Some(loaded);
    }
    (VERSION.load(Ordering::Relaxed), g.clone().unwrap_or_default())
}

/// Uses and saves a new setup
pub fn set(s: Setup) {
    if let Some(f) = config_file() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(&s.to_json()).unwrap_or_default();
        if let Err(e) = std::fs::write(&f, text) {
            obs::log(obs::LOG_INFO, &format!("alerts: can't save {} ({e})", f.display()));
        }
    }
    *SETUP.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------------------------
// the alert sources that exist right now (for the test buttons and the connection status)

struct Entry {
    id: usize,
    queue: Arc<Mutex<VecDeque<Alert>>>,
    connected: Arc<AtomicBool>,
}

static SOURCES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

pub fn add_source(id: usize, queue: Arc<Mutex<VecDeque<Alert>>>, connected: Arc<AtomicBool>) {
    if let Ok(mut v) = SOURCES.lock() {
        v.push(Entry { id, queue, connected });
    }
}

pub fn remove_source(id: usize) {
    if let Ok(mut v) = SOURCES.lock() {
        v.retain(|e| e.id != id);
    }
}

/// An example alert of a kind, as the test buttons show it
pub fn example(kind: &str) -> Alert {
    let (platform, color, title, text) = match kind {
        "follow" => ("TW", 0x9146ff, "FloppaFan followed", ""),
        "gift" => ("TW", 0x9146ff, "FloppaFan gifted 5 Tier 1 subs to the community!", ""),
        "raid" => ("TW", 0x9146ff, "FloppaFan is raiding with 42 viewers", ""),
        "bits" => ("TW", 0x9146ff, "FloppaFan cheered 500 bits", "nice play"),
        "superchat" => ("YT", 0xff0000, "FloppaFan sent a Super Chat of 5.00 EUR", "love the streams"),
        _ => ("TW", 0x9146ff, "FloppaFan subscribed at Tier 1. They've subscribed for 3 months!", "Test alert from Floppa Studio"),
    };
    let kind = if KINDS.iter().any(|k| k.0 == kind) { kind } else { "sub" };
    Alert {
        kind: kind.into(),
        platform: platform.into(),
        color,
        name: "FloppaFan".into(),
        title: title.into(),
        text: text.into(),
        silent: false,
        // the same icons as StreamChat's (model.rs Platform::icon_url)
        icon: format!("https://www.google.com/s2/favicons?domain={}&sz=64", if platform == "YT" { "youtube.com" } else { "twitch.tv" }),
    }
}

fn test(kind: &str) -> usize {
    let a = example(kind);
    let v = SOURCES.lock().unwrap_or_else(|e| e.into_inner());
    for e in v.iter() {
        if let Ok(mut q) = e.queue.lock() {
            if q.len() < 50 {
                q.push_back(a.clone());
            }
        }
    }
    v.len()
}

fn status() -> Value {
    let v = SOURCES.lock().unwrap_or_else(|e| e.into_inner());
    let connected = v.iter().any(|e| e.connected.load(Ordering::Relaxed));
    json!({
        "setup": get().1.to_json(),
        "connected": connected,
        "sources": v.len(),
        "builtin": BUILTIN.iter().map(|b| json!([b.0.to_string_lossy(), b.1.to_string_lossy()])).collect::<Vec<_>>(),
        "types": KINDS.iter().map(|k| json!([k.0, k.3.to_string_lossy()])).collect::<Vec<_>>(),
        "fonts": ["Inter (clean)", "Sniglet (round, like the Floppa games)", "Barlow Condensed (bold, narrow)"],
    })
}

// ---------------------------------------------------------------------------------------------------------------
// procs for the settings page

unsafe fn arg(cd: *mut c_void, name: &CStr) -> String {
    let mut p: *const c_char = std::ptr::null();
    if !(obs::api().calldata_get_string)(cd, name.as_ptr(), &mut p) || p.is_null() {
        return String::new();
    }
    CStr::from_ptr(p).to_string_lossy().into_owned()
}

unsafe fn answer(cd: *mut c_void, name: &CStr, text: &str) {
    let c = CString::new(text.replace('\0', "")).unwrap_or_default();
    let b = c.as_bytes_with_nul();
    (obs::api().calldata_set_data)(cd, name.as_ptr(), b.as_ptr() as *const c_void, b.len());
}

unsafe extern "C" fn proc_get(_: *mut c_void, cd: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| answer(cd, c"json", &status().to_string())));
}

unsafe extern "C" fn proc_set(_: *mut c_void, cd: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(v) = serde_json::from_str::<Value>(&arg(cd, c"json")) {
            set(Setup::from_json(&v));
        }
    }));
}

unsafe extern "C" fn proc_test(_: *mut c_void, cd: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        test(&arg(cd, c"kind"));
    }));
}

pub fn register_procs() {
    let api = obs::api();
    unsafe {
        let ph = (api.obs_get_proc_handler)();
        if ph.is_null() {
            return;
        }
        (api.proc_handler_add)(ph, c"void floppa_alerts_get(out string json)".as_ptr(), proc_get, std::ptr::null_mut());
        (api.proc_handler_add)(ph, c"void floppa_alerts_set(in string json)".as_ptr(), proc_set, std::ptr::null_mut());
        (api.proc_handler_add)(ph, c"void floppa_alerts_test(in string kind)".as_ptr(), proc_test, std::ptr::null_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_json() {
        let d = Setup::default();
        assert_eq!(Setup::from_json(&d.to_json()), d);
        let v = json!({"seconds": 99, "font": 1, "sound": "file:C:/a.mp3",
            "types": {"raid": {"on": false, "sound": "steel"}, "sub": {"sound": "bogus"}}});
        let s = Setup::from_json(&v);
        assert_eq!(s.seconds, 30);
        assert_eq!(s.font, 1);
        assert_eq!(s.sound, "file:C:/a.mp3");
        let raid = KINDS.iter().position(|k| k.0 == "raid").unwrap();
        let sub = KINDS.iter().position(|k| k.0 == "sub").unwrap();
        assert_eq!(s.kinds[raid], (false, "steel".to_string()));
        assert_eq!(s.kinds[sub], (true, "same".to_string()));
        // the settings page sends {"setup": ...} too
        assert_eq!(Setup::from_json(&json!({"setup": v})), s);
        assert_eq!(Setup::path_of("none"), None);
        assert_eq!(Setup::path_of("same"), Some(String::new()));
        assert_eq!(Setup::path_of("file:C:/a.mp3").as_deref(), Some("C:/a.mp3"));
        assert!(Setup::path_of("rise").unwrap().ends_with("rhea.ogg"));
        for k in KINDS {
            assert_eq!(example(k.0).kind, k.0);
        }
    }
}
