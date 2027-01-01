//! What plays on this PC right now, as the players themselves tell the system: MPRIS on Linux, the media list behind the
//! volume pop-up on Windows. One thread for all music sources, and only while there is one. Nothing goes over the network:
//! a cover that is only on the internet is taken from FloppaOS's player if that has it already, else it stays empty.
//! Everything in here comes from other programs, web pages too, so texts are cut and cleaned and pictures have limits.
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

#[derive(Clone, Debug)]
pub struct Song {
    /// the player's name, "Spotify" or "Firefox"
    pub app: String,
    /// "youtube.com", when the browser says it
    pub site: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// seconds, at the moment `at`
    pub pos: f64,
    pub len: f64,
    pub rate: f64,
    pub at: Instant,
    pub cover: Option<Arc<Pixmap>>,
}
impl Song {
    pub fn now(&self, t: Instant) -> f64 {
        let p = self.pos + if self.playing { t.saturating_duration_since(self.at).as_secs_f64() * self.rate } else { 0.0 };
        if self.len > 0.0 { p.min(self.len) } else { p }
    }
    pub fn same(&self, o: &Song) -> bool { self.title == o.title && self.artist == o.artist && self.app == o.app }
    fn cover_id(&self) -> usize { self.cover.as_ref().map_or(0, |c| Arc::as_ptr(c) as usize) }
}

#[derive(Default)]
pub struct Watch { songs: Mutex<Vec<Song>>, pub news: AtomicU64 }
impl Watch {
    pub fn songs(&self) -> Vec<Song> { self.songs.lock().map(|s| s.clone()).unwrap_or_default() }
    fn put(&self, mut new: Vec<Song>) {
        // a browser that is there twice (KDE's extension speaks for it too): the one that knows the site stays
        let known: Vec<String> = new.iter().filter(|s| !s.site.is_empty()).map(|s| s.title.clone()).collect();
        new.retain(|s| !s.site.is_empty() || !browser(&s.app) || !known.contains(&s.title));
        let Ok(mut old) = self.songs.lock() else { return };
        let equal = old.len() == new.len() && old.iter().zip(&new).all(|(a, b)| {
            a.same(b) && a.site == b.site && a.playing == b.playing && a.len == b.len && a.cover_id() == b.cover_id() && (a.now(b.at) - b.pos).abs() < 1.5
        });
        if !equal {
            *old = new;
            self.news.fetch_add(1, Ordering::Release);
        }
    }
}

/// The one watcher; its thread ends by itself after the last source is gone
pub fn watch() -> Arc<Watch> {
    static ONE: Mutex<Weak<Watch>> = Mutex::new(Weak::new());
    let mut one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(w) = one.upgrade() { return w }
    let w = Arc::new(Watch::default());
    *one = Arc::downgrade(&w);
    let weak = Arc::downgrade(&w);
    let _ = std::thread::Builder::new().name("floppa-music".into()).spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| system::run(&weak)));
    });
    w
}

// ---------------------------------------------------------------------------------------------------------------
// what is ignored

/// One line, not too long, nothing that turns the text around or cannot be seen
pub fn clean(t: &str) -> String {
    let bad = |c: char| c.is_control() || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2028}'..='\u{2029}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let one: String = t.chars().take(1000).map(|c| if bad(c) { ' ' } else { c }).collect();
    one.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect::<String>().trim_end().into()
}
pub fn browser(app: &str) -> bool {
    let a = app.to_lowercase();
    ["chrom", "firefox", "edge", "brave", "opera", "vivaldi", "browser", "librewolf", "zen"].iter().any(|b| a.contains(b))
}
/// "https://www.youtube.com/watch?v=1" -> "youtube.com"
pub fn host(url: &str) -> String {
    let u = url.trim().to_lowercase();
    let u = u.split_once("://").map_or(u.as_str(), |x| x.1);
    let h = u.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("");
    h.strip_prefix("www.").unwrap_or(h).to_string()
}
/// What is written in a list field: separated by commas or lines
pub fn list(t: &str) -> Vec<String> { t.split([',', ';', '\n']).map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).take(200).collect() }

/// Is this entry ("youtube.com", "twitch", "VLC") where the song comes from?
pub fn from(s: &Song, entry: &str) -> bool {
    let e = host(entry);
    if e.is_empty() { return false }
    // YouTube Music is for music: it has to be named itself
    if s.site == "music.youtube.com" && (e == "youtube.com" || e == "youtube") { return false }
    if s.site == e || s.site.ends_with(&format!(".{e}")) || s.app.to_lowercase().contains(&e) { return true }
    let word = e.split('.').next().unwrap_or("");
    if !s.site.is_empty() { return !e.contains('.') && s.site.split('.').any(|p| p == word) }
    // many browsers don't say the site, but pages like Twitch write their name at the end of the title
    browser(&s.app) && word.len() > 2 && s.title.to_lowercase().ends_with(&format!(" {word}"))
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Rules { pub ignore: Vec<String>, pub only: Vec<String>, pub words: Vec<String> }
impl Rules {
    pub fn allows(&self, s: &Song) -> bool {
        let text = format!("{} {}", s.title, s.artist).to_lowercase();
        !s.title.is_empty() && (self.only.is_empty() || self.only.iter().any(|e| from(s, e)))
            && !self.ignore.iter().any(|e| from(s, e)) && !self.words.iter().any(|w| text.contains(w))
    }
    /// The one that plays stays; paused it stays too, until another one plays
    pub fn pick(&self, songs: &[Song], before: Option<&Song>) -> Option<Song> {
        let ok: Vec<&Song> = songs.iter().filter(|s| self.allows(s)).collect();
        let old = before.and_then(|b| ok.iter().find(|s| s.app == b.app && s.same(b)).or(ok.iter().find(|s| s.app == b.app)));
        old.filter(|s| s.playing).or(ok.iter().find(|s| s.playing)).or(old).or(ok.first()).map(|s| (*s).clone())
    }
}

/// Browsers write the site as the artist when the page says nothing itself
fn finish(mut s: Song) -> Song {
    if s.site.is_empty() && browser(&s.app) && s.artist.contains('.') && !s.artist.contains(' ') && s.artist == s.artist.to_lowercase() {
        s.site = host(&s.artist);
        s.artist.clear();
    }
    // YouTube's own channels for music: "Artist - Topic"
    if let Some(a) = s.artist.strip_suffix(" - Topic") { s.artist = a.to_string() }
    s
}

// ---------------------------------------------------------------------------------------------------------------
// covers

const SIDE: u32 = 512;
/// A square picture out of the middle, at most 512 pixels
pub fn cover(bytes: &[u8]) -> Option<Pixmap> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut l = image::Limits::default();
    (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(8192), Some(8192), Some(160 << 20));
    r.limits(l);
    let p = r.decode().ok()?;
    let s = p.width().min(p.height());
    if s < 32 { return None } // a page's small sign is no cover
    let p = p.crop_imm((p.width() - s) / 2, (p.height() - s) / 2, s, s);
    let p = if s > SIDE { p.thumbnail_exact(SIDE, SIDE) } else { p }.into_rgba8();
    let (w, h) = p.dimensions();
    let mut d = p.into_raw();
    for c in d.chunks_exact_mut(4) {
        let a = c[3] as u32;
        for v in &mut c[..3] { *v = ((*v as u32 * a + 127) / 255) as u8 }
    }
    Pixmap::from_vec(d, tiny_skia::IntSize::from_wh(w, h)?)
}

/// The last few covers, so the same song doesn't get opened again and again
#[derive(Default)]
struct Covers(Vec<(u64, Option<Arc<Pixmap>>)>);
impl Covers {
    fn get(&mut self, key: u64, load: impl FnOnce() -> Option<Pixmap>) -> Option<Arc<Pixmap>> {
        if let Some(c) = self.0.iter().find(|c| c.0 == key) { return c.1.clone() }
        let c = load().map(Arc::new);
        if self.0.len() >= 6 { self.0.remove(0); }
        self.0.push((key, c.clone()));
        c
    }
}
fn key(h: impl Hash) -> u64 { let mut d = DefaultHasher::new(); h.hash(&mut d); d.finish() }

// ---------------------------------------------------------------------------------------------------------------

#[cfg(not(windows))]
mod system {
    use super::*;
    use dbus::arg::{ArgType, RefArg, Variant};
    use dbus::blocking::Connection;
    use std::collections::HashMap;
    use std::io::Read;

    type Props = HashMap<String, Variant<Box<dyn RefArg>>>;
    const MPRIS: &str = "org.mpris.MediaPlayer2.";
    const MOST: u64 = 12 << 20;

    fn peel(mut v: &dyn RefArg) -> Option<&dyn RefArg> {
        for _ in 0..4 {
            if v.arg_type() != ArgType::Variant { return Some(v) }
            v = v.as_iter()?.next()?;
        }
        None
    }
    fn at<'a>(m: &'a dyn RefArg, k: &str) -> Option<&'a dyn RefArg> {
        let mut i = peel(m)?.as_iter()?;
        while let (Some(a), Some(b)) = (i.next(), i.next()) { if a.as_str() == Some(k) { return peel(b) } }
        None
    }
    /// One word or many: some players send the artist as a plain word
    fn text(v: Option<&dyn RefArg>) -> String {
        let Some(v) = v else { return String::new() };
        if let Some(t) = v.as_str() { return t.into() }
        v.as_iter().map(|i| i.filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
    }
    fn num(v: Option<&dyn RefArg>) -> f64 { v.and_then(|v| v.as_f64().or(v.as_i64().map(|n| n as f64)).or(v.as_u64().map(|n| n as f64))).filter(|n| n.is_finite()).unwrap_or(0.0) }

    /// "%20" and the like
    pub fn plain(t: &str) -> Vec<u8> {
        let (b, mut out, mut i) = (t.as_bytes(), vec![], 0);
        let hex = |n: usize| b.get(n).and_then(|c| (*c as char).to_digit(16));
        while i < b.len() {
            if let (b'%', Some(h), Some(l)) = (b[i], hex(i + 1), hex(i + 2)) { out.push((h * 16 + l) as u8); i += 3 } else { out.push(b[i]); i += 1 }
        }
        out
    }
    pub fn base64(t: &[u8]) -> Option<Vec<u8>> {
        let (mut out, mut have, mut bits) = (vec![], 0u32, 0);
        for c in t.iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') {
            let n = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None };
            have = have << 6 | n as u32;
            bits += 6;
            if bits >= 8 { bits -= 8; out.push((have >> bits) as u8) }
        }
        Some(out)
    }
    fn file(path: &std::path::Path) -> Option<Vec<u8>> {
        use std::os::unix::fs::OpenOptionsExt;
        // a pipe or a device would never end
        let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
        let m = f.metadata().ok()?;
        if !m.is_file() || m.len() > MOST { return None }
        let mut b = vec![];
        f.take(MOST).read_to_end(&mut b).ok()?;
        Some(b)
    }
    fn local(url: &str) -> Option<std::path::PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        let p = if url.starts_with('/') { url.as_bytes().to_vec() } else { plain(url.strip_prefix("file://")?) };
        Some(std::ffi::OsString::from_vec(p).into())
    }
    fn load(url: &str) -> Option<Pixmap> {
        if let Some(p) = local(url) { return cover(&file(&p)?) }
        if let Some(d) = url.strip_prefix("data:image/") {
            let (kind, d) = d.split_once(',')?;
            return kind.ends_with(";base64").then(|| base64(&plain(d))).flatten().and_then(|b| cover(&b));
        }
        // on the internet: FloppaOS's player keeps its small covers in memory under this name (floppaos-player, cover.rs)
        let k = url.bytes().chain([0]).fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("floppaos-player");
        let f = std::fs::read_dir(dir).ok()?.flatten().find(|f| f.file_name().to_string_lossy().starts_with(&format!("{k:016x}-")))?;
        cover(&file(&f.path())?)
    }

    fn ask(c: &Connection, covers: &mut Covers) -> Option<Vec<Song>> {
        let wait = Duration::from_millis(700);
        let (names,): (Vec<String>,) = c.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", wait).method_call("org.freedesktop.DBus", "ListNames", ()).ok()?;
        let mut all = vec![];
        for n in names.iter().filter(|n| n.starts_with(MPRIS) && !n.ends_with(".playerctld")).take(24) {
            let p = c.with_proxy(n.as_str(), "/org/mpris/MediaPlayer2", wait);
            let get = |i: &str| p.method_call("org.freedesktop.DBus.Properties", "GetAll", (i,)).map(|r: (Props,)| r.0).unwrap_or_default();
            let props = get("org.mpris.MediaPlayer2.Player");
            let at_ = Instant::now();
            let one = |k: &str| props.get(k).and_then(|v| peel(&v.0));
            let status = text(one("PlaybackStatus"));
            if status != "Playing" && status != "Paused" { continue }
            let (ident,) = p.method_call("org.freedesktop.DBus.Properties", "Get", ("org.mpris.MediaPlayer2", "Identity")).unwrap_or((Variant(String::new()),));
            let meta = |k: &str| one("Metadata").and_then(|m| at(m, k));
            let url = text(meta("xesam:url"));
            let mut title = clean(&text(meta("xesam:title")));
            if title.is_empty() && url.starts_with("file://") {
                title = clean(&String::from_utf8_lossy(&plain(url.rsplit('/').next().unwrap_or(""))));
            }
            let art = text(meta("mpris:artUrl"));
            let playing = status == "Playing";
            let rate = num(one("Rate"));
            // some players write every cover into the same file: its time counts too
            let changed = local(&art).and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
            let id = key((&art, changed));
            let pic = if art.is_empty() { None } else { covers.get(id, || load(&art)) };
            // FloppaOS's player may have it a moment later
            if pic.is_none() && art.starts_with("http") { covers.0.retain(|c| c.0 != id) }
            all.push(finish(Song {
                app: if ident.0.is_empty() { clean(n[MPRIS.len()..].split('.').next().unwrap_or("")) } else { clean(&ident.0) },
                site: if url.starts_with("http") { host(&url) } else { String::new() },
                title, artist: clean(&text(meta("xesam:artist"))), playing,
                pos: num(one("Position")).max(0.0) / 1e6, len: num(meta("mpris:length")).clamp(0.0, 3.6e12) / 1e6,
                rate: if rate > 0.0 { rate.min(16.0) } else { 1.0 }, at: at_, cover: pic,
            }));
        }
        Some(all)
    }

    pub fn run(to: &Weak<Watch>) {
        let mut covers = Covers::default();
        while to.strong_count() > 0 {
            if let Ok(c) = Connection::new_session() {
                // the players say by themselves when something changes; asking every 5 seconds is only for those who forget it
                let _ = c.add_match_no_cb("type='signal',path='/org/mpris/MediaPlayer2'");
                let _ = c.add_match_no_cb("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'");
                'on: while let Some(songs) = ask(&c, &mut covers) {
                    let Some(w) = to.upgrade() else { return };
                    w.put(songs);
                    drop(w);
                    let mut woken = false;
                    for _ in 0..5 {
                        match c.process(Duration::from_secs(1)) { Ok(true) => { woken = true; break } Ok(false) => {} Err(_) => break 'on }
                        if to.strong_count() == 0 { return }
                    }
                    // several changes come at once
                    if woken { std::thread::sleep(Duration::from_millis(120)) }
                    while let Ok(true) = c.process(Duration::ZERO) {}
                }
            }
            for _ in 0..5 { if to.strong_count() == 0 { return } std::thread::sleep(Duration::from_secs(1)) }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn addresses() {
            assert_eq!(plain("a%20b%zz%4"), b"a b%zz%4");
            assert_eq!(base64(b"SGk h\nIQ==").as_deref(), Some(&b"Hi!!"[..]));
            assert!(base64(b"a*").is_none() && file(std::path::Path::new("/dev/zero")).is_none());
            assert!(load("https://example.com/none.jpg").is_none() && load("data:text/html,x").is_none());
        }
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows::Media::Control::*;
    use windows::Storage::Streams::DataReader;

    /// "Spotify.exe", "Chrome", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" -> a name
    pub fn app(id: &str) -> String {
        if id.starts_with("308046B0AF4A39CB") { return "Firefox".into() }
        let n = id.rsplit(['!', '\\', '/']).next().unwrap_or(id);
        let n = n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n);
        let n = if n.eq_ignore_ascii_case("msedge") { "Edge" } else { n };
        let n = if n == "App" { id.split(['_', '!']).next().unwrap_or(n) } else { n };
        clean(n)
    }
    fn picture(m: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> windows::core::Result<Vec<u8>> {
        let s = m.Thumbnail()?.OpenReadAsync()?.join()?;
        let n = s.Size()?.min(12 << 20) as u32;
        let r = DataReader::CreateDataReader(&s)?;
        let n = r.LoadAsync(n)?.join()?;
        let mut b = vec![0u8; n as usize];
        r.ReadBytes(&mut b)?;
        Ok(b)
    }
    fn one(s: &GlobalSystemMediaTransportControlsSession, covers: &mut Covers) -> windows::core::Result<Option<Song>> {
        type Is = GlobalSystemMediaTransportControlsSessionPlaybackStatus;
        let info = s.GetPlaybackInfo()?;
        let playing = match info.PlaybackStatus()? { Is::Playing => true, Is::Paused => false, _ => return Ok(None) };
        let m = s.TryGetMediaPropertiesAsync()?.join()?;
        let app = app(&s.SourceAppUserModelId()?.to_string_lossy());
        let (title, artist) = (clean(&m.Title()?.to_string_lossy()), clean(&m.Artist()?.to_string_lossy()));
        let rate = info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| r.is_finite() && *r > 0.0).unwrap_or(1.0).min(16.0);
        let (mut pos, mut len) = (0.0, 0.0);
        if let Ok(t) = s.GetTimelineProperties() {
            let secs = |d: i64| d as f64 / 1e7;
            pos = secs(t.Position()?.duration).max(0.0);
            len = secs(t.EndTime()?.duration).clamp(0.0, 3.6e6);
            // the position is from the moment the player last said it (100 ns since 1601)
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let old = now - (secs(t.LastUpdatedTime()?.universal_time) - 11_644_473_600.0);
            if playing && (0.0..86_400.0).contains(&old) { pos += old * rate }
        }
        // the cover comes a moment after the title, so an empty one isn't kept
        let id = key((&app, &title, &artist));
        let pic = covers.get(id, || picture(&m).ok().and_then(|b| cover(&b)));
        if pic.is_none() { covers.0.retain(|c| c.0 != id) }
        Ok(Some(finish(Song { app, site: String::new(), title, artist, playing, pos, len, rate, at: Instant::now(), cover: pic })))
    }
    pub fn run(to: &Weak<Watch>) {
        let mut covers = Covers::default();
        while to.strong_count() > 0 {
            if let Ok(all) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|r| r.join()) {
                while let Ok(list) = all.GetSessions() {
                    let n = list.Size().unwrap_or(0).min(24);
                    let songs = (0..n).filter_map(|i| one(&list.GetAt(i).ok()?, &mut covers).ok().flatten()).collect();
                    let Some(w) = to.upgrade() else { return };
                    w.put(songs);
                    drop(w);
                    std::thread::sleep(Duration::from_millis(700));
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn song(app: &str, site: &str, title: &str, artist: &str, playing: bool) -> Song {
        Song { app: app.into(), site: site.into(), title: title.into(), artist: artist.into(), playing, pos: 10.0, len: 200.0, rate: 1.0, at: Instant::now(), cover: None }
    }
    #[test]
    fn sites_and_apps() {
        let yt = song("Floppa Browser", "youtube.com", "Video", "Channel", true);
        let ytm = song("Firefox", "music.youtube.com", "Song", "A", true);
        let tw = song("Chromium", "", "somebody - Twitch", "", true);
        for e in ["youtube.com", "https://www.YouTube.com/watch?v=1", "youtube", "floppa browser"] { assert!(from(&yt, e), "{e}") }
        assert!(!from(&yt, "tube.com") && !from(&yt, "twitch.tv") && !from(&yt, ""));
        assert!(!from(&ytm, "youtube.com") && from(&ytm, "music.youtube.com") && from(&ytm, "firefox"));
        assert!(from(&tw, "twitch.tv") && from(&tw, "twitch") && !from(&song("Spotify", "", "Live on Twitch", "", true), "twitch.tv"));
        assert_eq!(finish(song("Chromium", "", "Video", "www.twitch.tv", true)).site, "twitch.tv");
        assert_eq!(finish(song("Spotify", "", "x", "will.i.am", true)).artist, "will.i.am");
        assert_eq!(finish(song("Edge", "", "x", "Band - Topic", true)).artist, "Band");
    }
    #[test]
    fn which_one() {
        let s = [song("Chromium", "twitch.tv", "Stream", "", true), song("Spotify", "", "Song", "A", true), song("VLC", "", "Film", "", false)];
        let r = |i: &str, o: &str, w: &str| Rules { ignore: list(i), only: list(o), words: list(w) };
        let name = |r: &Rules, b: Option<&Song>| r.pick(&s, b).map(|s| s.app).unwrap_or_default();
        assert_eq!(name(&r("", "", ""), None), "Chromium");
        assert_eq!(name(&r("", "", ""), Some(&s[1])), "Spotify"); // it plays already: no jumping
        assert_eq!(name(&r("twitch.tv", "", ""), None), "Spotify");
        assert_eq!(name(&r("", "VLC", ""), None), "VLC");
        assert_eq!(name(&r("twitch.tv, vlc", "", "SONG"), None), "");
    }
    #[test]
    fn words_from_outside() {
        assert_eq!(clean("  a\n\tb\u{202e}c \u{0}"), "a b c");
        assert_eq!(clean(&"x".repeat(5000)).len(), 200);
        assert!(cover(b"<svg onload=x>").is_none() && cover(b"").is_none());
    }
    #[test]
    fn no_news_without_a_change() {
        let w = Watch::default();
        let a = song("Spotify", "", "Song", "A", true);
        w.put(vec![a.clone()]);
        let mut later = a.clone();
        (later.at, later.pos) = (a.at + Duration::from_secs(5), 15.0);
        w.put(vec![later.clone()]);
        assert_eq!(w.news.load(Ordering::Relaxed), 1);
        later.pos = 90.0; // jumped in the song
        w.put(vec![later]);
        assert_eq!(w.news.load(Ordering::Relaxed), 2);
        w.put(vec![song("Chromium", "", "V", "", true), song("Chromium", "youtube.com", "V", "", true)]);
        assert_eq!(w.songs().len(), 1);
    }
}
