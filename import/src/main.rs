// Floppa Studio: one-time import from OBS Studio with Aitum Stream Suite.
//
// Floppa Studio starts this tool from Tools > "Import from OBS Studio (with Aitum Stream Suite)" after a warning, then
// closes. The tool waits until Floppa Studio is closed, backs up Floppa Studio's scenes and profiles, copies the OBS
// scene collections and profiles over, turns the OBS built-in stream (for example Twitch, with its key) into an
// output in the Outputs dock next to the Aitum outputs (YouTube, Kick, TikTok, ... with their keys), copies the
// obs-websocket and input overlay settings, selects the same profile and scene collection as in OBS, and starts
// Floppa Studio again. OBS itself is only read, never changed. Stream keys are copied file to file and never shown
// or written anywhere else.
//
//   floppa-import --obs <%APPDATA%\obs-studio> --floppa <Floppa Studio\config\obs-studio> [--pid N] [--restart exe]

use serde_json::{json, Map, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "linux")]
mod drive;
mod share;

struct Args {
    obs: PathBuf,
    floppa: PathBuf,
    pid: u32,
    restart: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut obs = None;
    let mut floppa = None;
    let mut pid = 0;
    let mut restart = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--obs" => obs = it.next().map(PathBuf::from),
            "--floppa" => floppa = it.next().map(PathBuf::from),
            "--pid" => pid = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--restart" => restart = it.next().map(PathBuf::from),
            other => return Err(format!("Unknown option {other}")),
        }
    }
    Ok(Args {
        obs: obs.ok_or("--obs is missing")?,
        floppa: floppa.ok_or("--floppa is missing")?,
        pid,
        restart,
    })
}

#[derive(Default)]
struct Report {
    scenes: Vec<String>,
    profiles: Vec<String>,
    outputs: usize,
    extra: Vec<String>,
    backup: PathBuf,
}

fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else {
            fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

fn is_backup_file(p: &Path) -> bool {
    p.extension().map(|x| x == "bak").unwrap_or(false)
}

fn read_json(p: &Path) -> Option<Value> {
    let text = fs::read_to_string(p).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn write_json(p: &Path, v: &Value) -> io::Result<()> {
    let text = serde_json::to_string_pretty(v).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(p, text)
}

/// The OBS built-in stream (service.json) as an output for the Outputs dock, or None when it has no key.
fn builtin_stream_output(service: &Value) -> Option<Value> {
    let settings = service.get("settings")?;
    let key = settings.get("key").and_then(Value::as_str).unwrap_or("");
    if key.is_empty() {
        return None;
    }
    let kind = service.get("type").and_then(Value::as_str).unwrap_or("");
    let name = settings.get("service").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(
        if kind == "rtmp_custom" { "Custom" } else { "Stream" },
    );
    let mut server = settings.get("server").and_then(Value::as_str).unwrap_or("").to_string();
    if name.eq_ignore_ascii_case("twitch") && (server.is_empty() || server == "auto") {
        server = "rtmp://live.twitch.tv/app".into();
    }
    if server.is_empty() {
        return None;
    }
    Some(json!({ "enabled": true, "type": "stream", "name": name, "stream_server": server, "stream_key": key }))
}

fn output_key(o: &Value) -> &str {
    o.get("stream_key").and_then(Value::as_str).unwrap_or("")
}

/// Floppa Studio's Outputs dock: only platform rows, OBS's built-in stream becomes a normal output.
fn adapt_aitum_config(cfg: &mut Value, builtin: Option<Value>) -> usize {
    if !cfg.is_object() {
        *cfg = Value::Object(Map::new());
    }
    let obj = cfg.as_object_mut().unwrap();
    for k in ["main_stream_output_show", "main_record_output_show", "main_backtrack_output_show", "main_virtual_cam_output_show"] {
        obj.insert(k.into(), Value::Bool(false));
    }
    obj.insert("floppa_outputs_v2".into(), Value::Bool(true));
    let outputs = obj.entry("outputs").or_insert_with(|| Value::Array(vec![]));
    if !outputs.is_array() {
        *outputs = Value::Array(vec![]);
    }
    let list = outputs.as_array_mut().unwrap();
    if let Some(b) = builtin {
        let dup = list.iter().any(|o| !output_key(o).is_empty() && output_key(o) == output_key(&b));
        if !dup {
            list.insert(0, b);
        }
    }
    list.len()
}

/// Sets key=value in [section] of an OBS ini file, keeping everything else.
fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut in_sec = false;
    let mut done = false;
    let mut saw_sec = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_sec && !done {
                out.push(format!("{key}={value}"));
                done = true;
            }
            in_sec = &t[1..t.len() - 1] == section;
            saw_sec |= in_sec;
        } else if in_sec && !done && t.split_once('=').map(|(k, _)| k.trim() == key).unwrap_or(false) {
            out.push(format!("{key}={value}"));
            done = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if !saw_sec {
            out.push(String::new());
            out.push(format!("[{section}]"));
        }
        out.push(format!("{key}={value}"));
    }
    let mut s = out.join("\r\n");
    s.push_str("\r\n");
    s
}

fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut in_sec = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_sec = &t[1..t.len() - 1] == section;
        } else if in_sec {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

fn read_ini(p: &Path) -> String {
    fs::read_to_string(p).map(|s| s.trim_start_matches('\u{feff}').to_string()).unwrap_or_default()
}

fn import(a: &Args) -> Result<Report, String> {
    let obs_basic = a.obs.join("basic");
    let profiles_dir = obs_basic.join("profiles");
    let scenes_dir = obs_basic.join("scenes");
    if !profiles_dir.is_dir() || !scenes_dir.is_dir() {
        return Err(format!("No OBS Studio settings were found in {}.", a.obs.display()));
    }
    let profiles: Vec<PathBuf> = fs::read_dir(&profiles_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    if !profiles.iter().any(|p| p.join("aitum.json").is_file()) {
        return Err("This OBS Studio has no Aitum Stream Suite settings. The import is only for OBS Studio with Aitum Stream Suite; nothing was changed.".into());
    }

    let mut r = Report::default();
    let fbasic = a.floppa.join("basic");
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    r.backup = a.floppa.join(format!("backup-before-import-{stamp}"));
    if fbasic.is_dir() {
        copy_dir(&fbasic, &r.backup.join("basic")).map_err(|e| format!("Backup failed: {e}"))?;
    }
    let fuser = a.floppa.join("user.ini");
    if fuser.is_file() {
        fs::create_dir_all(&r.backup).ok();
        fs::copy(&fuser, r.backup.join("user.ini")).map_err(|e| format!("Backup failed: {e}"))?;
    }

    // scene collections
    let fscenes = fbasic.join("scenes");
    fs::create_dir_all(&fscenes).map_err(|e| e.to_string())?;
    for e in fs::read_dir(&scenes_dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().map(|x| x == "json").unwrap_or(false) && !is_backup_file(&p) {
            fs::copy(&p, fscenes.join(e.file_name())).map_err(|e| format!("Copying a scene collection failed: {e}"))?;
            r.scenes.push(p.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        }
    }

    // profiles: everything, then the outputs dock adapted
    for p in &profiles {
        let name = p.file_name().unwrap_or_default().to_owned();
        let dst = fbasic.join("profiles").join(&name);
        fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
        for e in fs::read_dir(p).map_err(|e| e.to_string())?.flatten() {
            let f = e.path();
            if f.is_file() && !is_backup_file(&f) {
                fs::copy(&f, dst.join(e.file_name())).map_err(|e| format!("Copying a profile failed: {e}"))?;
            }
        }
        let builtin = read_json(&p.join("service.json")).and_then(|s| builtin_stream_output(&s));
        let mut cfg = read_json(&p.join("aitum.json")).unwrap_or(Value::Null);
        r.outputs += adapt_aitum_config(&mut cfg, builtin);
        write_json(&dst.join("aitum.json"), &cfg).map_err(|e| format!("Writing the outputs failed: {e}"))?;
        r.profiles.push(name.to_string_lossy().into_owned());
    }

    // plugin settings that matter in Floppa Studio
    for (dir, what) in [("obs-websocket", "obs-websocket (remote control, used by Floppa StreamChat)"), ("input-overlay", "input overlay")] {
        let src = a.obs.join("plugin_config").join(dir);
        if src.is_dir() {
            copy_dir(&src, &a.floppa.join("plugin_config").join(dir)).map_err(|e| e.to_string())?;
            r.extra.push(what.into());
        }
    }

    // same profile and scene collection as OBS had open
    let ouser = read_ini(&a.obs.join("user.ini"));
    let mut fu = read_ini(&fuser);
    for key in ["Profile", "ProfileDir", "SceneCollection", "SceneCollectionFile"] {
        if let Some(v) = ini_get(&ouser, "Basic", key) {
            fu = ini_set(&fu, "Basic", key, &v);
        }
    }
    fs::write(&fuser, fu).map_err(|e| format!("Writing user.ini failed: {e}"))?;
    Ok(r)
}

#[cfg(windows)]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK};

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }
    pub fn message(text: &str, error: bool) {
        let (t, c) = (wide(text), wide("Floppa Studio import"));
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION }) };
    }
    /// true when Floppa Studio closed (or was not running) within 60 seconds
    pub fn wait_pid(pid: u32) -> bool {
        if pid == 0 {
            return true;
        }
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return true; // already gone
            }
            let r = WaitForSingleObject(h, 60_000);
            CloseHandle(h);
            r == WAIT_OBJECT_0
        }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn message(text: &str, error: bool) {
        #[cfg(target_os = "linux")]
        crate::drive::tell(text, error);
        #[cfg(not(target_os = "linux"))]
        println!("{text}{}", if error { "" } else { " " });
    }
    /// true when Floppa Studio closed (or was not running) within 60 seconds
    pub fn wait_pid(pid: u32) -> bool {
        let there = || pid != 0 && std::path::Path::new(&format!("/proc/{pid}")).exists();
        for _ in 0..240 {
            if !there() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        false
    }
}

/// "--share" and "--use" (share.rs), the same on Windows and Linux
fn shared() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let floppa = after("--floppa");
    if let (Some(to), Some(floppa)) = (after("--share"), &floppa) {
        // Floppa Studio shows what this says
        return Some(match share::share(&to, floppa) {
            Ok(t) => { println!("{t}"); 0 }
            Err(e) => { println!("{e}"); 1 }
        });
    }
    let (Some(file), Some(floppa)) = (after("--use"), &floppa) else { return None };
    let pid = after("--pid").and_then(|p| p.to_str()?.parse().ok()).unwrap_or(0);
    if !win::wait_pid(pid) {
        win::message("Floppa Studio didn't close (for example because closing was cancelled), so nothing was changed.", true);
        return Some(1);
    }
    std::thread::sleep(Duration::from_millis(if pid == 0 { 0 } else { 2000 }));
    let done = share::take(&file, floppa);
    match &done {
        Ok(u) => win::message(&u.text, false),
        Err(e) => win::message(&format!("The setup could not be used. Everything is as before.\n\n{e}"), true),
    }
    if let Some(exe) = after("--restart") {
        let _ = std::process::Command::new(&exe).current_dir(exe.parent().filter(|p| p.is_dir()).unwrap_or(Path::new("."))).spawn();
    }
    Some(if done.is_ok() { 0 } else { 1 })
}

fn main() {
    if let Some(code) = shared() {
        std::process::exit(code);
    }
    // Linux: the setup comes from a Windows drive (drive.rs). With --obs it works as on Windows (used by nobody but the tests)
    #[cfg(target_os = "linux")]
    if !std::env::args().any(|a| a == "--obs") {
        std::process::exit(drive::main());
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            win::message(&e, true);
            std::process::exit(2);
        }
    };
    if !win::wait_pid(args.pid) {
        win::message("Floppa Studio didn't close (for example because closing was cancelled), so nothing was imported. Start the import again from the Tools menu.", true);
        std::process::exit(1);
    }
    std::thread::sleep(Duration::from_secs(2)); // the browser engine's helpers close a moment after the window
    let ok = match import(&args) {
        Ok(r) => {
            let mut t = format!(
                "Imported from OBS Studio:\n\n{} scene collection(s): {}\n{} profile(s): {}\n{} output(s) in the Outputs dock, with their stream keys",
                r.scenes.len(), r.scenes.join(", "), r.profiles.len(), r.profiles.join(", "), r.outputs
            );
            if !r.extra.is_empty() {
                t.push_str(&format!("\nSettings of: {}", r.extra.join(", ")));
            }
            t.push_str(&format!(
                "\n\nSources from plugins Floppa Studio doesn't have show up as missing. Your earlier Floppa Studio scenes and profiles are in:\n{}\n\nFloppa Studio starts now.",
                r.backup.display()
            ));
            win::message(&t, false);
            true
        }
        Err(e) => {
            win::message(&format!("The import did not finish: {e}"), true);
            false
        }
    };
    if let Some(exe) = &args.restart {
        let _ = std::process::Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn();
    }
    std::process::exit(if ok { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twitch_builtin_becomes_output() {
        let svc = json!({"type":"rtmp_common","settings":{"service":"Twitch","server":"auto","key":"k1"}});
        let o = builtin_stream_output(&svc).unwrap();
        assert_eq!(o["name"], "Twitch");
        assert_eq!(o["stream_server"], "rtmp://live.twitch.tv/app");
        let mut cfg = json!({"main_stream_output_show":true,"outputs":[{"name":"YT","stream_key":"y"}]});
        assert_eq!(adapt_aitum_config(&mut cfg, Some(o.clone())), 2);
        assert_eq!(cfg["outputs"][0]["name"], "Twitch");
        assert_eq!(cfg["main_stream_output_show"], false);
        // same key twice is not added again
        assert_eq!(adapt_aitum_config(&mut cfg, Some(o)), 2);
    }

    #[test]
    fn no_key_no_output() {
        let svc = json!({"type":"rtmp_common","settings":{"service":"Twitch","server":"auto","key":""}});
        assert!(builtin_stream_output(&svc).is_none());
    }

    #[test]
    fn ini_roundtrip() {
        let t = "[General]\nA=1\n\n[Basic]\nProfile=Untitled\nOther=x\n";
        let t2 = ini_set(t, "Basic", "Profile", "MAIN");
        assert_eq!(ini_get(&t2, "Basic", "Profile").as_deref(), Some("MAIN"));
        assert_eq!(ini_get(&t2, "Basic", "Other").as_deref(), Some("x"));
        let t3 = ini_set(&t2, "Basic", "SceneCollection", "Untitled");
        assert_eq!(ini_get(&t3, "Basic", "SceneCollection").as_deref(), Some("Untitled"));
        let t4 = ini_set("", "Basic", "Profile", "MAIN");
        assert_eq!(ini_get(&t4, "Basic", "Profile").as_deref(), Some("MAIN"));
    }

    #[test]
    fn full_import_on_a_copy() {
        let base = std::env::temp_dir().join(format!("fi-test-{}", std::process::id()));
        let obs = base.join("obs");
        let fl = base.join("floppa");
        fs::create_dir_all(obs.join("basic/profiles/MAIN")).unwrap();
        fs::create_dir_all(obs.join("basic/scenes")).unwrap();
        fs::create_dir_all(obs.join("plugin_config/obs-websocket")).unwrap();
        fs::write(obs.join("basic/scenes/Untitled.json"), "{\"name\":\"Untitled\"}").unwrap();
        fs::write(obs.join("basic/scenes/Untitled.json.bak"), "{}").unwrap();
        fs::write(obs.join("basic/profiles/MAIN/basic.ini"), "[General]\nName=MAIN\n").unwrap();
        fs::write(obs.join("basic/profiles/MAIN/service.json"), r#"{"type":"rtmp_common","settings":{"service":"Twitch","server":"rtmp://euc10.contribute.live-video.net/app","key":"tw"}}"#).unwrap();
        fs::write(obs.join("basic/profiles/MAIN/aitum.json"), r#"{"main_stream_output_show":true,"outputs":[{"name":"YT","stream_server":"rtmps://a.rtmps.youtube.com:443/live2","stream_key":"yt"}]}"#).unwrap();
        fs::write(obs.join("plugin_config/obs-websocket/config.json"), "{}").unwrap();
        fs::write(obs.join("user.ini"), "[Basic]\nProfile=MAIN\nProfileDir=MAIN\nSceneCollection=Untitled\nSceneCollectionFile=Untitled\n").unwrap();
        fs::create_dir_all(fl.join("basic/scenes")).unwrap();
        fs::write(fl.join("basic/scenes/Gaming.json"), "{}").unwrap();
        fs::write(fl.join("user.ini"), "[Basic]\nProfile=Untitled\n").unwrap();
        let r = import(&Args { obs: obs.clone(), floppa: fl.clone(), pid: 0, restart: None }).unwrap();
        assert_eq!(r.scenes, vec!["Untitled".to_string()]);
        assert!(fl.join("basic/scenes/Untitled.json").is_file());
        assert!(!fl.join("basic/scenes/Untitled.json.bak").exists());
        assert!(r.backup.join("basic/scenes/Gaming.json").is_file());
        let cfg = read_json(&fl.join("basic/profiles/MAIN/aitum.json")).unwrap();
        assert_eq!(cfg["outputs"][0]["name"], "Twitch");
        assert_eq!(cfg["outputs"][0]["stream_key"], "tw");
        assert_eq!(cfg["outputs"][1]["name"], "YT");
        assert!(fl.join("plugin_config/obs-websocket/config.json").is_file());
        assert_eq!(ini_get(&read_ini(&fl.join("user.ini")), "Basic", "Profile").as_deref(), Some("MAIN"));
        fs::remove_dir_all(base).ok();
    }

    #[test]
    fn refuses_without_aitum() {
        let base = std::env::temp_dir().join(format!("fi-test2-{}", std::process::id()));
        fs::create_dir_all(base.join("obs/basic/profiles/MAIN")).unwrap();
        fs::create_dir_all(base.join("obs/basic/scenes")).unwrap();
        let e = import(&Args { obs: base.join("obs"), floppa: base.join("fl"), pid: 0, restart: None });
        assert!(e.is_err());
        assert!(!base.join("fl").exists());
        fs::remove_dir_all(base).ok();
    }
}
