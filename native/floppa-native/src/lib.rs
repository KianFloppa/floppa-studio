//! floppa-native: Floppa Studio's own sources written in Rust (docs/NATIVE.md).
//!
//! First source: "FINALS DATA pop-ups (native)". It shows the FINALS DATA app's in-game pop-ups (rank changes and the
//! lobby ranks panel) like the http://127.0.0.1:47392/popups browser source, but drawn directly with OBS's graphics
//! instead of a hidden Chromium browser: no browser process, no web page, and nothing is drawn again while nothing
//! changes. It gets the same messages from the app, at the same moment, and lays them out with the page's own sizes.
//!
//! Safety rules: every call from OBS is wrapped in catch_unwind (a bug stops this source's drawing, never Floppa
//! Studio); the source only reads from the app on 127.0.0.1; the old browser source keeps working next to it.

pub mod alert_setup;
pub mod alerts;
pub mod banner;
pub mod chat;
pub mod delay;
pub mod draw;
pub mod events;
pub mod input;
pub mod music;
pub mod overlay;
pub mod songs;
pub mod talker;
mod obs;
pub mod text;

use events::Event;
use serde_json::Value;
use std::ffi::{c_char, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Instant;

// ---------------------------------------------------------------------------------------------------------------
// module entry points (what OBS_DECLARE_MODULE() makes in C)

static mut MODULE: *mut c_void = std::ptr::null_mut();

#[no_mangle]
pub unsafe extern "C" fn obs_module_set_pointer(module: *mut c_void) {
    MODULE = module;
}

#[no_mangle]
pub unsafe extern "C" fn obs_current_module() -> *mut c_void {
    MODULE
}

/// This module, for obs_module_get_config_path
pub(crate) fn module() -> *mut c_void {
    unsafe { MODULE }
}

#[no_mangle]
pub extern "C" fn obs_module_ver() -> u32 {
    obs::LIBOBS_API_VER
}

#[no_mangle]
pub extern "C" fn obs_module_name() -> *const c_char {
    c"Floppa Native".as_ptr()
}

#[no_mangle]
pub extern "C" fn obs_module_description() -> *const c_char {
    c"Floppa Studio's native sources in Rust (FINALS DATA pop-ups and stream alerts without a browser)".as_ptr()
}

#[no_mangle]
pub extern "C" fn obs_module_load() -> bool {
    catch_unwind(|| {
        if let Err(e) = obs::init() {
            eprintln!("floppa-native: {e}");
            return false;
        }
        let info = obs::obs_source_info {
            id: c"floppa_finals_popups".as_ptr(),
            type_: obs::OBS_SOURCE_TYPE_INPUT,
            output_flags: obs::OBS_SOURCE_VIDEO | obs::OBS_SOURCE_CUSTOM_DRAW,
            get_name: Some(src_name),
            create: Some(src_create),
            destroy: Some(src_destroy),
            get_width: Some(src_width),
            get_height: Some(src_height),
            get_defaults: None,
            get_properties: None,
            update: None,
            activate: None,
            deactivate: None,
            show: None,
            hide: None,
            video_tick: Some(src_tick),
            video_render: Some(src_render),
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
        alerts::register();
        chat::register();
        overlay::register();
        talker::register();
        banner::register();
        music::register();
        delay::register();
        obs::log(obs::LOG_INFO, &format!("loaded version {}", env!("CARGO_PKG_VERSION")));
        true
    })
    .unwrap_or(false)
}

#[no_mangle]
pub extern "C" fn obs_module_unload() {}

// ---------------------------------------------------------------------------------------------------------------
// timing, the same curves as the page's CSS

/// CSS cubic-bezier(x1, y1, x2, y2) at time t (0..1)
pub(crate) fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c = |a: f32, b: f32, u: f32| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
    // find u with x(u) = t (bisection; plenty for animation)
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if c(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    c(y1, y2, (lo + hi) / 2.0)
}

pub(crate) fn ease_in(t: f32) -> f32 {
    bezier(0.42, 0.0, 1.0, 1.0, t)
}
pub(crate) fn ease_out(t: f32) -> f32 {
    bezier(0.0, 0.0, 0.58, 1.0, t)
}

// ---------------------------------------------------------------------------------------------------------------
// the source

/// Where one of the app's windows sits on the screen, and how big the page in it is drawn
#[derive(Clone, Copy)]
struct Frame {
    /// window on the screen, in the screen's pixels
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// the pop-up size (o.scale / 100)
    k: f32,
    /// screen pixels to source pixels
    f: f32,
}

impl Frame {
    /// frame() and fit() of popups-bridge.js
    fn from(d: &Value, src: (u32, u32)) -> Frame {
        let (sw, sh) = (src.0 as f32, src.1 as f32);
        let scr = d.get("screen");
        let num = |v: Option<&Value>, k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let (scw, sch) = (num(scr, "w"), num(scr, "h"));
        let f = if scw > 0.0 && sch > 0.0 {
            let f = (sw / scw).min(sh / sch);
            if f > 0.05 && f < 20.0 { f } else { 1.0 }
        } else {
            1.0
        };
        let (scw, sch) = if scw > 0.0 && sch > 0.0 { (scw, sch) } else { (sw, sh) };
        let win = scr.and_then(|s| s.get("win"));
        let (x, y, w, h) = if num(win, "w") > 0.0 {
            (num(win, "x"), num(win, "y"), num(win, "w"), num(win, "h"))
        } else {
            (0.0, 0.0, scw, sch)
        };
        let k = d.pointer("/o/scale").and_then(Value::as_f64).unwrap_or(100.0) as f32 / 100.0;
        let k = if k > 0.05 && k < 10.0 { k } else { 1.0 };
        Frame { x, y, w, h, k, f }
    }
    /// pixels of the drawing per CSS pixel of the page
    fn s(&self) -> f32 {
        self.k * self.f
    }
    /// the window's size in the page's CSS pixels
    fn css(&self) -> (f32, f32) {
        (self.w / self.k, self.h / self.k)
    }
    /// a CSS position in the window to source pixels
    fn to_src(&self, cx: f32, cy: f32) -> (f32, f32) {
        ((self.x + cx * self.k) * self.f, (self.y + cy * self.k) * self.f)
    }
}

/// A picture on the GPU, updated only when its pixels change
pub(crate) struct Tex {
    pub(crate) tex: *mut c_void,
    pub(crate) w: u32,
    pub(crate) h: u32,
}

impl Tex {
    /// call in the graphics context
    pub(crate) unsafe fn upload(slot: &mut Option<Tex>, pm: &tiny_skia::Pixmap) {
        let api = obs::api();
        let (w, h) = (pm.width(), pm.height());
        match slot {
            Some(t) if t.w == w && t.h == h => {
                (api.gs_texture_set_image)(t.tex, pm.data().as_ptr(), w * 4, false);
            }
            _ => {
                if let Some(old) = slot.take() {
                    (api.gs_texture_destroy)(old.tex);
                }
                let data = [pm.data().as_ptr()];
                let tex = (api.gs_texture_create)(w, h, obs::GS_RGBA, 1, data.as_ptr(), obs::GS_DYNAMIC);
                if !tex.is_null() {
                    *slot = Some(Tex { tex, w, h });
                }
            }
        }
    }
}

struct Toast {
    t: Value,
    born: Instant,
    /// pop-up time (o.seconds, at least 3)
    stay: f32,
    /// set when it starts leaving (its time is over, or a newer one pushed it out)
    leaving: Option<Instant>,
    /// when the picture was last drawn, and for which scale; None = draw again
    drawn: Option<(f32, u64)>,
    pm: Option<tiny_skia::Pixmap>,
    tex: Option<Tex>,
    /// current place and motion, in source pixels
    pos: (f32, f32),
    shift: (f32, f32),
    scale: f32,
}

struct Panel {
    p: Value,
    o: Value,
    frame: Frame,
    shown: Instant,
    until: Instant,
    leaving: Option<Instant>,
    /// the rows changed while it was showing: draw again without fading in again
    dirty: bool,
    drawn_scale: f32,
    drawn_alpha: f32,
    pm: Option<tiny_skia::Pixmap>,
    tex: Option<Tex>,
}

struct State {
    toasts: Vec<Toast>,
    /// the toasts' window, corner and size come from the newest toast (the page has one #wrap)
    frame: Option<Frame>,
    corner: String,
    panel: Option<Panel>,
    size: (u32, u32),
    /// textures that must be freed in the graphics context
    trash: Vec<Tex>,
}

struct Source {
    link: events::Link,
    state: Mutex<State>,
}

unsafe extern "C" fn src_name(_: *mut c_void) -> *const c_char {
    c"FINALS DATA pop-ups (native)".as_ptr()
}

unsafe extern "C" fn src_create(_settings: *mut c_void, _source: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let size = obs::canvas_size();
        let link = events::start();
        link.size.store((size.0 << 16) | (size.1 & 0xffff), Ordering::Relaxed);
        let s = Box::new(Source {
            link,
            state: Mutex::new(State { toasts: Vec::new(), frame: None, corner: "top-right".into(), panel: None, size, trash: Vec::new() }),
        });
        Box::into_raw(s) as *mut c_void
    })
    .unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn src_destroy(data: *mut c_void) {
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
            for t in st.toasts.iter_mut() {
                all.extend(t.tex.take());
            }
            if let Some(p) = st.panel.as_mut() {
                all.extend(p.tex.take());
            }
            for t in all {
                (api.gs_texture_destroy)(t.tex);
            }
        }
        (api.obs_leave_graphics)();
    }));
}

unsafe extern "C" fn src_width(data: *mut c_void) -> u32 {
    if data.is_null() { return 0 }
    let s = &*(data as *const Source);
    s.state.lock().map(|st| st.size.0).unwrap_or(1920)
}

unsafe extern "C" fn src_height(data: *mut c_void) -> u32 {
    if data.is_null() { return 0 }
    let s = &*(data as *const Source);
    s.state.lock().map(|st| st.size.1).unwrap_or(1080)
}

unsafe extern "C" fn src_tick(data: *mut c_void, _seconds: f32) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| tick(s)));
}

unsafe extern "C" fn src_render(data: *mut c_void, _effect: *mut c_void) {
    if data.is_null() {
        return;
    }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| render(s)));
}

const IN_S: f32 = 0.45;
const OUT_S: f32 = 0.35;
const GONE_S: f32 = 0.38;
const PANEL_IN: f32 = 0.20;
const PANEL_OUT: f32 = 0.29;

fn tick(s: &Source) {
    let events: Vec<Event> = s.link.queue.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
    let Ok(mut st) = s.state.lock() else { return };
    let size = obs::canvas_size();
    if size != st.size {
        st.size = size;
        s.link.size.store((size.0 << 16) | (size.1 & 0xffff), Ordering::Relaxed);
    }
    let now = Instant::now();
    for ev in events {
        match ev {
            Event::Toast(d) => {
                let Some(t) = d.get("t").cloned() else { continue };
                let frame = Frame::from(&d, st.size);
                let corner = d.pointer("/o/corner").and_then(Value::as_str).unwrap_or("top-right").to_string();
                let stay = (d.pointer("/o/seconds").and_then(Value::as_f64).unwrap_or(7.0) as f32).max(3.0);
                st.frame = Some(frame);
                st.corner = corner;
                st.toasts.push(Toast { t, born: now, stay, leaving: None, drawn: None, pm: None, tex: None, pos: (0.0, 0.0), shift: (0.0, 0.0), scale: 1.0 });
                // at most 3 (the oldest goes at once, like the page)
                while st.toasts.len() > 3 {
                    let old = st.toasts.remove(0);
                    if let Some(t) = old.tex {
                        st.trash.push(t);
                    }
                }
            }
            Event::Panel(d) => {
                let (Some(p), o) = (d.get("p").cloned(), d.get("o").cloned().unwrap_or(Value::Null)) else { continue };
                let frame = Frame::from(&d, st.size);
                let hold = o.get("hold").and_then(Value::as_bool).unwrap_or(false);
                let secs = if hold { 60.0 } else { (o.get("seconds").and_then(Value::as_f64).unwrap_or(7.0) as f32).max(3.0) };
                let until = now + std::time::Duration::from_secs_f32(secs);
                match st.panel.as_mut() {
                    // already showing (a newer reading): swap the rows without fading in again
                    Some(pn) if pn.leaving.is_none() => {
                        pn.p = p;
                        pn.o = o;
                        pn.frame = frame;
                        pn.until = until;
                        pn.dirty = true;
                    }
                    _ => {
                        if let Some(t) = st.panel.take().and_then(|p| p.tex) {
                            st.trash.push(t);
                        }
                        st.panel = Some(Panel { p, o, frame, shown: now, until, leaving: None, dirty: true, drawn_scale: 0.0, drawn_alpha: -1.0, pm: None, tex: None });
                    }
                }
            }
            Event::PanelHide => {
                if let Some(pn) = st.panel.as_mut() {
                    if pn.leaving.is_none() {
                        pn.leaving = Some(now);
                    }
                }
            }
            Event::HideWin(kind) => {
                if kind == "panel" {
                    if let Some(t) = st.panel.take().and_then(|p| p.tex) {
                        st.trash.push(t);
                    }
                } else {
                    let gone: Vec<Toast> = st.toasts.drain(..).collect();
                    for t in gone {
                        st.trash.extend(t.tex);
                    }
                }
            }
        }
    }

    // toasts: time over -> leave; gone after the leave animation
    for t in st.toasts.iter_mut() {
        if t.leaving.is_none() && now.duration_since(t.born).as_secs_f32() >= t.stay {
            t.leaving = Some(now);
        }
    }
    let mut keep = Vec::new();
    let all: Vec<Toast> = st.toasts.drain(..).collect();
    for t in all {
        if t.leaving.map(|l| now.duration_since(l).as_secs_f32() >= GONE_S).unwrap_or(false) {
            st.trash.extend(t.tex);
        } else {
            keep.push(t);
        }
    }
    st.toasts = keep;

    // stack them like the page: padding 18, gap 10, newest at the top (top corners) or at the bottom
    if let Some(fr) = st.frame {
        let s_px = fr.s();
        let (ww, wh) = fr.css();
        let corner = st.corner.clone();
        let bottom = corner.starts_with("bottom");
        let heights: Vec<f32> = st.toasts.iter().map(|t| draw::toast_height(&t.t)).collect();
        let n = st.toasts.len();
        // order on screen from the top: top corners show the newest first
        let order: Vec<usize> = if bottom { (0..n).collect() } else { (0..n).rev().collect() };
        let total: f32 = heights.iter().sum::<f32>() + 10.0 * n.saturating_sub(1) as f32;
        let mut cy = if bottom { wh - 18.0 - total } else { 18.0 };
        let cx = if corner.ends_with("left") { 18.0 } else if corner.ends_with("center") { (ww - draw::TOAST_W) / 2.0 } else { ww - 18.0 - draw::TOAST_W };
        for i in order {
            let (x, y) = fr.to_src(cx, cy);
            let t = &mut st.toasts[i];
            t.pos = (x, y);
            cy += heights[i] + 10.0;
            // motion: in (.45s), out (.35s); left corners come from the left, top-center from above
            let age = now.duration_since(t.born).as_secs_f32();
            let (dir_x, dir_y, dist) = if corner.ends_with("left") { (-1.0, 0.0, 60.0) } else if corner.ends_with("center") { (0.0, -1.0, 40.0) } else { (1.0, 0.0, 60.0) };
            let (mut alpha, mut off, mut sc) = (1.0f32, 0.0f32, 1.0f32);
            if age < IN_S {
                let e = bezier(0.2, 0.9, 0.25, 1.15, age / IN_S);
                alpha = e.clamp(0.0, 1.0);
                off = dist * (1.0 - e);
                sc = 0.96 + 0.04 * e;
            }
            if let Some(l) = t.leaving {
                let e = ease_in(now.duration_since(l).as_secs_f32() / OUT_S);
                alpha = 1.0 - e;
                off = dist * e;
                sc = 1.0;
            }
            t.shift = (dir_x * off * s_px, dir_y * off * s_px);
            t.scale = sc;
            // what moves inside the card: shine (.35s + 1.1s), icon pop (.25s + .6s), count-up (1.1s)
            let shine = if (0.35..1.45).contains(&age) { Some(ease_out((age - 0.35) / 1.1)) } else { None };
            let pop = if age < 0.25 { 0.0 } else { bezier(0.2, 0.9, 0.3, 1.6, ((age - 0.25) / 0.6).min(1.0)) };
            let to: f64 = t.t.get("big").and_then(Value::as_str).map(|b| b.chars().filter(char::is_ascii_digit).collect::<String>()).and_then(|d| d.parse().ok()).unwrap_or(0.0);
            let from = t.t.get("from").and_then(Value::as_f64).unwrap_or(0.0);
            let count = if from > 0.0 && to > 0.0 && age < 1.1 {
                let k = (age / 1.1) as f64;
                Some(from + (to - from) * (1.0 - (1.0 - k).powi(3)))
            } else {
                None
            };
            let animating = age < 1.5 || t.leaving.is_some();
            // a frame number while animating (every frame differs), 0 when still
            let stamp = if animating { (age * 1000.0) as u64 + 1 } else { 0 };
            let need = match t.drawn {
                None => true,
                Some((ds, dst)) => (ds - s_px).abs() > 1e-3 || dst != stamp || stamp != 0,
            };
            if need {
                let an = draw::ToastAnim { shine, icon_scale: 0.4 + 0.6 * pop, icon_alpha: pop.clamp(0.0, 1.0), count };
                t.pm = draw::toast(&t.t, s_px, alpha, &an);
                t.drawn = Some((s_px, stamp));
            }
        }
    }

    // panel
    if let Some(pn) = st.panel.as_mut() {
        if pn.leaving.is_none() && now >= pn.until {
            pn.leaving = Some(now);
        }
    }
    let panel_done = st.panel.as_ref().and_then(|p| p.leaving).map(|l| now.duration_since(l).as_secs_f32() >= PANEL_OUT).unwrap_or(false);
    if panel_done {
        if let Some(t) = st.panel.take().and_then(|p| p.tex) {
            st.trash.push(t);
        }
    }
    if let Some(pn) = st.panel.as_mut() {
        let age = now.duration_since(pn.shown).as_secs_f32();
        let mut alpha = if age < PANEL_IN { bezier(0.2, 0.8, 0.3, 1.0, age / PANEL_IN) } else { 1.0 };
        if let Some(l) = pn.leaving {
            alpha = 1.0 - ease_in(now.duration_since(l).as_secs_f32() / PANEL_OUT);
        }
        let s_px = pn.frame.s();
        if pn.dirty || (pn.drawn_scale - s_px).abs() > 1e-3 || (pn.drawn_alpha - alpha).abs() > 0.004 {
            pn.pm = draw::panel(&pn.p, &pn.o, s_px, alpha.clamp(0.0, 1.0));
            pn.dirty = false;
            pn.drawn_scale = s_px;
            pn.drawn_alpha = alpha;
        }
    }
}

/// The panel's place in its window (#panel classes x-left/right/center, y-top/bottom/mid), in source pixels,
/// and its slide (translateY 10px at the start and the end)
fn panel_place(pn: &Panel, now: Instant) -> (f32, f32) {
    let fr = pn.frame;
    let (ww, wh) = fr.css();
    let pos = pn.o.get("pos").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
        if pn.o.get("side").and_then(Value::as_str) == Some("right") { "right".into() } else { "bottom-left".into() }
    });
    let (pw, ph) = (draw::panel_width(&pn.o), draw::panel_height(&pn.p, &pn.o));
    let cx = if pos.contains("right") { ww - 18.0 - pw } else if pos.contains("center") { (ww - pw) / 2.0 } else { 18.0 };
    let cy = if pos.starts_with("top") { 18.0 } else if pos.starts_with("bottom") { wh - 18.0 - ph } else { (wh - ph) / 2.0 };
    let age = now.duration_since(pn.shown).as_secs_f32();
    let mut slide = if age < PANEL_IN { 10.0 * (1.0 - bezier(0.2, 0.8, 0.3, 1.0, age / PANEL_IN)) } else { 0.0 };
    if let Some(l) = pn.leaving {
        slide = 10.0 * ease_in(now.duration_since(l).as_secs_f32() / PANEL_OUT);
    }
    fr.to_src(cx, cy + slide)
}

fn render(s: &Source) {
    let Ok(mut st) = s.state.lock() else { return };
    let api = obs::api();
    unsafe {
        for t in st.trash.drain(..) {
            (api.gs_texture_destroy)(t.tex);
        }
        let effect = (api.obs_get_base_effect)(obs::OBS_EFFECT_DEFAULT);
        let image = (api.gs_effect_get_param_by_name)(effect, c"image".as_ptr());
        // our pictures already hold screen colors: without this, windows that draw in linear light (the preview in a
        // source's settings) show them washed out
        let srgb = (api.gs_framebuffer_srgb_enabled)();
        (api.gs_enable_framebuffer_srgb)(false);
        (api.gs_blend_state_push)();
        (api.gs_enable_blending)(true);
        // the pictures have premultiplied alpha
        (api.gs_blend_function)(obs::GS_BLEND_ONE, obs::GS_BLEND_INVSRCALPHA);
        let draw_one = |slot: &mut Option<Tex>, pm: &mut Option<tiny_skia::Pixmap>, x: f32, y: f32, scale: f32| {
            if let Some(p) = pm.take() {
                Tex::upload(slot, &p);
            }
            let Some(t) = slot.as_ref() else { return };
            (api.gs_matrix_push)();
            (api.gs_matrix_translate3f)(x, y, 0.0);
            if (scale - 1.0).abs() > 1e-4 {
                // scale about the picture's centre (CSS transform-origin: center)
                let (cx, cy) = (t.w as f32 / 2.0, t.h as f32 / 2.0);
                (api.gs_matrix_translate3f)(cx, cy, 0.0);
                (api.gs_matrix_scale3f)(scale, scale, 1.0);
                (api.gs_matrix_translate3f)(-cx, -cy, 0.0);
            }
            (api.gs_effect_set_texture)(image, t.tex);
            while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
                (api.gs_draw_sprite)(t.tex, 0, t.w, t.h);
            }
            (api.gs_matrix_pop)();
        };
        let now = Instant::now();
        let frame = st.frame;
        for t in st.toasts.iter_mut() {
            let pad = draw::SHADOW_PAD * frame.map(|f| f.s()).unwrap_or(1.0);
            let (x, y) = (t.pos.0 - pad + t.shift.0, t.pos.1 - pad + t.shift.1);
            draw_one(&mut t.tex, &mut t.pm, x, y, t.scale);
        }
        if let Some(pn) = st.panel.as_mut() {
            let (x, y) = panel_place(pn, now);
            let pad = draw::SHADOW_PAD * pn.frame.s();
            draw_one(&mut pn.tex, &mut pn.pm, x - pad, y - pad, 1.0);
        }
        (api.gs_blend_state_pop)();
        (api.gs_enable_framebuffer_srgb)(srgb);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// shared by the simple sources (input overlay, talking picture)

pub(crate) struct Calls {
    pub name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    pub create: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    pub destroy: unsafe extern "C" fn(*mut c_void),
    pub width: unsafe extern "C" fn(*mut c_void) -> u32,
    pub height: unsafe extern "C" fn(*mut c_void) -> u32,
    pub defaults: unsafe extern "C" fn(*mut c_void),
    pub properties: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub update: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub tick: unsafe extern "C" fn(*mut c_void, f32),
    pub render: unsafe extern "C" fn(*mut c_void, *mut c_void),
}

pub(crate) fn register_source(id: &'static std::ffi::CStr, icon: std::ffi::c_int, c: Calls) { register_with(id, icon, c, 0) }
/// Works in scenes that have it, but isn't in the list of new sources
pub(crate) fn register_hidden_source(id: &'static std::ffi::CStr, icon: std::ffi::c_int, c: Calls) { register_with(id, icon, c, obs::OBS_SOURCE_CAP_DISABLED) }
fn register_with(id: &'static std::ffi::CStr, icon: std::ffi::c_int, c: Calls, flags: u32) {
    // every other field of obs_source_info is an empty pointer or zero
    let mut info: obs::obs_source_info = unsafe { std::mem::zeroed() };
    info.id = id.as_ptr();
    info.type_ = obs::OBS_SOURCE_TYPE_INPUT;
    info.output_flags = obs::OBS_SOURCE_VIDEO | obs::OBS_SOURCE_CUSTOM_DRAW | flags;
    info.get_name = Some(c.name);
    info.create = Some(c.create);
    info.destroy = Some(c.destroy);
    info.get_width = Some(c.width);
    info.get_height = Some(c.height);
    info.get_defaults = Some(c.defaults);
    info.get_properties = Some(c.properties);
    info.update = Some(c.update);
    info.video_tick = Some(c.tick);
    info.video_render = Some(c.render);
    info.icon_type = icon;
    unsafe { (obs::api().obs_register_source_s)(&info, std::mem::size_of::<obs::obs_source_info>()) };
}

/// One picture with premultiplied alpha at x, y (call from video_render)
pub(crate) unsafe fn draw_texture(t: &Tex, x: f32, y: f32) {
    let api = obs::api();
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
    (api.gs_matrix_translate3f)(x, y, 0.0);
    (api.gs_effect_set_texture)(image, t.tex);
    while (api.gs_effect_loop)(effect, c"Draw".as_ptr()) {
        (api.gs_draw_sprite)(t.tex, 0, t.w, t.h);
    }
    (api.gs_matrix_pop)();
    (api.gs_blend_state_pop)();
    (api.gs_enable_framebuffer_srgb)(srgb);
}
