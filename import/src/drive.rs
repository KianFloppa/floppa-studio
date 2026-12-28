// Floppa Studio on Linux: brings the setup from a Windows drive over. Finds the drive and the setup by itself, only ever
// reads there, and keeps what was here before as a backup folder.
//
//   floppa-studio-import-windows            looks, asks, copies (menu "Tools", or the right click on the app's icon)
//   floppa-studio-import-windows --offer    the same at the start of Floppa Studio, but only once and only when there is something
//   floppa-studio-import-windows FOLDER     this folder (.../config/obs-studio or .../AppData/Roaming/obs-studio), no questions

use crate::{adapt_aitum_config, builtin_stream_output, copy_dir, ini_get, ini_set, read_ini, read_json, write_json};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Res<T> = Result<T, String>;

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()))
}
fn own_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".config")).join("floppa-studio")
}
fn say(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
fn names(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

// ---------------------------------------------------------------- windows with a question

pub fn tell(text: &str, bad: bool) {
    Windows::new().tell(text, bad);
}

/// KDE's or GNOME's own small windows. Without either: the terminal, and nobody is asked
struct Windows(Option<&'static str>);
impl Windows {
    fn new() -> Windows {
        let there = |p: &str| std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| d.join(p).is_file()));
        let screen = std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
        Windows(if !screen { None } else if there("kdialog") { Some("kdialog") } else if there("zenity") { Some("zenity") } else { None })
    }
    fn tell(&self, text: &str, bad: bool) {
        println!("{text}");
        let _ = match self.0 {
            Some("kdialog") => Command::new("kdialog").args(["--title", "Floppa Studio", if bad { "--sorry" } else { "--msgbox" }, text]).status(),
            Some(z) => Command::new(z).args(["--title=Floppa Studio", if bad { "--warning" } else { "--info" }, "--no-markup", "--width=560"]).arg(format!("--text={text}")).status(),
            None => return,
        };
    }
    fn ask(&self, text: &str, yes: &str, no: &str) -> bool {
        match self.0 {
            Some("kdialog") => Command::new("kdialog").args(["--title", "Floppa Studio", "--yes-label", yes, "--no-label", no, "--yesno", text]).status().is_ok_and(|s| s.success()),
            Some(z) => Command::new(z).args(["--title=Floppa Studio", "--question", "--no-markup", "--width=560"]).arg(format!("--ok-label={yes}")).arg(format!("--cancel-label={no}")).arg(format!("--text={text}")).status().is_ok_and(|s| s.success()),
            None => true,
        }
    }
    /// The number of the chosen line
    fn choose(&self, text: &str, lines: &[String]) -> Option<usize> {
        let mut c;
        match self.0 {
            None => return Some(0),
            Some("kdialog") => {
                c = Command::new("kdialog");
                c.args(["--title", "Floppa Studio", "--menu", text]);
                for (i, l) in lines.iter().enumerate() {
                    c.arg(i.to_string()).arg(l);
                }
            }
            Some(z) => {
                c = Command::new(z);
                c.args(["--title=Floppa Studio", "--list", "--width=720", "--height=320", "--column=n", "--column=Setup", "--hide-column=1", "--print-column=1"]).arg(format!("--text={text}"));
                for (i, l) in lines.iter().enumerate() {
                    c.arg(i.to_string()).arg(l);
                }
            }
        }
        let o = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        String::from_utf8_lossy(&o.stdout).trim().parse().ok().filter(|i| *i < lines.len())
    }
}

// ---------------------------------------------------------------- the drives

#[derive(Debug, Default, PartialEq)]
struct Drives {
    /// where Windows drives are open already
    open: Vec<PathBuf>,
    /// (partition, size) of closed ones
    closed: Vec<(String, u64)>,
    /// locked with BitLocker: can't be read without its key
    locked: usize,
}

fn drives_in(lsblk: &Value) -> Drives {
    let mut d = Drives::default();
    fn walk(list: &Value, d: &mut Drives) {
        for b in list.as_array().into_iter().flatten() {
            let text = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("");
            let size = b.get("size").and_then(|s| s.as_u64().or_else(|| s.as_str()?.parse().ok())).unwrap_or(0);
            match text("fstype") {
                "ntfs" | "ntfs3" => {
                    let at: Vec<&str> = b.get("mountpoints").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
                    if let Some(p) = at.first() {
                        d.open.push(PathBuf::from(p));
                    } else if size > 10 << 30 {
                        // the small ones are Windows' repair partitions
                        d.closed.push((text("path").to_string(), size));
                    }
                }
                "BitLocker" => d.locked += 1,
                _ => {}
            }
            if let Some(c) = b.get("children") {
                walk(c, d);
            }
        }
    }
    walk(&lsblk["blockdevices"], &mut d);
    d.closed.sort_by_key(|c| std::cmp::Reverse(c.1));
    d
}
fn drives() -> Drives {
    say("lsblk", &["-J", "-b", "-o", "PATH,FSTYPE,SIZE,MOUNTPOINTS"]).and_then(|t| serde_json::from_str(&t).ok()).map(|v| drives_in(&v)).unwrap_or_default()
}

/// Opened by us, read only, and closed again at the end
struct Opened(Vec<String>);
impl Opened {
    fn open(&mut self, part: &str) -> Option<PathBuf> {
        let t = say("udisksctl", &["mount", "-b", part, "-o", "ro"])?;
        self.0.push(part.into());
        // "Mounted /dev/nvme0n1p3 at /run/media/kian/Windows"
        t.split_once(" at ").map(|(_, p)| PathBuf::from(p.trim_end_matches('.')))
    }
}
impl Drop for Opened {
    fn drop(&mut self) {
        for p in &self.0 {
            say("udisksctl", &["unmount", "-b", p]);
        }
    }
}

// ---------------------------------------------------------------- the setups on them

#[derive(Clone, Debug, PartialEq)]
struct Setup {
    /// the folder with "basic" in it
    dir: PathBuf,
    /// what was "C:\" there
    drive: PathBuf,
    floppa: bool,
    who: String,
    scenes: Vec<String>,
    used: u64,
}

fn setup_at(dir: PathBuf, drive: &Path, floppa: bool, who: &str) -> Option<Setup> {
    let files: Vec<PathBuf> = names(&dir.join("basic/scenes")).into_iter().filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    if files.is_empty() {
        return None;
    }
    let used = files.iter().filter_map(|p| p.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).max().unwrap_or(0);
    let scenes = files.iter().filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
    Some(Setup { dir, drive: drive.into(), floppa, who: who.into(), scenes, used })
}

/// Everything on one Windows drive: installed Floppa Studio, one that was only unpacked somewhere, and OBS Studio
fn setups_on(drive: &Path) -> Vec<Setup> {
    let mut found = Vec::new();
    // unpacked ones have FloppaStudio.exe next to their "config" folder
    let portable = |dir: &Path, who: &str, found: &mut Vec<Setup>| {
        if dir.join("FloppaStudio.exe").is_file() {
            found.extend(setup_at(dir.join("config/obs-studio"), drive, true, who));
        }
    };
    for user in names(&drive.join("Users")) {
        let who = user.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if matches!(who.as_str(), "Public" | "Default" | "Default User" | "All Users") {
            continue;
        }
        portable(&user.join("AppData/Local/Programs/FloppaStudio"), &who, &mut found);
        for place in ["Desktop", "Downloads", "Documents", "OneDrive/Desktop", "OneDrive/Documents"] {
            for a in names(&user.join(place)) {
                portable(&a, &who, &mut found);
                if a.is_dir() && a.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("floppa")) {
                    for b in names(&a) {
                        portable(&b, &who, &mut found);
                    }
                }
            }
        }
        found.extend(setup_at(user.join("AppData/Roaming/obs-studio"), drive, false, &who));
    }
    for a in names(drive).into_iter().chain(names(&drive.join("Program Files"))) {
        portable(&a, "", &mut found);
    }
    found
}

/// The one somebody most likely means first: Floppa Studio before OBS, then what was used last
fn sorted(mut v: Vec<Setup>) -> Vec<Setup> {
    let mut seen = BTreeSet::new();
    v.retain(|s| seen.insert(s.dir.clone()));
    v.sort_by_key(|s| (!s.floppa, std::cmp::Reverse(s.used)));
    v
}

fn day(t: u64) -> String {
    say("date", &["-d", &format!("@{t}"), "+%d.%m.%Y"]).unwrap_or_default()
}
fn describe(s: &Setup) -> String {
    let n = s.scenes.len();
    format!("{}{}, last used {}, {n} scene collection{}: {}", if s.floppa { "Floppa Studio" } else { "OBS Studio" }, if s.who.is_empty() { String::new() } else { format!(" of {}", s.who) }, day(s.used), if n == 1 { "" } else { "s" }, s.scenes.iter().take(4).cloned().collect::<Vec<_>>().join(", "))
}

// ---------------------------------------------------------------- the files that scenes point at

/// "C:\a\b" or "C:/a/b", also as "file:///C:/a/b"
fn windows_path(v: &str) -> Option<(char, &str)> {
    let p = v.strip_prefix("file:///").unwrap_or(v);
    let b = p.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')).then(|| (b[0].to_ascii_uppercase() as char, &p[3..]))
}

/// Windows doesn't care about upper and lower case, Linux does
fn look_up(root: &Path, rest: &str) -> Option<PathBuf> {
    let mut at = root.to_path_buf();
    for part in rest.split(['\\', '/']).filter(|p| !p.is_empty()) {
        if part == ".." || part == "." {
            return None;
        }
        let exact = at.join(part);
        at = if exact.exists() { exact } else { names(&at).into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == part.to_lowercase()))? };
    }
    Some(at)
}

struct Files {
    /// the drive of the setup first, then all other Windows drives (for D: and so on)
    drives: Vec<PathBuf>,
    into: PathBuf,
    done: HashMap<String, String>,
    missing: BTreeSet<String>,
    copied: usize,
    failed: Option<String>,
}
impl Files {
    fn find(&self, letter: char, rest: &str) -> Option<PathBuf> {
        let own_first = letter == 'C';
        let others = self.drives.iter().skip(1).chain(self.drives.first());
        let order: Vec<&PathBuf> = if own_first { self.drives.iter().collect() } else { others.collect() };
        order.into_iter().find_map(|d| look_up(d, rest))
    }
    /// Copies what this points at and gives the new place, or the old text when there is nothing
    fn bring(&mut self, value: &str) -> String {
        let Some((letter, rest)) = windows_path(value) else { return value.into() };
        if let Some(new) = self.done.get(value) {
            return new.clone();
        }
        let Some(from) = self.find(letter, rest) else {
            self.missing.insert(value.into());
            return value.into();
        };
        let to = self.into.join(format!("{:03}-{}", self.done.len() + 1, from.file_name().unwrap_or_default().to_string_lossy()));
        let result = if from.is_dir() {
            // a folder of pictures for a slideshow: its files, not everything below
            fs::create_dir_all(&to).and_then(|_| {
                for f in names(&from).iter().filter(|f| f.is_file()).take(2000) {
                    fs::copy(f, to.join(f.file_name().unwrap_or_default()))?;
                    self.copied += 1;
                }
                Ok(())
            })
        } else {
            fs::create_dir_all(&self.into).and_then(|_| fs::copy(&from, &to)).map(|_| self.copied += 1)
        };
        if let Err(e) = result {
            self.failed.get_or_insert(format!("{}: {e}", from.display()));
            return value.into();
        }
        let new = format!("{}{}", if value.starts_with("file:///") { "file://" } else { "" }, to.display());
        self.done.insert(value.into(), new.clone());
        new
    }
    fn fix(&mut self, v: &mut Value) {
        match v {
            Value::Object(m) => m.values_mut().for_each(|v| self.fix(v)),
            Value::Array(a) => a.iter_mut().for_each(|v| self.fix(v)),
            Value::String(s) => *s = self.bring(s),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- what is called differently on Linux

/// (on Windows, here, does somebody have to pick the screen, window or camera again?)
const SOURCES: [(&str, &str, bool); 7] = [
    ("game_capture", "pipewire-screen-capture-source", false),
    ("monitor_capture", "pipewire-screen-capture-source", false),
    ("window_capture", "pipewire-window-capture-source", true),
    ("dshow_input", "v4l2_input", true),
    ("wasapi_output_capture", "pulse_output_capture", false),
    ("wasapi_input_capture", "pulse_input_capture", false),
    ("input-overlay", "floppa_input_overlay", false),
];
const ENCODERS: [(&str, &str); 10] = [
    ("h264_texture_amf", "ffmpeg_vaapi_tex"), ("h265_texture_amf", "hevc_ffmpeg_vaapi_tex"), ("av1_texture_amf", "av1_ffmpeg_vaapi_tex"),
    ("h264_fallback_amf", "ffmpeg_vaapi"), ("h265_fallback_amf", "hevc_ffmpeg_vaapi"), ("av1_fallback_amf", "av1_ffmpeg_vaapi"),
    ("obs_nvenc_h264_tex", "ffmpeg_vaapi_tex"), ("obs_nvenc_hevc_tex", "hevc_ffmpeg_vaapi_tex"), ("obs_nvenc_av1_tex", "av1_ffmpeg_vaapi_tex"),
    ("HQCBR", "CBR"),
];
/// Filters that come with Floppa Studio. Everything else was a plugin on Windows
const FILTERS: [&str; 22] = [
    "mask", "crop", "gain", "basic_eq", "color", "scale", "scroll", "gpu_delay", "color_key", "clut", "sharpness", "chroma_key", "async_delay",
    "noise_suppress", "invert_polarity", "noise_gate", "compressor", "limiter", "expander", "upward_compressor", "luma_key", "hdr_tonemap",
];
fn plain_filter(id: &str) -> &str {
    let id = id.rsplit_once("_v").filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map_or(id, |(a, _)| a);
    id.strip_suffix("_filter").unwrap_or(id)
}

#[derive(Default, Debug)]
struct Report { scenes: usize, profiles: usize, outputs: usize, games: BTreeSet<String>, screens: BTreeSet<String>, pick: BTreeSet<String>, gone: BTreeSet<String>, filters: BTreeSet<String>, fonts: BTreeSet<String> }

fn text_source(old: &Value) -> Value {
    let color = 0xFF00_0000u32 | (old["color"].as_u64().unwrap_or(0xFF_FFFF) as u32 & 0xFF_FFFF);
    let mut new = json!({"text": old["text"].as_str().unwrap_or(""), "font": old.get("font").cloned().unwrap_or(json!({})), "color1": color, "color2": color, "outline": old["outline"].as_bool().unwrap_or(false)});
    if old["read_from_file"] == true {
        new["from_file"] = json!(true);
        new["text_file"] = old["file"].clone();
    }
    new
}

fn source(s: &mut Value, files: &mut Files, r: &mut Report) {
    let kind = s["id"].as_str().unwrap_or("").to_string();
    let name = s["name"].as_str().unwrap_or("").to_string();
    if kind.starts_with("text_gdiplus") {
        s["id"] = json!("text_ft2_source");
        s["versioned_id"] = json!("text_ft2_source_v2");
        if let Some(f) = s["settings"]["font"]["face"].as_str() {
            r.fonts.insert(f.into());
        }
        s["settings"] = text_source(&s["settings"]);
    } else if kind == "wasapi_process_output_capture" {
        r.gone.insert(name.clone());
    } else if let Some((_, new, pick)) = SOURCES.iter().find(|x| x.0 == kind) {
        s["id"] = json!(new);
        s["versioned_id"] = json!(new);
        // game capture: only the game's window, found by itself (patches/obs/0033)
        s["settings"] = if new.starts_with("pulse") { json!({"device_id": "default"}) } else if kind == "game_capture" { json!({"FloppaScreen": "game"}) } else { json!({}) };
        if *pick {
            r.pick.insert(name.clone());
        } else if kind == "game_capture" {
            r.games.insert(name.clone());
        } else if *new == "pipewire-screen-capture-source" {
            r.screens.insert(name.clone());
        }
    }
    if let Some(v) = s.get_mut("settings") {
        files.fix(v);
    }
    for f in s.get_mut("filters").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(v) = f.get_mut("settings") {
            files.fix(v);
        }
        if !FILTERS.contains(&plain_filter(f["id"].as_str().unwrap_or(""))) {
            r.filters.insert(format!("{} on {name}", f["name"].as_str().unwrap_or("")));
        }
    }
}

fn collection(d: &mut Value, files: &mut Files, r: &mut Report) {
    d["sources"].as_array_mut().into_iter().flatten().for_each(|s| source(s, files, r));
    for (k, v) in d.as_object_mut().unwrap_or(&mut Map::new()).iter_mut() {
        if (k.starts_with("DesktopAudioDevice") || k.starts_with("AuxAudioDevice")) && v.is_object() {
            source(v, files, r);
        } else if k == "transitions" {
            files.fix(v);
        }
    }
}

/// Names of encoders, and folders for recordings: "C:\Users\..." can't be written to from here
fn profile_text(text: &str, videos: &str) -> String {
    let mut t = String::with_capacity(text.len());
    for line in text.lines() {
        match line.split_once('=') {
            Some((k, v)) if windows_path(&v.replace("\\\\", "\\")).is_some() => t.push_str(&format!("{k}={videos}")),
            _ => t.push_str(line),
        }
        t.push('\n');
    }
    encoders(&t)
}
fn encoders(t: &str) -> String {
    ENCODERS.iter().fold(t.to_string(), |t, (a, b)| t.replace(a, b))
}

fn size_of(dir: &Path) -> u64 {
    names(dir).iter().map(|p| if p.is_dir() { size_of(p) } else { p.metadata().map(|m| m.len()).unwrap_or(0) }).sum()
}

/// Copies one setup into `config` (.../floppa-studio/obs-studio). It is made next to it and only put in place when it is complete
fn bring_over(s: &Setup, others: &[PathBuf], config: &Path, videos: &str) -> Res<(Report, Files, Option<PathBuf>)> {
    let e = |what: &str| { let what = what.to_string(); move |e: std::io::Error| format!("{what}: {e}") };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let new = config.with_file_name(format!("obs-studio.new-{stamp}"));
    let cleanup = |r: String| { let _ = fs::remove_dir_all(&new); r };
    let made = (|| -> Res<(Report, Files)> {
        fs::create_dir_all(&new).map_err(e("Making the folder failed"))?;
        copy_dir(&s.dir.join("basic"), &new.join("basic")).map_err(e("Copying scenes and profiles failed"))?;
        for p in ["obs-websocket", "floppa-native", "input-overlay"] {
            let from = s.dir.join("plugin_config").join(p);
            if from.is_dir() {
                copy_dir(&from, &new.join("plugin_config").join(p)).map_err(e("Copying plugin settings failed"))?;
            }
        }
        // a drive that can only be read gives files that can only be read
        writable(&new);
        let mut r = Report::default();
        // files end up in the finished folder, so their new names say that already
        let place = config.join("imported-files");
        let mut files = Files { drives: std::iter::once(s.drive.clone()).chain(others.iter().filter(|d| **d != s.drive).cloned()).collect(), into: new.join("imported-files"), done: HashMap::new(), missing: BTreeSet::new(), copied: 0, failed: None };
        let (temporary, finished) = (files.into.display().to_string(), place.display().to_string());
        let save = |p: &Path, v: &Value| -> Res<()> {
            let t = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?.replace(&temporary, &finished);
            fs::write(p, t).map_err(|e| format!("Writing {} failed: {e}", p.display()))
        };
        for p in names(&new.join("basic/scenes")) {
            if p.extension().is_some_and(|x| x == "json") {
                let mut d = read_json(&p).ok_or(format!("{} can't be read", p.display()))?;
                collection(&mut d, &mut files, &mut r);
                save(&p, &d)?;
                r.scenes += 1;
            } else {
                let _ = fs::remove_file(&p); // .bak: of before the change
            }
        }
        for dir in names(&new.join("basic/profiles")).into_iter().filter(|p| p.is_dir()) {
            r.profiles += 1;
            let aitum = dir.join("aitum.json");
            if !s.floppa || aitum.is_file() {
                let mut cfg = read_json(&aitum).unwrap_or(json!({}));
                if s.floppa {
                    r.outputs += cfg["outputs"].as_array().map_or(0, Vec::len);
                } else {
                    // OBS' own stream becomes a row in the Outputs dock, as with the import on Windows
                    r.outputs += adapt_aitum_config(&mut cfg, read_json(&dir.join("service.json")).and_then(|v| builtin_stream_output(&v)));
                    write_json(&aitum, &cfg).map_err(e("Writing the outputs failed"))?;
                }
            }
            for f in names(&dir) {
                match f.extension().and_then(|x| x.to_str()) {
                    Some("ini") => fs::write(&f, profile_text(&read_ini(&f), videos)).map_err(e("Writing a profile failed"))?,
                    Some("json") => {
                        // keys and passwords stay exactly as they are: only the names of encoders change
                        let t = fs::read_to_string(&f).map_err(e("Reading a profile failed"))?;
                        fs::write(&f, encoders(&t)).map_err(e("Writing a profile failed"))?;
                    }
                    _ => {}
                }
            }
        }
        // the sounds and pictures of the stream alerts
        let alerts = new.join("plugin_config/floppa-native/alerts.json");
        if let Some(mut v) = read_json(&alerts) {
            files.fix(&mut v);
            save(&alerts, &v)?;
        }
        if let Some(e) = files.failed.take() {
            return Err(format!("A file could not be copied ({e}). Is the disk full?"));
        }
        let old = read_ini(&s.dir.join("user.ini"));
        let mut user = "[General]\nFirstRun=true\n".to_string();
        for k in ["Profile", "ProfileDir", "SceneCollection", "SceneCollectionFile"] {
            if let Some(v) = ini_get(&old, "Basic", k) {
                user = ini_set(&user, "Basic", k, &v);
            }
        }
        fs::write(new.join("user.ini"), user.replace("\r\n", "\n")).map_err(e("Writing the settings failed"))?;
        writable(&new); // and the pictures that came with the scenes
        Ok((r, files))
    })();
    let (r, files) = made.map_err(cleanup)?;
    // general settings of this PC (window size, language) stay
    let _ = fs::copy(config.join("global.ini"), new.join("global.ini"));
    let mut backup = None;
    if config.exists() {
        let b = config.with_file_name(format!("obs-studio.backup-{stamp}"));
        fs::rename(config, &b).map_err(|x| cleanup(format!("The setup that is here now could not be put aside: {x}")))?;
        backup = Some(b);
    }
    if let Err(x) = fs::rename(&new, config) {
        if let Some(b) = &backup {
            let _ = fs::rename(b, config);
        }
        return Err(cleanup(format!("The new setup could not be put in place: {x}")));
    }
    Ok((r, files, backup))
}

fn writable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(m) = p.metadata() {
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(if m.is_dir() { 0o700 } else { 0o600 }));
        if m.is_dir() {
            names(p).iter().for_each(|c| writable(c));
        }
    }
}

// ---------------------------------------------------------------- Floppa Studio itself

const APP: &str = "/opt/floppa-studio/bin/obs";
fn running() -> Option<u32> {
    names(Path::new("/proc")).into_iter().find_map(|p| {
        let pid = p.file_name()?.to_str()?.parse().ok()?;
        (fs::read_link(p.join("exe")).ok()?.to_string_lossy().trim_end_matches(" (deleted)") == APP).then_some(pid)
    })
}
/// Asks it to close as with Ctrl+C, so it saves its scenes first
fn close_app() -> bool {
    let Some(pid) = running() else { return true };
    say("kill", &["-INT", &pid.to_string()]);
    for _ in 0..240 {
        std::thread::sleep(Duration::from_millis(250));
        if running().is_none() {
            std::thread::sleep(Duration::from_secs(1));
            return true;
        }
    }
    false
}

fn summary(r: &Report, f: &Files, backup: Option<&PathBuf>) -> String {
    let list = |v: &BTreeSet<String>| v.iter().take(12).cloned().collect::<Vec<_>>().join(", ") + if v.len() > 12 { ", ..." } else { "" };
    let mut t = format!("Your setup is here.\n\nScene collections: {}\nProfiles: {}\nStreaming outputs, with their keys: {}\nPictures, sounds and videos: {}", r.scenes, r.profiles, r.outputs, f.copied);
    let mut add = |head: &str, v: &BTreeSet<String>| if !v.is_empty() { t.push_str(&format!("\n\n{head}\n{}", list(v))) };
    add("These show the game that runs, and nothing else:", &r.games);
    add("These show your main screen now. For another one: double-click it, Screen:", &r.screens);
    add("Double-click these once and pick the window or camera again:", &r.pick);
    add("Sound of a single app works differently on Linux. Add these again:", &r.gone);
    add("These filters came from a Windows plugin and do nothing here:", &r.filters);
    add("These fonts are not on this PC, another one is shown:", &r.fonts);
    add("These files were not on the Windows drive any more:", &f.missing);
    if let Some(b) = backup {
        t.push_str(&format!("\n\nWhat you had here before is kept in:\n{}", b.display()));
    }
    t
}

fn has_font(name: &str) -> bool {
    say("fc-list", &["-q", name]).is_some() || say("fc-match", &["-f", "%{family}", name]).is_some_and(|f| f.to_lowercase().contains(&name.to_lowercase()))
}

pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let offer = args.iter().any(|a| a == "--offer");
    let given = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);
    let (own, w) = (own_dir(), Windows::new());
    let (config, asked) = (own.join("obs-studio"), own.join("windows-asked"));
    if offer && (asked.exists() || w.0.is_none()) {
        return 0;
    }
    let d = drives();
    let mut opened = Opened(Vec::new());
    let mut open = d.open.clone();
    let mut found = Vec::new();
    if let Some(dir) = &given {
        let dir = fs::canonicalize(dir).unwrap_or(dir.clone());
        let drive = dir.to_string_lossy().split("/Users/").next().map(PathBuf::from).unwrap_or_default();
        let floppa = !dir.to_string_lossy().contains("AppData/Roaming");
        found.extend(setup_at(dir.clone(), &drive, floppa, ""));
    } else {
        found = open.iter().flat_map(|p| setups_on(p)).collect();
        if found.is_empty() && !d.closed.is_empty() {
            if offer {
                let yes = w.ask("Do you have a Floppa Studio or OBS setup on your Windows drive?\n\nIt can be copied over: scenes, sources, pictures, sounds, alerts and stream keys. The Windows drive is only read, nothing there changes.", "Look for it", "No");
                let _ = fs::create_dir_all(&own).and_then(|_| fs::write(&asked, ""));
                if !yes {
                    return 0;
                }
            }
            for (part, _) in &d.closed {
                open.extend(opened.open(part));
            }
            found = open.iter().flat_map(|p| setups_on(p)).collect();
        }
    }
    let found = sorted(found);
    if found.is_empty() {
        if !offer || !opened.0.is_empty() {
            w.tell(if d.locked > 0 { "No setup was found. A drive is locked with BitLocker: open it in Floppa Files once, type its recovery key, then try again." }
                else if open.is_empty() { "No Windows drive could be opened." } else { "No Floppa Studio or OBS setup was found on the Windows drive." }, true);
        }
        return if offer { 0 } else { 1 };
    }
    let mut pick = 0;
    if given.is_none() {
        let _ = fs::create_dir_all(&own).and_then(|_| fs::write(&asked, ""));
        let here = if config.join("basic/scenes").is_dir() { "\n\nThe scenes you have here now are kept in a backup folder." } else { "" };
        let here = format!("{here}\n\nLater you find this in the menu Tools.");
        if found.len() == 1 {
            if !w.ask(&format!("Found your setup on the Windows drive:\n\n{}\n\nCopy it over? Nothing changes on the Windows drive.{here}", describe(&found[0])), "Copy it over", "Not now") {
                return 0;
            }
        } else {
            match w.choose(&format!("Found {} setups on the Windows drive. Which one do you want here? Nothing changes on the Windows drive.{here}", found.len()), &found.iter().map(describe).collect::<Vec<_>>()) {
                Some(i) => pick = i,
                None => return 0,
            }
        }
    }
    let was_open = running().is_some();
    if !close_app() {
        w.tell("Floppa Studio did not close, so nothing was copied. Close it, then try again.", true);
        return 1;
    }
    let s = &found[pick];
    println!("Copying {} ({} MB of settings)", s.dir.display(), size_of(&s.dir.join("basic")) >> 20);
    let videos = say("xdg-user-dir", &["VIDEOS"]).filter(|v| v.starts_with('/')).unwrap_or_else(|| home().join("Videos").display().to_string());
    let code = match bring_over(s, &open, &config, &videos) {
        Ok((mut r, f, backup)) => {
            r.fonts.retain(|n| !has_font(n));
            let t = summary(&r, &f, backup.as_ref());
            let _ = fs::write(config.join("import-report.txt"), &t);
            w.tell(&t, false);
            0
        }
        Err(e) => {
            w.tell(&format!("The setup was not copied, everything is as before.\n\n{e}"), true);
            1
        }
    };
    drop(opened);
    if was_open {
        let _ = Command::new("floppa-studio").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_drives() {
        let v = json!({"blockdevices": [{"path": "/dev/nvme0n1", "fstype": null, "size": 1000204886016u64, "mountpoints": [null], "children": [
            {"path": "/dev/nvme0n1p3", "fstype": "ntfs", "size": 654000000000u64, "mountpoints": [null]},
            {"path": "/dev/nvme0n1p5", "fstype": "ext4", "size": 344000000000u64, "mountpoints": ["/"]},
            {"path": "/dev/nvme0n1p6", "fstype": "ntfs", "size": 997000000u64, "mountpoints": [null]}]},
            {"path": "/dev/sda1", "fstype": "ntfs", "size": "900000000000", "mountpoints": ["/run/media/k/Games"]}, {"path": "/dev/sdb1", "fstype": "BitLocker", "size": 5, "mountpoints": []}]});
        assert_eq!(drives_in(&v), Drives { open: vec!["/run/media/k/Games".into()], closed: vec![("/dev/nvme0n1p3".into(), 654000000000)], locked: 1 });
    }

    #[test]
    fn paths() {
        assert_eq!(windows_path(r"C:\a\b.png"), Some(('C', r"a\b.png")));
        assert_eq!(windows_path("file:///d:/x.html"), Some(('D', "x.html")));
        for no in ["", "/home/a", "https://a.b/c:/d", "C:", "ab:\\x"] {
            assert_eq!(windows_path(no), None, "{no}");
        }
        assert_eq!((plain_filter("chroma_key_filter_v2"), plain_filter("noise_suppress_filter"), plain_filter("move_value")), ("chroma_key", "noise_suppress", "move_value"));
        assert_eq!(profile_text("[AdvOut]\nRecFilePath=C:\\\\Users\\\\K\\\\Videos\nEncoder=h264_texture_amf\nX=1\n", "/home/k/Videos"), "[AdvOut]\nRecFilePath=/home/k/Videos\nEncoder=ffmpeg_vaapi_tex\nX=1\n");
    }

    fn put(p: PathBuf, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    #[test]
    fn a_whole_move() {
        let base = std::env::temp_dir().join(format!("fsi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (c, d) = (base.join("c"), base.join("d"));
        let fs_dir = c.join("Users/Kian/AppData/Local/Programs/FloppaStudio");
        put(fs_dir.join("FloppaStudio.exe"), "");
        let cfg = fs_dir.join("config/obs-studio");
        let scene = json!({"name": "Main", "sources": [
            {"name": "Game", "id": "game_capture", "versioned_id": "game_capture", "settings": {"window": "x"}},
            {"name": "Logo", "id": "image_source", "settings": {"file": "C:/Users/Kian/pics/LOGO.png"}, "filters": [{"name": "Key", "id": "chroma_key_filter_v2", "settings": {}}, {"name": "Move", "id": "move_value_filter", "settings": {}}]},
            {"name": "Show", "id": "slideshow", "settings": {"files": [{"value": "D:\\Slides"}]}},
            {"name": "Gone", "id": "ffmpeg_source", "settings": {"local_file": "C:/nope.mp4"}},
            {"name": "Text", "id": "text_gdiplus", "settings": {"text": "hi", "color": 255, "font": {"face": "No Such Font"}}}],
            "DesktopAudioDevice1": {"name": "Desktop", "id": "wasapi_output_capture", "settings": {"device_id": "{abc}"}}});
        put(cfg.join("basic/scenes/Main.json"), &format!("\u{feff}{scene}"));
        put(cfg.join("basic/scenes/Main.json.bak"), "{}");
        put(cfg.join("basic/profiles/P/basic.ini"), "[SimpleOutput]\nFilePath=C:\\\\Users\\\\Kian\\\\Videos\n");
        put(cfg.join("basic/profiles/P/aitum.json"), r#"{"outputs":[{"name":"TW","stream_key":"secret"}]}"#);
        put(cfg.join("plugin_config/floppa-native/alerts.json"), r#"{"sound":"C:\\Users\\Kian\\ding.mp3"}"#);
        put(cfg.join("user.ini"), "[Basic]\nProfile=P\nProfileDir=P\nSceneCollection=Main\nSceneCollectionFile=Main\n");
        put(c.join("Users/Kian/Pics/logo.png"), "png");
        put(c.join("Users/Kian/ding.mp3"), "mp3");
        put(d.join("Slides/1.png"), "1");
        put(d.join("Slides/2.png"), "2");
        put(c.join("Users/Kian/AppData/Roaming/obs-studio/basic/scenes/Old.json"), "{}");
        put(c.join("Users/Kian/Desktop/New folder/FloppaStudio.exe"), "");
        let all = sorted(setups_on(&c));
        assert_eq!(all.len(), 2);
        assert!(all[0].floppa && !all[1].floppa && all[0].scenes == ["Main"] && all[0].who == "Kian");

        let here = base.join("home/floppa-studio/obs-studio");
        put(here.join("basic/scenes/Untitled.json"), "{}");
        put(here.join("global.ini"), "[General]\nA=1\n");
        let (r, f, backup) = bring_over(&all[0], &[c.clone(), d.clone()], &here, "/home/k/Videos").unwrap();
        assert!(backup.unwrap().join("basic/scenes/Untitled.json").is_file());
        assert_eq!((r.scenes, r.profiles, r.outputs, f.copied), (1, 1, 1, 4));
        assert_eq!(f.missing.iter().collect::<Vec<_>>(), ["C:/nope.mp4"]);
        assert!(r.games.contains("Game") && r.screens.is_empty() && r.filters.contains("Move on Logo") && r.filters.len() == 1 && r.fonts.contains("No Such Font"));
        let s = read_json(&here.join("basic/scenes/Main.json")).unwrap();
        assert_eq!(s["sources"][0]["id"], "pipewire-screen-capture-source");
        assert_eq!(s["sources"][0]["settings"]["FloppaScreen"], "game");
        let logo = s["sources"][1]["settings"]["file"].as_str().unwrap();
        assert!(logo.starts_with(here.to_str().unwrap()) && Path::new(logo).is_file(), "{logo}");
        assert!(Path::new(s["sources"][2]["settings"]["files"][0]["value"].as_str().unwrap()).join("2.png").is_file());
        assert_eq!(s["sources"][4]["settings"]["color1"], 0xFF0000FFu32);
        assert_eq!(s["DesktopAudioDevice1"]["settings"]["device_id"], "default");
        assert!(fs::read_to_string(here.join("basic/profiles/P/aitum.json")).unwrap().contains("secret"));
        assert!(fs::read_to_string(here.join("basic/profiles/P/basic.ini")).unwrap().contains("FilePath=/home/k/Videos"));
        assert!(Path::new(read_json(&here.join("plugin_config/floppa-native/alerts.json")).unwrap()["sound"].as_str().unwrap()).is_file());
        assert_eq!(ini_get(&read_ini(&here.join("user.ini")), "Basic", "SceneCollection").as_deref(), Some("Main"));
        assert!(here.join("global.ini").is_file() && !here.join("basic/scenes/Main.json.bak").exists());
        assert!(cfg.join("basic/scenes/Main.json.bak").is_file(), "the Windows drive stays as it is");

        // a broken scene file: nothing here changes
        put(cfg.join("basic/scenes/Broken.json"), "{");
        assert!(bring_over(&all[0], &[c.clone()], &here, "/v").is_err());
        assert!(here.join("basic/scenes/Main.json").is_file());
        assert_eq!(names(here.parent().unwrap()).len(), 2, "no half copy is left");
        fs::remove_dir_all(base).ok();
    }
}
