//! "Stream delay (native)": shows viewers how far behind the stream is, for example "15 seconds", and for a moment "No delay"
//! once it is off again; then it hides. The number comes from libobs (floppa-delay.c, patches/obs/0042): the delay that what
//! happens now will be seen with, so the card and the picture around it always belong together. Looks like the banner.
use crate::banner::{between, cards, Change, Icon, Look, Message, Shape, CHANGES, LOOKS, SIDES};
use crate::{obs, Tex};
use std::ffi::{c_char, c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::Instant;
use tiny_skia::Pixmap;

/// with a delay, without one. Black, grey and white unless somebody wants colors (Kian, 2027-01-02)
pub const COLORS: [(&CStr, u32, u32); 2] = [(c"Neutral: black, grey and white", 0xc9c9d2, 0xc9c9d2), (c"Gold with a delay, green without", 0xffc83d, 0x3ddc84)];

#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    pub small: String,
    /// {s} is the number
    pub on: String,
    pub off: String,
    pub look: Look,
    pub color: usize,
    pub side: f32,
    pub width: u32,
    pub solid: f32,
    pub glow: bool,
    pub change: Change,
    /// seconds "No delay" stays
    pub stay: f32,
}
impl Default for Setup {
    fn default() -> Setup {
        Setup { small: "Stream delay".into(), on: "{s} seconds".into(), off: "No delay".into(), look: Look::Dark, color: 0, side: 0.0, width: 480, solid: 1.0, glow: true, change: Change::SlideUp, stay: 8.0 }
    }
}
impl Setup {
    fn message(&self, seconds: u32) -> Message {
        let c = COLORS[self.color.min(COLORS.len() - 1)];
        // a light grey can't be seen on a light box
        let grey = |c: u32| if self.color == 0 && self.look == Look::Light { 0x5d5d68 } else { c };
        let (big, color) = if seconds > 0 { (self.on.replace("{s}", &seconds.to_string()), grey(c.1)) } else { (self.off.clone(), grey(c.2)) };
        Message { small: self.small.clone(), big, color, icon: Icon::Clock, picture: String::new(), ad: false }
    }
    /// Always the same size: room for the widest text
    pub fn picture(&self, seconds: u32) -> Option<Pixmap> {
        let all = [self.message(seconds), self.message(0), self.message(8888)];
        cards(&all, self.look, "", self.width, Shape::Fit, self.side, self.solid, self.glow).into_iter().next()
    }
}

/// What libobs says: live or not, the delay, and how long ago it changed (None: not in this stream)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Now { pub live: bool, pub seconds: u32, pub changed: Option<f32> }

fn ask() -> Now {
    let (mut ms, mut since) = (0u32, 0u64);
    let api = obs::api();
    unsafe {
        let live = (api.obs_live_delay_now)(&mut ms, &mut since);
        let changed = (since > 0).then(|| (api.os_gettime_ns)().saturating_sub(since) as f32 / 1e9);
        Now { live, seconds: ((ms + 500) / 1000).max((ms > 0) as u32), changed }
    }
}

/// The seconds to show, None: nothing
pub fn shown(n: Now, stay: f32) -> Option<u32> {
    if !n.live { return None }
    if n.seconds > 0 { return Some(n.seconds) }
    n.changed.filter(|c| *c < stay).map(|_| 0)
}

const SPEED: f32 = 0.5;
struct State {
    setup: Setup,
    shows: Option<u32>,
    card: Option<Pixmap>,
    moving: Option<(Option<Pixmap>, Instant)>,
    example: Option<Instant>,
    size: (u32, u32),
    dirty: bool,
    ready: Option<Pixmap>,
    tex: Option<Tex>,
}
impl State {
    fn new(setup: Setup) -> State {
        let size = setup.picture(0).map_or((1, 1), |p| (p.width(), p.height()));
        State { setup, shows: None, card: None, moving: None, example: None, size, dirty: true, ready: None, tex: None }
    }
    fn step(&mut self, n: Now, now: Instant) {
        let gone = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
        let want = match self.example.map(gone) {
            Some(t) if t < 4.0 => Some(15),
            Some(t) if t < 4.0 + self.setup.stay.min(4.0) => Some(0),
            _ => { self.example = None; shown(n, self.setup.stay) }
        };
        if want != self.shows {
            self.shows = want;
            let old = self.card.take();
            self.card = want.and_then(|s| self.setup.picture(s));
            self.moving = Some((old, now));
        }
        let out = match &self.moving {
            Some((from, t)) if gone(*t) < SPEED => between(from.as_ref(), self.card.as_ref(), self.setup.change, gone(*t) / SPEED),
            Some(_) => { self.moving = None; self.card.clone() }
            None if self.dirty => self.card.clone(),
            None => return,
        };
        self.dirty = false;
        self.ready = out.or_else(|| Pixmap::new(self.size.0, self.size.1));
    }
    fn set(&mut self, setup: Setup) {
        if setup == self.setup { return }
        self.setup = setup;
        self.size = self.setup.picture(0).map_or((1, 1), |p| (p.width(), p.height()));
        (self.card, self.moving, self.dirty) = (self.shows.and_then(|s| self.setup.picture(s)), None, true);
    }
}

struct Source { state: Mutex<State> }
unsafe fn source<'a>(data: *mut c_void) -> Option<&'a Source> { (data as *const Source).as_ref() }

unsafe fn read(settings: *mut c_void) -> Setup {
    let api = obs::api();
    let int = |k: &CStr| (api.obs_data_get_int)(settings, k.as_ptr());
    let text = |k: &CStr, d: String| { let p = (api.obs_data_get_string)(settings, k.as_ptr()); if p.is_null() { return d } let t: String = CStr::from_ptr(p).to_string_lossy().trim().chars().take(60).collect(); if t.is_empty() { d } else { t } };
    let nth = |k: &CStr, n: usize| (int(k).max(0) as usize).min(n - 1);
    let d = Setup::default();
    Setup {
        small: text(c"small", d.small), on: text(c"on", d.on), off: text(c"off", d.off),
        look: LOOKS[nth(c"look", LOOKS.len())].1, color: nth(c"color", COLORS.len()), side: SIDES[nth(c"side", SIDES.len())].1,
        width: int(c"width").clamp(200, 1600) as u32, solid: 1.0 - int(c"see_through").clamp(0, 100) as f32 / 100.0,
        glow: (api.obs_data_get_bool)(settings, c"glow".as_ptr()), change: CHANGES[nth(c"change", CHANGES.len())].1,
        stay: int(c"stay").clamp(1, 120) as f32,
    }
}

unsafe extern "C" fn name(_: *mut c_void) -> *const c_char { c"Stream delay (native)".as_ptr() }
unsafe extern "C" fn create(settings: *mut c_void, _: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let mut st = State::new(read(settings));
        // a new source shows what it looks like first, but never into a stream
        if !ask().live { st.example = Some(Instant::now()) }
        Box::into_raw(Box::new(Source { state: Mutex::new(st) })) as *mut c_void
    })).unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| if let Some(s) = source(data) {
        let new = read(settings);
        if let Ok(mut st) = s.state.lock() {
            st.set(new);
            if !ask().live { st.example = Some(Instant::now()) }
        }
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
unsafe fn size(data: *mut c_void) -> (u32, u32) { source(data).and_then(|s| s.state.lock().ok().map(|s| s.size)).unwrap_or((0, 0)) }
unsafe extern "C" fn width_of(data: *mut c_void) -> u32 { size(data).0 }
unsafe extern "C" fn height_of(data: *mut c_void) -> u32 { size(data).1 }
unsafe extern "C" fn defaults(settings: *mut c_void) {
    let api = obs::api();
    for (k, v) in [(c"look", 0), (c"color", 0), (c"side", 1), (c"width", 480), (c"see_through", 0), (c"change", 0), (c"stay", 8)] { (api.obs_data_set_default_int)(settings, k.as_ptr(), v) }
    (api.obs_data_set_default_bool)(settings, c"glow".as_ptr(), true);
    for (k, v) in [(c"small", c"Stream delay"), (c"on", c"{s} seconds"), (c"off", c"No delay")] { (api.obs_data_set_default_string)(settings, k.as_ptr(), v.as_ptr()) }
}
unsafe extern "C" fn show_example(_: *mut c_void, _: *mut c_void, data: *mut c_void) -> bool {
    let _ = catch_unwind(AssertUnwindSafe(|| if let Some(Ok(mut st)) = source(data).map(|s| s.state.lock()) { st.example = Some(Instant::now()) }));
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
        let slide = |k: &CStr, label: &CStr, a, b, s| { (api.obs_properties_add_int_slider)(p, k.as_ptr(), label.as_ptr(), a, b, s); };
        let write = |k: &CStr, label: &CStr, kind| { (api.obs_properties_add_text)(p, k.as_ptr(), label.as_ptr(), kind); };
        write(c"hint", c"Shows by itself while your stream has a delay. Change the delay with a click on \"Delay\" at the bottom of Floppa Studio, also while you are live.", obs::OBS_TEXT_INFO);
        (api.obs_properties_add_button)(p, c"example".as_ptr(), c"Show an example".as_ptr(), show_example);
        write(c"small", c"Small line", obs::OBS_TEXT_DEFAULT);
        write(c"on", c"With a delay ({s} = seconds)", obs::OBS_TEXT_DEFAULT);
        write(c"off", c"Without a delay", obs::OBS_TEXT_DEFAULT);
        slide(c"stay", c"\"No delay\" stays for (seconds)", 1, 60, 1);
        list(c"look", c"Background", &mut LOOKS.iter().map(|c| c.0));
        list(c"color", c"Colors", &mut COLORS.iter().map(|c| c.0));
        list(c"side", c"Stands", &mut SIDES.iter().map(|c| c.0));
        slide(c"width", c"Size", 200, 1600, 10);
        slide(c"see_through", c"Transparency of the background (%)", 0, 100, 1);
        (api.obs_properties_add_bool)(p, c"glow".as_ptr(), c"Glow around it".as_ptr());
        list(c"change", c"Comes and goes with", &mut CHANGES.iter().map(|c| c.0));
        p
    }).unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn tick(data: *mut c_void, _: f32) {
    let _ = catch_unwind(AssertUnwindSafe(|| if let Some(Ok(mut st)) = source(data).map(|s| s.state.lock()) { st.step(ask(), Instant::now()) }));
}
unsafe extern "C" fn render(data: *mut c_void, _: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(Ok(mut st)) = source(data).map(|s| s.state.lock()) else { return };
        if let Some(pm) = st.ready.take() { Tex::upload(&mut st.tex, &pm) }
        if let Some(t) = &st.tex { crate::draw_texture(t, 0.0, 0.0) }
    }));
}
pub fn register() {
    crate::register_source(c"floppa_delay", obs::OBS_ICON_TYPE_TEXT, crate::Calls { name, create, destroy, width: width_of, height: height_of, defaults, properties, update, tick, render });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const fn now(live: bool, seconds: u32, changed: Option<f32>) -> Now { Now { live, seconds, changed } }

    #[test]
    fn when_it_shows() {
        assert_eq!(shown(now(false, 15, Some(1.0)), 8.0), None);
        assert_eq!(shown(now(true, 0, None), 8.0), None, "a stream that never had a delay shows nothing");
        assert_eq!(shown(now(true, 15, Some(900.0)), 8.0), Some(15));
        assert_eq!(shown(now(true, 0, Some(7.0)), 8.0), Some(0));
        assert_eq!(shown(now(true, 0, Some(8.1)), 8.0), None);
    }
    #[test]
    fn comes_changes_and_goes() {
        let t = Instant::now();
        let mut s = State::new(Setup::default());
        let at = |x: f32| t + Duration::from_secs_f32(x);
        let seen = |s: &State| s.ready.as_ref().is_some_and(|p| p.data().iter().any(|v| *v > 0));
        s.step(now(true, 0, None), at(0.0));
        assert!(!seen(&s));
        for (from, n, visible) in [(1.0, now(true, 15, Some(0.0)), true), (3.0, now(true, 0, Some(0.0)), true), (20.0, now(true, 0, Some(17.0)), false)] {
            for i in 0..60 { s.step(n, at(from + i as f32 / 60.0)) }
            assert_eq!(seen(&s), visible, "{from}");
            s.ready = None;
            s.step(n, at(from + 1.5));
            assert!(s.ready.is_none(), "nothing is drawn while nothing changes");
        }
    }
    #[test]
    fn always_the_same_size() {
        for (_, look) in LOOKS { for width in [200, 480, 1600] {
            let o = Setup { look, width, ..Default::default() };
            let a = o.picture(0).unwrap();
            for s in [5, 15, 120, 1800] { let b = o.picture(s).unwrap(); assert_eq!((a.width(), a.height()), (b.width(), b.height())) }
        } }
    }
}
