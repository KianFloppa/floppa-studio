//! "Talking PNG / PNGTuber (native)": your own character that opens its mouth while you talk. You pick the pictures
//! (quiet, talking, and if you like a second talking one); the source listens to a microphone source's level.
use crate::{obs, Tex};
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use tiny_skia::{IntSize, Pixmap};

/// loudest sample since the last frame, as f32 bits
struct Level(AtomicU32);

unsafe extern "C" fn heard(param: *mut c_void, _: *mut c_void, audio: *const obs::audio_data, muted: bool) {
    if param.is_null() || audio.is_null() || muted { return }
    let a = &*audio;
    if a.data[0].is_null() { return }
    let samples = std::slice::from_raw_parts(a.data[0].cast::<f32>(), a.frames as usize);
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let level = &(*(param as *const Level)).0;
    if peak > f32::from_bits(level.load(Ordering::Relaxed)) {
        level.store(peak.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Clone, PartialEq, Default)]
struct Look { files: [String; 3], mic: String, threshold: i64, bounce: bool }

/// Which picture to show: 0 quiet, 1 talking, 2 second talking picture. Talking lasts 150 ms past the last loud
/// moment, and the two talking pictures take turns every 120 ms.
pub fn face(since_loud_ms: u64, talking_ms: u64, has_second: bool) -> usize {
    if since_loud_ms > 150 { 0 } else if has_second && (talking_ms / 120) % 2 == 1 { 2 } else { 1 }
}

fn load(path: &str) -> Option<Pixmap> {
    if path.is_empty() || std::fs::metadata(path).ok()?.len() > 30_000_000 { return None }
    let mut img = image::open(path).ok()?;
    if img.width() > 1600 || img.height() > 1600 {
        img = img.resize(1600, 1600, image::imageops::FilterType::Triangle);
    }
    let img = img.into_rgba8();
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, IntSize::from_wh(w, h)?)
}

struct State {
    look: Look,
    pictures: [Option<Pixmap>; 3],
    tex: [Option<Tex>; 3],
    fresh: bool,
    mic: Option<Mic>,
    looked: Option<Instant>,
    loud_at: Option<Instant>,
    talking_since: Instant,
    show: usize,
}
struct Source { level: Box<Level>, state: Mutex<State> }

unsafe fn read(settings: *mut c_void) -> Look {
    let api = obs::api();
    let text = |k: &CStr| {
        let p = (api.obs_data_get_string)(settings, k.as_ptr());
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
    };
    Look {
        files: [text(c"quiet"), text(c"talk"), text(c"talk2")],
        mic: text(c"mic"),
        threshold: (api.obs_data_get_int)(settings, c"threshold".as_ptr()),
        bounce: (api.obs_data_get_bool)(settings, c"bounce".as_ptr()),
    }
}

/// the audio sources there are: (name, is a microphone)
unsafe fn audio_sources() -> Vec<(CString, bool)> {
    unsafe extern "C" fn each(param: *mut c_void, source: *mut c_void) -> bool {
        let api = obs::api();
        if (api.obs_source_get_output_flags)(source) & obs::OBS_SOURCE_AUDIO != 0 {
            let name = CStr::from_ptr((api.obs_source_get_name)(source)).to_owned();
            let id = CStr::from_ptr((api.obs_source_get_id)(source)).to_string_lossy();
            let mic = id.contains("wasapi_input") || id.contains("pulse_input") || id == "dshow_input";
            (*(param as *mut Vec<(CString, bool)>)).push((name, mic && id != "dshow_input"));
        }
        true
    }
    let mut v: Vec<(CString, bool)> = Vec::new();
    (obs::api().obs_enum_sources)(each, (&mut v as *mut Vec<(CString, bool)>).cast());
    v
}

/// The microphone we listen to, held by a weak reference: a renamed one can still be let go before our memory is freed
struct Mic { weak: *mut c_void, name: CString }
unsafe impl Send for Mic {}

impl Mic {
    unsafe fn attach(name: &CStr, level: &Level) -> Option<Mic> {
        let api = obs::api();
        let src = (api.obs_get_source_by_name)(name.as_ptr());
        if src.is_null() { return None }
        (api.obs_source_add_audio_capture_callback)(src, heard, level as *const Level as *mut c_void);
        let weak = (api.obs_source_get_weak_source)(src);
        (api.obs_source_release)(src);
        Some(Mic { weak, name: name.to_owned() })
    }
    /// still there, under the same name
    unsafe fn alive(&self) -> bool {
        let api = obs::api();
        let src = (api.obs_get_source_by_name)(self.name.as_ptr());
        if src.is_null() { return false }
        let same = (api.obs_weak_source_references_source)(self.weak, src);
        (api.obs_source_release)(src);
        same
    }
    unsafe fn detach(self, level: &Level) {
        let api = obs::api();
        let src = (api.obs_weak_source_get_source)(self.weak);
        if !src.is_null() {
            (api.obs_source_remove_audio_capture_callback)(src, heard, level as *const Level as *mut c_void);
            (api.obs_source_release)(src);
        }
        (api.obs_weak_source_release)(self.weak);
    }
}

unsafe extern "C" fn name(_: *mut c_void) -> *const c_char {
    c"Talking PNG / PNGTuber (native)".as_ptr()
}
unsafe extern "C" fn create(settings: *mut c_void, _: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let look = read(settings);
        let pictures = [load(&look.files[0]), load(&look.files[1]), load(&look.files[2])];
        let state = State { look, pictures, tex: [None, None, None], fresh: true, mic: None, looked: None, loud_at: None, talking_since: Instant::now(), show: 0 };
        Box::into_raw(Box::new(Source { level: Box::new(Level(AtomicU32::new(0))), state: Mutex::new(state) })) as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let look = read(settings);
        let Ok(mut st) = s.state.lock() else { return };
        if look.files != st.look.files {
            st.pictures = [load(&look.files[0]), load(&look.files[1]), load(&look.files[2])];
            st.fresh = true;
        }
        if look.mic != st.look.mic {
            if let Some(old) = st.mic.take() {
                old.detach(&s.level);
            }
            st.looked = None;
        }
        st.look = look;
    }));
}
unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() { return }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = Box::from_raw(data as *mut Source);
        let api = obs::api();
        if let Ok(mut st) = s.state.lock() {
            if let Some(old) = st.mic.take() {
                old.detach(&s.level);
            }
            (api.obs_enter_graphics)();
            for t in st.tex.iter_mut().filter_map(Option::take) {
                (api.gs_texture_destroy)(t.tex);
            }
            (api.obs_leave_graphics)();
        };
    }));
}
unsafe fn size(data: *mut c_void) -> (u32, u32) {
    if data.is_null() { return (0, 0) }
    let s = &*(data as *const Source);
    let Ok(st) = s.state.lock() else { return (0, 0) };
    st.pictures.iter().flatten().fold((0, 0), |m, p| (m.0.max(p.width()), m.1.max(p.height())))
}
unsafe extern "C" fn width(data: *mut c_void) -> u32 { size(data).0 }
unsafe extern "C" fn height(data: *mut c_void) -> u32 { size(data).1 }
unsafe extern "C" fn defaults(settings: *mut c_void) {
    let api = obs::api();
    (api.obs_data_set_default_int)(settings, c"threshold".as_ptr(), -35);
    (api.obs_data_set_default_bool)(settings, c"bounce".as_ptr(), true);
}
unsafe extern "C" fn properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        let filter = c"Pictures (*.png *.webp)";
        for (k, label) in [(c"quiet", c"Picture when quiet"), (c"talk", c"Picture when talking"), (c"talk2", c"Second talking picture (optional)")] {
            (api.obs_properties_add_path)(p, k.as_ptr(), label.as_ptr(), obs::OBS_PATH_FILE, filter.as_ptr(), std::ptr::null());
        }
        let l = (api.obs_properties_add_list)(p, c"mic".as_ptr(), c"Microphone".as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_STRING);
        (api.obs_property_list_add_string)(l, c"Automatic".as_ptr(), c"".as_ptr());
        for (n, _) in audio_sources() {
            (api.obs_property_list_add_string)(l, n.as_ptr(), n.as_ptr());
        }
        (api.obs_properties_add_int_slider)(p, c"threshold".as_ptr(), c"Talking starts at (dB, lower = more sensitive)".as_ptr(), -60, -10, 1);
        (api.obs_properties_add_bool)(p, c"bounce".as_ptr(), c"Small hop when you start talking".as_ptr());
        p
    })
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn tick(data: *mut c_void, _: f32) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut st) = s.state.lock() else { return };
        let now = Instant::now();
        // find the microphone, and again every few seconds in case it was added, removed or renamed
        if st.looked.map_or(true, |t| now.duration_since(t).as_secs() >= 3) {
            st.looked = Some(now);
            let want = if st.look.mic.is_empty() {
                audio_sources().into_iter().find(|a| a.1).map(|a| a.0)
            } else {
                CString::new(st.look.mic.clone()).ok()
            };
            let keep = matches!((&st.mic, &want), (Some(m), Some(w)) if m.name == *w && m.alive());
            if !keep {
                if let Some(old) = st.mic.take() {
                    old.detach(&s.level);
                }
                st.mic = want.and_then(|n| Mic::attach(&n, &s.level));
            }
        }
        let peak = f32::from_bits(s.level.0.swap(0, Ordering::Relaxed));
        if peak > 0.0 && 20.0 * peak.log10() >= st.look.threshold as f32 {
            if st.loud_at.map_or(true, |t| now.duration_since(t).as_millis() > 150) {
                st.talking_since = now;
            }
            st.loud_at = Some(now);
        }
        let since = st.loud_at.map_or(u64::MAX, |t| now.duration_since(t).as_millis() as u64);
        st.show = face(since, now.duration_since(st.talking_since).as_millis() as u64, st.pictures[2].is_some());
    }));
}
unsafe extern "C" fn render(data: *mut c_void, _: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut st) = s.state.lock() else { return };
        let st = &mut *st;
        if st.fresh {
            st.fresh = false;
            for (pm, tex) in st.pictures.iter().zip(st.tex.iter_mut()) {
                match pm {
                    Some(pm) => Tex::upload(tex, pm),
                    None => {
                        if let Some(t) = tex.take() {
                            (obs::api().gs_texture_destroy)(t.tex);
                        }
                    }
                }
            }
        }
        // a missing talking picture falls back to the quiet one
        let t = st.tex[st.show].as_ref().or(st.tex[0].as_ref());
        if let Some(t) = t {
            let ms = st.talking_since.elapsed().as_millis() as f32;
            let hop = if st.look.bounce && st.show != 0 && ms < 160.0 { (ms / 160.0 * std::f32::consts::PI).sin() * t.h as f32 * 0.03 } else { 0.0 };
            // bottoms line up, so pictures of different heights stay on the floor
            let tall = st.tex.iter().flatten().map(|t| t.h).max().unwrap_or(t.h);
            crate::draw_texture(t, 0.0, (tall - t.h) as f32 - hop);
        }
    }));
}

pub fn register() {
    crate::register_source(c"floppa_talking_picture", obs::OBS_ICON_TYPE_IMAGE, crate::Calls {
        name, create, destroy, width, height, defaults, properties, update, tick, render,
    });
}

#[cfg(test)]
mod tests {
    use super::face;
    #[test]
    fn faces() {
        assert_eq!(face(151, 0, true), 0);
        assert_eq!(face(0, 0, true), 1);
        assert_eq!(face(0, 130, true), 2);
        assert_eq!(face(0, 130, false), 1);
    }
}
