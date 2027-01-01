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
        1 => 0x1B,
        2..=25 => 0x70 + (code - 2) as u16,
        32 => 0xC0,
        33..=41 => b'1' as u16 + (code - 33) as u16,
        42 => b'0' as u16,
        43 => 0xBD,
        44 => 0xBB,
        45 => 0x08,
        46 => 0x09,
        47 => 0x14,
        48..=73 => b'A' as u16 + (code - 48) as u16,
        74 => 0xDB,
        75 => 0xDD,
        76 => 0xDC,
        77 => 0xBA,
        78 => 0xDE,
        79 | 129 => 0x0D,
        80 => 0xBC,
        81 => 0xBE,
        82 => 0xBF,
        83 => 0x20,
        84 => 0xE2,
        96 => 0x2C,
        97 => 0x91,
        98 => 0x13,
        101 => 0x2D,
        102 => 0x2E,
        103 => 0x24,
        104 => 0x23,
        105 => 0x21,
        106 => 0x22,
        107 => 0x26,
        108 => 0x25,
        109 => 0x27,
        110 => 0x28,
        112 => 0x90,
        113..=121 => 0x61 + (code - 113) as u16,
        122 => 0x60,
        124 => 0x6F,
        125 => 0x6A,
        126 => 0x6D,
        128 => 0x6B,
        130 => 0x6E,
        144 => 0xA0,
        145 => 0xA1,
        146 => 0xA2,
        147 => 0xA3,
        148 => 0xA4,
        149 => 0xA5,
        150 => 0x5B,
        151 => 0x5C,
        152 => 0x5D,
        _ => 0,
    }
}
/// Layout files from before version 508 of the plugin have other key codes: (old, new), the plugin's own list
const OLD_CODES: &[(u64, u64)] = &[
    (0x0001, 1), (0x003b, 2), (0x003c, 3), (0x003d, 4), (0x003e, 5), (0x003f, 6), (0x0040, 7), (0x0041, 8), (0x0042, 9),
    (0x0043, 10), (0x0044, 11), (0x0057, 12), (0x0058, 13), (0x005b, 14), (0x005c, 15), (0x005d, 16), (0x0063, 17), (0x0064, 18),
    (0x0065, 19), (0x0066, 20), (0x0067, 21), (0x0068, 22), (0x0069, 23), (0x006a, 24), (0x006b, 25), (0x0002, 33), (0x0003, 34),
    (0x0004, 35), (0x0005, 36), (0x0006, 37), (0x0007, 38), (0x0008, 39), (0x0009, 40), (0x000a, 41), (0x000b, 42), (0x000c, 43),
    (0x000d, 44), (0x000e, 45), (0x000f, 46), (0x003a, 47), (0x001e, 48), (0x0030, 49), (0x002e, 50), (0x0020, 51), (0x0012, 52),
    (0x0021, 53), (0x0022, 54), (0x0023, 55), (0x0017, 56), (0x0024, 57), (0x0025, 58), (0x0026, 59), (0x0032, 60), (0x0031, 61),
    (0x0018, 62), (0x0019, 63), (0x0010, 64), (0x0013, 65), (0x001f, 66), (0x0014, 67), (0x0016, 68), (0x002f, 69), (0x0011, 70),
    (0x002d, 71), (0x0015, 72), (0x002c, 73), (0x001a, 74), (0x001b, 75), (0x002b, 76), (0x0027, 77), (0x0028, 78), (0x001c, 79),
    (0x0033, 80), (0x0034, 81), (0x0035, 82), (0x0039, 83), (0x0046, 97), (0x0e45, 98), (0x0e52, 101), (0x0e53, 102),
    (0x0e47, 103), (0x0e4f, 104), (0x0e49, 105), (0x0e51, 106), (0xe048, 107), (0xe04b, 108), (0xe04d, 109), (0xe050, 110),
    (0x0045, 112), (0x0e35, 124), (0x0037, 125), (0x004a, 126), (0x0e0d, 127), (0x004e, 128), (0x0e1c, 129), (0x0053, 130),
    (0x004f, 113), (0x0050, 114), (0x0051, 115), (0x004b, 116), (0x004c, 117), (0x004d, 118), (0x0047, 119), (0x0048, 120),
    (0x0049, 121), (0x0052, 122), (0xee00, 123), (0x002a, 144), (0x0036, 145), (0x001d, 146), (0x0e1d, 147), (0x0038, 148),
    (0x0e38, 149), (0x0e5b, 150), (0x0e5c, 151), (0x0e5d, 152), (0xe05e, 160), (0xe05f, 161), (0xe063, 0), (0xe022, 162),
    (0xe024, 163), (0xe010, 164), (0xe019, 165), (0xe06d, 166), (0xe02c, 167), (0xe020, 168), (0xe030, 170), (0xe02e, 169),
    (0xe06c, 177), (0xe021, 176), (0xe065, 178), (0xe032, 179), (0xe06a, 180), (0xe069, 181), (0xe068, 182), (0xe067, 183),
    (0xe066, 184), (0x0070, 193), (0x0073, 207), (0x0079, 200), (0x007b, 194), (0x007d, 209), (0x0077, 0), (0x007e, 131),
    (0x0029, 32), (0x0e37, 96), (0x0e46, 84), (0xe04c, 123),
];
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
        let old = d["version"].as_f64().unwrap_or(0.0) < 508.0;
        let mut elements = Vec::new();
        for e in d.get("elements")?.as_array()? {
            let m = &e["mapping"];
            let (x, y, w, h) = (num(&m[0]), num(&m[1]), num(&m[2]), num(&m[3]));
            let mut code = e["code"].as_u64().unwrap_or(0);
            if old && e["type"].as_u64() == Some(1) { code = OLD_CODES.iter().find(|c| c.0 == code).map_or(code, |c| c.1) }
            let (kind, rects) = match e["type"].as_u64().unwrap_or(0) {
                1 => (Kind::Key(vk(code)), vec![(x, y), (x, y + h + 3)]),
                3 => (Kind::Key(mouse_vk(code)), vec![(x, y), (x, y + h + 3)]),
                4 => (Kind::Wheel, (0..4).map(|i| (x + i * (w + 3), y)).collect()),
                9 => (Kind::Move { arrow: e["mouse_type"].as_u64() == Some(1), radius: num(&e["mouse_radius"]) as f32 }, vec![(x, y)]),
                _ => (Kind::Plain, vec![(x, y)]),
            };
            // a part that lies outside of the picture is left out
            let Some(mut sprites) = rects.iter().map(|&(sx, sy)| crop(&sheet, sx, sy, w, h)).collect::<Option<Vec<_>>>() else { continue };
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

/// Settings of the old input-overlay plugin's source, which is not in Floppa Studio any more (0.9.3)
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Files { pub picture: String, pub layout: String }

impl Overlay {
    /// What the old plugin would show: the person's own files. Files that are gone (or none picked): the layout of the same name
    /// if there is one here, else the normal one. Controller parts are drawn but don't react.
    pub fn from_files(f: &Files) -> Option<Overlay> {
        let small = |p: &str| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() < 50_000_000);
        if small(&f.picture) && small(&f.layout) {
            if let (Ok(json), Ok(png)) = (std::fs::read(&f.layout), std::fs::read(&f.picture)) {
                if let Some(keys) = Part::load(&json, &png, YELLOW).filter(|p| (1..=8192).contains(&p.w) && (1..=8192).contains(&p.h)) { return Some(Overlay { keys, mouse: None }) }
            }
        }
        if f.layout.is_empty() && f.picture.is_empty() { return None } // it was empty before as well
        let file = f.layout.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
        let (json, png): (&[u8], &[u8]) = match file.trim_end_matches(".json") {
            "mouse-no-movement" => (MICE[0], file!("mouse.png")),
            "mouse-arrow" => (MICE[2], file!("mouse.png")),
            n if n.starts_with("mouse") => (MICE[1], file!("mouse.png")),
            n => {
                let i = ["wasd-full", "wasd-minimal", "wasd-valorant", "wasd-valorant-micro", "wasd-extended-numeric", "yghj-minimal"].iter().position(|l| *l == n).unwrap_or(0);
                (LAYOUTS[i].1, LAYOUTS[i].2)
            }
        };
        Some(Overlay { keys: Part::load(json, png, YELLOW)?, mouse: None })
    }
    /// does anything in it need the wheel or the movement?
    pub fn needs_mouse(&self) -> bool { self.elements().any(|e| matches!(e.kind, Kind::Wheel | Kind::Move { .. })) }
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

#[derive(Clone, PartialEq)]
enum Choice { Built(usize, usize, usize), Files(Files) }
impl Choice {
    fn load(&self) -> Option<Overlay> { match self { Choice::Built(l, m, c) => Overlay::load(*l, *m, *c), Choice::Files(f) => Overlay::from_files(f) } }
}

struct State {
    choice: Choice,
    overlay: Option<Overlay>,
    shown: Option<Pressed>,
    dot: (f32, f32),
    arrow: i32,
    pm: Option<Pixmap>,
    tex: Option<Tex>,
}
struct Source { state: Mutex<State>, old: bool }

unsafe fn choice(settings: *mut c_void, old: bool) -> Choice {
    let text = |k: &CStr| { let p = (obs::api().obs_data_get_string)(settings, k.as_ptr()); if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } };
    let f = Files { picture: text(c"io.overlay_image"), layout: text(c"io.layout_file") };
    // scenes brought over to Linux still have these in the new source, where they mean nothing
    if old { return Choice::Files(f) }
    let get = |k: &CStr| (obs::api().obs_data_get_int)(settings, k.as_ptr()).max(0) as usize;
    Choice::Built(get(c"layout"), get(c"mouse"), get(c"color"))
}
unsafe extern "C" fn name(_: *mut c_void) -> *const c_char {
    c"Input overlay (native)".as_ptr()
}
unsafe extern "C" fn create(settings: *mut c_void, _: *mut c_void) -> *mut c_void { make(settings, false) }
unsafe extern "C" fn create_old(settings: *mut c_void, _: *mut c_void) -> *mut c_void { make(settings, true) }
unsafe fn make(settings: *mut c_void, old: bool) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let c = choice(settings, old);
        let state = State { overlay: c.load(), choice: c, shown: None, dot: (0.0, 0.0), arrow: 0, pm: None, tex: None };
        Box::into_raw(Box::new(Source { state: Mutex::new(state), old })) as *mut c_void
    }))
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn update(data: *mut c_void, settings: *mut c_void) {
    if data.is_null() { return }
    let s = &*(data as *const Source);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let c = choice(settings, s.old);
        if let Ok(mut st) = s.state.lock() {
            if c != st.choice {
                st.overlay = c.load();
                st.choice = c;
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
        if o.needs_mouse() {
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

/// The old plugin's source: two files instead of lists
unsafe extern "C" fn old_properties(_: *mut c_void) -> *mut c_void {
    catch_unwind(|| {
        let api = obs::api();
        let p = (api.obs_properties_create)();
        (api.obs_properties_add_path)(p, c"io.overlay_image".as_ptr(), c"Overlay picture".as_ptr(), obs::OBS_PATH_FILE, c"Pictures (*.png *.jpg *.jpeg)".as_ptr(), std::ptr::null());
        (api.obs_properties_add_path)(p, c"io.layout_file".as_ptr(), c"Layout file".as_ptr(), obs::OBS_PATH_FILE, c"Layouts (*.json)".as_ptr(), std::ptr::null());
        p
    })
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn old_name(_: *mut c_void) -> *const c_char { c"Input overlay (own files)".as_ptr() }

pub fn register() {
    // scenes made with the plugin keep working. It isn't offered for new sources
    crate::register_hidden_source(c"input-overlay", obs::OBS_ICON_TYPE_IMAGE, crate::Calls {
        name: old_name, create: create_old, destroy, width, height, defaults, properties: old_properties, update, tick, render,
    });
    crate::register_source(c"floppa_input_overlay", obs::OBS_ICON_TYPE_IMAGE, crate::Calls {
        name, create, destroy, width, height, defaults, properties, update, tick, render,
    });
}
