//! "Input overlay (native)": the keys (and mouse) you press, drawn like the input-overlay plugin with the layouts and
//! pictures of input-overlay by univrsal (GPL-2.0, overlay/CREDITS.txt), built into the module: no files to pick.
use crate::{input, obs, Tex};
use std::ffi::{c_char, c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

macro_rules! file { ($f:literal) => { include_bytes!(concat!("../overlay/", $f)) } }

/// (name in the list, layout, picture)
pub const LAYOUTS: &[(&CStr, &[u8], &[u8])] = &[
    (c"WASD (full)", file!("wasd-full.json"), file!("wasd.png")),
    (c"WASD (minimal)", file!("wasd-minimal.json"), file!("wasd.png")),
    (c"WASD (Valorant)", file!("wasd-valorant.json"), file!("wasd.png")),
    (c"WASD (Valorant, small)", file!("wasd-valorant-micro.json"), file!("wasd.png")),
    (c"WASD and numbers", file!("wasd-extended-numeric.json"), file!("wasd-extended-numeric.png")),
    (c"YGHJ", file!("yghj-minimal.json"), file!("yghj-minimal.png")),
];
/// mouse choices 1.. (0 = no mouse)
const MICE: [&[u8]; 3] = [file!("mouse-no-movement.json"), file!("mouse-dot.json"), file!("mouse-arrow.json")];
const YELLOW: [i32; 3] = [255, 250, 87];
/// pressed colors, 0 = the original yellow
const COLORS: [[i32; 3]; 6] = [YELLOW, [255, 45, 45], [50, 225, 90], [40, 130, 255], [175, 70, 255], [225, 225, 235]];
const GAP: u32 = 30;

/// The layouts' key codes to Windows virtual keys
fn vk(code: u64) -> u16 {
    match code {
        32..=41 => b'0' as u16 + (code - 32) as u16,
        48..=73 => b'A' as u16 + (code - 48) as u16,
        46 => 0x09,
        83 => 0x20,
        107 => 0x26,
        108 => 0x25,
        109 => 0x27,
        110 => 0x28,
        144 => 0xA0,
        146 => 0xA2,
        148 => 0xA4,
        _ => 0,
    }
}
fn mouse_vk(code: u64) -> u16 {
    match code { 1 => 0x01, 2 => 0x02, 3 => 0x04, 4 => 0x05, 5 => 0x06, _ => 0 }
}

enum Kind { Plain, Key(u16), Wheel, Move { arrow: bool, radius: f32 } }
struct Element {
    kind: Kind,
    x: f32,
    y: f32,
    z: i64,
    /// keys: normal, pressed. wheel: normal, middle, up, down
    sprites: Vec<Pixmap>,
}
pub struct Part { elements: Vec<Element>, pub w: u32, pub h: u32 }

fn load_png(bytes: &[u8]) -> Option<Pixmap> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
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

fn crop(src: &Pixmap, x: u32, y: u32, w: u32, h: u32) -> Option<Pixmap> {
    let r = tiny_skia::IntRect::from_xywh(x as i32, y as i32, w, h)?;
    src.as_ref().clone_rect(r)
}

/// yellow pixels (the pressed look) in another color; outlines and letters stay
fn recolor(pm: &mut Pixmap, to: [i32; 3]) {
    if to == YELLOW {
        return;
    }
    for p in pm.data_mut().chunks_exact_mut(4) {
        let a = p[3] as i32;
        if a == 0 {
            continue;
        }
        // how yellow this pixel is, 0..256
        let diff = (p[1] as i32 - p[2] as i32) * 255 / a;
        let t = (diff * 256 / (YELLOW[1] - YELLOW[2])).clamp(0, 256);
        if t == 0 {
            continue;
        }
        for i in 0..3 {
            p[i] = (p[i] as i32 + (to[i] - YELLOW[i]) * t / 256 * a / 255).clamp(0, a) as u8;
        }
    }
}

impl Part {
    pub fn load(json: &[u8], png: &[u8], color: [i32; 3]) -> Option<Part> {
        let d: serde_json::Value = serde_json::from_slice(json).ok()?;
        let sheet = load_png(png)?;
        let num = |v: &serde_json::Value| v.as_u64().unwrap_or(0) as u32;
        let mut elements = Vec::new();
        for e in d.get("elements")?.as_array()? {
            let m = &e["mapping"];
            let (x, y, w, h) = (num(&m[0]), num(&m[1]), num(&m[2]), num(&m[3]));
            let code = e["code"].as_u64().unwrap_or(0);
            let (kind, rects) = match e["type"].as_u64().unwrap_or(0) {
                1 => (Kind::Key(vk(code)), vec![(x, y), (x, y + h + 3)]),
                3 => (Kind::Key(mouse_vk(code)), vec![(x, y), (x, y + h + 3)]),
                4 => (Kind::Wheel, (0..4).map(|i| (x + i * (w + 3), y)).collect()),
                9 => (Kind::Move { arrow: e["mouse_type"].as_u64() == Some(1), radius: num(&e["mouse_radius"]) as f32 }, vec![(x, y)]),
                _ => (Kind::Plain, vec![(x, y)]),
            };
            let mut sprites = rects.iter().map(|&(sx, sy)| crop(&sheet, sx, sy, w, h)).collect::<Option<Vec<_>>>()?;
            for s in sprites.iter_mut().skip(1) {
                recolor(s, color);
            }
            elements.push(Element { kind, x: e["pos"][0].as_f64()? as f32, y: e["pos"][1].as_f64()? as f32, z: e["z_level"].as_i64().unwrap_or(0), sprites });
        }
        elements.sort_by_key(|e| e.z);
        // room for the arrow when it turns (its corners reach past the layout's edge)
        let reach = elements.iter().filter(|e| matches!(e.kind, Kind::Move { arrow: true, .. })).map(|e| {
            let (w, h) = (e.sprites[0].width() as f32, e.sprites[0].height() as f32);
            (e.x + w / 2.0 + (w * w + h * h).sqrt() / 2.0).ceil() as u32
        }).max().unwrap_or(0);
        Some(Part { elements, w: num(&d["overlay_width"]).max(reach), h: num(&d["overlay_height"]) })
    }
}

/// What is shown right now; the picture is only drawn again when this changes
#[derive(Clone, PartialEq, Default)]
pub struct Pressed {
    pub down: Vec<bool>,
    pub wheel: i32,
    /// -100..100
    pub dot: (i32, i32),
    /// degrees
    pub arrow: i32,
}

pub struct Overlay { pub keys: Part, pub mouse: Option<Part> }

impl Overlay {
    pub fn load(layout: usize, mouse: usize, color: usize) -> Option<Overlay> {
        let color = *COLORS.get(color).unwrap_or(&YELLOW);
        let l = LAYOUTS.get(layout).unwrap_or(&LAYOUTS[0]);
        let mouse = match mouse {
            1..=3 => Some(Part::load(MICE[mouse - 1], file!("mouse.png"), color)?),
            _ => None,
        };
        Some(Overlay { keys: Part::load(l.1, l.2, color)?, mouse })
    }
    pub fn size(&self) -> (u32, u32) {
        match &self.mouse {
            Some(m) => (self.keys.w + GAP + m.w, self.keys.h.max(m.h)),
            None => (self.keys.w, self.keys.h),
        }
    }
    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.keys.elements.iter().chain(self.mouse.iter().flat_map(|m| m.elements.iter()))
    }
    /// which of the keys and buttons are down, asked with `is_down`
    pub fn keys_down(&self, is_down: impl Fn(u16) -> bool) -> Vec<bool> {
        self.elements().map(|e| match e.kind { Kind::Key(k) => k != 0 && is_down(k), Kind::Wheel => is_down(0x04), _ => false }).collect()
    }
    pub fn draw(&self, p: &Pressed) -> Option<Pixmap> {
        let (w, h) = self.size();
        let mut out = Pixmap::new(w, h)?;
        let paint = PixmapPaint::default();
        let mut index = 0;
        let parts = [Some((&self.keys, 0.0, h - self.keys.h)), self.mouse.as_ref().map(|m| (m, (self.keys.w + GAP) as f32, h - m.h))];
        for (part, ox, oy) in parts.into_iter().flatten() {
            for e in &part.elements {
                let (mut x, mut y) = (e.x + ox, e.y + oy as f32);
                let mut turn = Transform::identity();
                let down = p.down.get(index).copied().unwrap_or(false);
                index += 1;
                let sprite = match e.kind {
                    Kind::Plain => 0,
                    Kind::Key(_) => down as usize,
                    Kind::Wheel => down as usize,
                    Kind::Move { arrow, radius } => {
                        if arrow {
                            let (cx, cy) = (x + e.sprites[0].width() as f32 / 2.0, y + e.sprites[0].height() as f32 / 2.0);
                            turn = Transform::from_rotate_at(p.arrow as f32, cx, cy);
                        } else {
                            x += radius * p.dot.0 as f32 / 100.0;
                            y += radius * p.dot.1 as f32 / 100.0;
                        }
                        0
                    }
                };
                out.draw_pixmap(x.round() as i32, y.round() as i32, e.sprites[sprite].as_ref(), &paint, turn, None);
                if let Kind::Wheel = e.kind {
                    if p.wheel != 0 {
                        let s = &e.sprites[if p.wheel > 0 { 2 } else { 3 }];
                        out.draw_pixmap(x as i32, y as i32, s.as_ref(), &paint, turn, None);
                    }
                }
            }
        }
        Some(out)
    }
}

struct State {
    choice: (usize, usize, usize),
    overlay: Option<Overlay>,
    shown: Option<Pressed>,
    dot: (f32, f32),
    arrow: i32,
    pm: Option<Pixmap>,
    tex: Option<Tex>,
}
struct Source { state: Mutex<State> }

unsafe fn choice(settings: *mut c_void) -> (usize, usize, usize) {
    let get = |k: &CStr| (obs::api().obs_data_get_int)(settings, k.as_ptr()).max(0) as usize;
    (get(c"layout"), get(c"mouse"), get(c"color"))
}
unsafe extern "C" fn name(_: *mut c_void) -> *const c_char {
    c"Input overlay (native)".as_ptr()
}
unsafe extern "C" fn create(settings: *mut c_void, _: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let c = choice(settings);
        let state = State { choice: c, overlay: Overlay::load(c.0, c.1, c.2), shown: None, dot: (0.0, 0.0), arrow: 0, pm: None, tex: None };
        Box::into_raw(Box::new(Source { state: Mutex::new(state) })) as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let c = choice(settings);
        if let Ok(mut st) = s.state.lock() {
            if c != st.choice {
                st.choice = c;
                st.overlay = Overlay::load(c.0, c.1, c.2);
                st.shown = None;
            }
        }
    }));
}
unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() { return }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = Box::from_raw(data as *mut Source);
        let api = obs::api();
        (api.obs_enter_graphics)();
        if let Ok(mut st) = s.state.lock() {
            if let Some(t) = st.tex.take() {
                (api.gs_texture_destroy)(t.tex);
            }
        }
        (api.obs_leave_graphics)();
    }));
}
unsafe extern "C" fn width(data: *mut c_void) -> u32 {
    if data.is_null() { return 0 }
    (*(data as *const Source)).state.lock().ok().and_then(|s| s.overlay.as_ref().map(|o| o.size().0)).unwrap_or(0)
}
unsafe extern "C" fn height(data: *mut c_void) -> u32 {
    if data.is_null() { return 0 }
    (*(data as *const Source)).state.lock().ok().and_then(|s| s.overlay.as_ref().map(|o| o.size().1)).unwrap_or(0)
}
unsafe extern "C" fn defaults(settings: *mut c_void) {
    for k in [c"layout", c"mouse", c"color"] {
        (obs::api().obs_data_set_default_int)(settings, k.as_ptr(), 0);
    }
}
unsafe extern "C" fn properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        let list = |key: &CStr, label: &CStr, items: &mut dyn Iterator<Item = &CStr>| {
            let l = (api.obs_properties_add_list)(p, key.as_ptr(), label.as_ptr(), obs::OBS_COMBO_TYPE_LIST, obs::OBS_COMBO_FORMAT_INT);
            for (i, n) in items.enumerate() {
                (api.obs_property_list_add_int)(l, n.as_ptr(), i as i64);
            }
        };
        list(c"layout", c"Keys", &mut LAYOUTS.iter().map(|l| l.0));
        list(c"mouse", c"Mouse", &mut [c"No mouse", c"Mouse buttons and wheel", c"Mouse with moving dot", c"Mouse with arrow"].into_iter());
        list(c"color", c"Pressed color", &mut [c"Yellow", c"Red", c"Green", c"Blue", c"Purple", c"White"].into_iter());
        p
    })
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn tick(data: *mut c_void, _: f32) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut st) = s.state.lock() else { return };
        let st = &mut *st;
        let Some(o) = st.overlay.as_ref() else { return };
        let mut p = Pressed { down: o.keys_down(input::down), ..Pressed::default() };
        if o.mouse.is_some() {
            input::start_mouse();
            // the movement since the last frame; several sources each see their own share, one is the normal case
            let (dx, dy) = (input::DX.swap(0, Ordering::Relaxed) as f32, input::DY.swap(0, Ordering::Relaxed) as f32);
            let len = (dx * dx + dy * dy).sqrt();
            let k = if len > 40.0 { 40.0 / len } else { 1.0 };
            st.dot.0 += (dx * k / 40.0 - st.dot.0) * 0.35;
            st.dot.1 += (dy * k / 40.0 - st.dot.1) * 0.35;
            if len > 4.0 {
                st.arrow = dy.atan2(dx).to_degrees() as i32 + 90;
            }
            p.dot = ((st.dot.0 * 100.0).round() as i32, (st.dot.1 * 100.0).round() as i32);
            p.arrow = st.arrow;
            if input::now_ms().saturating_sub(input::WHEEL_AT.load(Ordering::Relaxed)) < 150 {
                p.wheel = input::WHEEL_DIR.load(Ordering::Relaxed);
            }
        }
        if st.shown.as_ref() != Some(&p) {
            st.pm = o.draw(&p);
            st.shown = Some(p);
        }
    }));
}
unsafe extern "C" fn render(data: *mut c_void, _: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut st) = s.state.lock() else { return };
        let st = &mut *st;
        if let Some(pm) = st.pm.take() {
            Tex::upload(&mut st.tex, &pm);
        }
        if let Some(t) = st.tex.as_ref() {
            crate::draw_texture(t, 0.0, 0.0);
        }
    }));
}

pub fn register() {
    crate::register_source(c"floppa_input_overlay", obs::OBS_ICON_TYPE_IMAGE, crate::Calls {
        name, create, destroy, width, height, defaults, properties, update, tick, render,
    });
}
