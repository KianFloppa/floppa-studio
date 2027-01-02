//! The few libobs functions this module uses, looked up at load time in the libobs that Floppa Studio already has
//! loaded (obs.dll / libobs.so.0). Nothing is linked at build time, so the module builds without OBS's build files.
//! Types and numbers are copied from OBS 33.0.3's headers (obs-source.h, obs.h, graphics/graphics.h).
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::OnceLock;

pub type obs_source_t = c_void;
pub type obs_data_t = c_void;
pub type gs_effect_t = c_void;
pub type gs_eparam_t = c_void;
pub type gs_texture_t = c_void;
pub type obs_properties_t = c_void;
pub type obs_property_t = c_void;
/// proc_handler_proc_t (data, calldata)
pub type ProcCb = unsafe extern "C" fn(*mut c_void, *mut c_void);
/// obs_property_clicked_t (the last argument is the source's own data)
pub type ClickedCb = unsafe extern "C" fn(*mut obs_properties_t, *mut obs_property_t, *mut c_void) -> bool;

pub const OBS_SOURCE_AUDIO: u32 = 1 << 1;
pub const OBS_COMBO_TYPE_LIST: c_int = 2;
pub const OBS_COMBO_FORMAT_INT: c_int = 1;
pub const SPEAKERS_STEREO: c_int = 2;
pub const AUDIO_FORMAT_FLOAT: c_int = 4;
pub const OBS_GROUP_NORMAL: c_int = 1;
pub const OBS_TEXT_INFO: c_int = 3;
pub const OBS_TEXT_DEFAULT: c_int = 0;
pub const OBS_ICON_TYPE_TEXT: c_int = 8;

/// struct obs_source_audio (obs.h), MAX_AV_PLANES = 8
#[repr(C)]
pub struct obs_source_audio {
    pub data: [*const u8; 8],
    pub frames: u32,
    pub speakers: c_int,
    pub format: c_int,
    pub samples_per_sec: u32,
    pub timestamp: u64,
}

// enum values (graphics.h, obs.h, obs-source.h)
pub const GS_RGBA: c_int = 3;
pub const GS_DYNAMIC: u32 = 1 << 1;
pub const GS_BLEND_ONE: c_int = 1;
pub const GS_BLEND_INVSRCALPHA: c_int = 5;
pub const OBS_EFFECT_DEFAULT: c_int = 0;
pub const OBS_SOURCE_TYPE_INPUT: c_int = 0;
pub const OBS_SOURCE_VIDEO: u32 = 1 << 0;
pub const OBS_SOURCE_CUSTOM_DRAW: u32 = 1 << 3;
pub const OBS_SOURCE_CAP_DISABLED: u32 = 1 << 10;
pub const OBS_ICON_TYPE_BROWSER: c_int = 12;
pub const OBS_ICON_TYPE_IMAGE: c_int = 1;
pub const OBS_COMBO_FORMAT_STRING: c_int = 3;
pub const OBS_PATH_FILE: c_int = 0;
/// struct audio_data (media-io/audio-io.h): float planes
#[repr(C)]
pub struct audio_data {
    pub data: [*const u8; 8],
    pub frames: u32,
    pub timestamp: u64,
}
pub type AudioCb = unsafe extern "C" fn(*mut c_void, *mut obs_source_t, *const audio_data, bool);
pub type EnumCb = unsafe extern "C" fn(*mut c_void, *mut obs_source_t) -> bool;
pub const LOG_INFO: c_int = 300;
/// MAKE_SEMANTIC_VERSION(33, 0, 3): the libobs this module is made for
pub const LIBOBS_API_VER: u32 = (33 << 24) | 3;

type Fp = Option<unsafe extern "C" fn()>;

/// struct obs_source_info of OBS 33, up to icon_type. OBS copies only `size` bytes (obs_register_source_s), so the
/// fields after icon_type stay empty, as for a plugin built against an older libobs.
#[repr(C)]
pub struct obs_source_info {
    pub id: *const c_char,
    pub type_: c_int,
    pub output_flags: u32,
    pub get_name: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub create: Option<unsafe extern "C" fn(*mut obs_data_t, *mut obs_source_t) -> *mut c_void>,
    pub destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub get_width: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
    pub get_height: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
    pub get_defaults: Option<unsafe extern "C" fn(*mut obs_data_t)>,
    pub get_properties: Option<unsafe extern "C" fn(*mut c_void) -> *mut obs_properties_t>,
    pub update: Option<unsafe extern "C" fn(*mut c_void, *mut obs_data_t)>,
    pub activate: Fp,
    pub deactivate: Fp,
    pub show: Fp,
    pub hide: Fp,
    pub video_tick: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    pub video_render: Option<unsafe extern "C" fn(*mut c_void, *mut gs_effect_t)>,
    pub filter_video: Fp,
    pub filter_audio: Fp,
    pub enum_active_sources: Fp,
    pub save: Fp,
    pub load: Fp,
    pub mouse_click: Fp,
    pub mouse_move: Fp,
    pub mouse_wheel: Fp,
    pub focus: Fp,
    pub key_click: Fp,
    pub filter_remove: Fp,
    pub type_data: *mut c_void,
    pub free_type_data: Fp,
    pub audio_render: Fp,
    pub enum_all_sources: Fp,
    pub transition_start: Fp,
    pub transition_stop: Fp,
    pub get_defaults2: Fp,
    pub get_properties2: Fp,
    pub audio_mix: Fp,
    pub icon_type: c_int,
}

/// struct obs_video_info (obs.h)
#[repr(C)]
#[derive(Default)]
pub struct obs_video_info {
    pub graphics_module: usize,
    pub fps_num: u32,
    pub fps_den: u32,
    pub base_width: u32,
    pub base_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub output_format: c_int,
    pub adapter: u32,
    pub gpu_conversion: bool,
    pub colorspace: c_int,
    pub range: c_int,
    pub scale_type: c_int,
}

macro_rules! api {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Api { $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Api {
            fn load(lib: &libloading::Library) -> Result<Api, String> {
                unsafe {
                    Ok(Api { $($name: *lib
                        .get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(concat!(stringify!($name), "\0").as_bytes())
                        .map_err(|e| format!("{}: {e}", stringify!($name)))?,)* })
                }
            }
        }
    };
}

api! {
    obs_register_source_s: fn(*const obs_source_info, usize);
    obs_get_video_info: fn(*mut obs_video_info) -> bool;
    obs_enter_graphics: fn();
    obs_leave_graphics: fn();
    obs_get_base_effect: fn(c_int) -> *mut gs_effect_t;
    gs_effect_get_param_by_name: fn(*const gs_effect_t, *const c_char) -> *mut gs_eparam_t;
    gs_effect_set_texture: fn(*mut gs_eparam_t, *mut gs_texture_t);
    gs_effect_loop: fn(*mut gs_effect_t, *const c_char) -> bool;
    gs_texture_create: fn(u32, u32, c_int, u32, *const *const u8, u32) -> *mut gs_texture_t;
    gs_texture_set_image: fn(*mut gs_texture_t, *const u8, u32, bool);
    gs_texture_destroy: fn(*mut gs_texture_t);
    gs_draw_sprite: fn(*mut gs_texture_t, u32, u32, u32);
    gs_matrix_push: fn();
    gs_matrix_pop: fn();
    gs_matrix_translate3f: fn(f32, f32, f32);
    gs_matrix_scale3f: fn(f32, f32, f32);
    gs_blend_state_push: fn();
    gs_blend_state_pop: fn();
    gs_framebuffer_srgb_enabled: fn() -> bool;
    gs_enable_framebuffer_srgb: fn(bool);
    gs_blend_function: fn(c_int, c_int);
    gs_enable_blending: fn(bool);
    obs_source_get_settings: fn(*const obs_source_t) -> *mut obs_data_t;
    obs_source_update: fn(*mut obs_source_t, *mut obs_data_t);
    obs_data_release: fn(*mut obs_data_t);
    obs_data_set_string: fn(*mut obs_data_t, *const c_char, *const c_char);
    obs_properties_add_group: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int, *mut obs_properties_t) -> *mut obs_property_t;
    obs_properties_create: fn() -> *mut obs_properties_t;
    obs_properties_get_parent: fn(*mut obs_properties_t) -> *mut obs_properties_t;
    obs_property_set_visible: fn(*mut obs_property_t, bool);
    obs_property_name: fn(*mut obs_property_t) -> *const c_char;
    obs_data_set_int: fn(*mut obs_data_t, *const c_char, i64);
    obs_data_set_bool: fn(*mut obs_data_t, *const c_char, bool);
    obs_properties_add_int_slider: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int, c_int, c_int) -> *mut obs_property_t;
    obs_properties_add_list: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int, c_int) -> *mut obs_property_t;
    obs_property_list_add_int: fn(*mut obs_property_t, *const c_char, i64) -> usize;
    obs_data_has_user_value: fn(*mut obs_data_t, *const c_char) -> bool;
    obs_properties_get: fn(*mut obs_properties_t, *const c_char) -> *mut obs_property_t;
    obs_property_set_description: fn(*mut obs_property_t, *const c_char);
    obs_module_get_config_path: fn(*mut c_void, *const c_char) -> *mut c_char;
    bfree: fn(*mut c_void);
    obs_get_proc_handler: fn() -> *mut c_void;
    proc_handler_add: fn(*mut c_void, *const c_char, ProcCb, *mut c_void);
    calldata_get_string: fn(*const c_void, *const c_char, *mut *const c_char) -> bool;
    calldata_set_data: fn(*mut c_void, *const c_char, *const c_void, usize);
    obs_properties_add_button: fn(*mut obs_properties_t, *const c_char, *const c_char, ClickedCb) -> *mut obs_property_t;
    obs_data_get_int: fn(*mut obs_data_t, *const c_char) -> i64;
    obs_data_get_string: fn(*mut obs_data_t, *const c_char) -> *const c_char;
    obs_data_set_default_int: fn(*mut obs_data_t, *const c_char, i64);
    obs_data_get_bool: fn(*mut obs_data_t, *const c_char) -> bool;
    obs_properties_add_int: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int, c_int, c_int) -> *mut obs_property_t;
    obs_properties_add_bool: fn(*mut obs_properties_t, *const c_char, *const c_char) -> *mut obs_property_t;
    obs_data_set_default_bool: fn(*mut obs_data_t, *const c_char, bool);
    obs_properties_add_text: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int) -> *mut obs_property_t;
    obs_source_output_audio: fn(*mut obs_source_t, *const obs_source_audio);
    os_gettime_ns: fn() -> u64;
    obs_live_delay_now: fn(*mut u32, *mut u64) -> bool; // ours: libobs/floppa-delay.c (patches/obs/0042)
    obs_data_set_default_string: fn(*mut obs_data_t, *const c_char, *const c_char);
    obs_properties_add_path: fn(*mut obs_properties_t, *const c_char, *const c_char, c_int, *const c_char, *const c_char) -> *mut obs_property_t;
    obs_property_list_add_string: fn(*mut obs_property_t, *const c_char, *const c_char) -> usize;
    obs_enum_sources: fn(EnumCb, *mut c_void);
    obs_source_get_output_flags: fn(*const obs_source_t) -> u32;
    obs_source_get_name: fn(*const obs_source_t) -> *const c_char;
    obs_source_get_id: fn(*const obs_source_t) -> *const c_char;
    obs_get_source_by_name: fn(*const c_char) -> *mut obs_source_t;
    obs_source_release: fn(*mut obs_source_t);
    obs_source_get_weak_source: fn(*mut obs_source_t) -> *mut c_void;
    obs_weak_source_get_source: fn(*mut c_void) -> *mut obs_source_t;
    obs_weak_source_references_source: fn(*mut c_void, *mut obs_source_t) -> bool;
    obs_weak_source_release: fn(*mut c_void);
    obs_source_add_audio_capture_callback: fn(*mut obs_source_t, AudioCb, *mut c_void);
    obs_source_remove_audio_capture_callback: fn(*mut obs_source_t, AudioCb, *mut c_void);
}

/// blog(level, format, ...) is variadic, so it is looked up on its own
type Blog = unsafe extern "C" fn(c_int, *const c_char, ...);

struct Loaded {
    api: Api,
    blog: Blog,
    _lib: libloading::Library,
}

static OBS: OnceLock<Loaded> = OnceLock::new();

/// Looks up libobs (already loaded by Floppa Studio). Called once from obs_module_load.
pub fn init() -> Result<(), String> {
    if OBS.get().is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    let lib = libloading::os::windows::Library::open_already_loaded("obs.dll").map(libloading::Library::from);
    #[cfg(not(windows))]
    let lib = Ok::<_, libloading::Error>(libloading::Library::from(libloading::os::unix::Library::this()));
    let lib = lib.map_err(|e| format!("libobs not found: {e}"))?;
    let api = Api::load(&lib)?;
    let blog = unsafe { *lib.get::<Blog>(b"blog\0").map_err(|e| format!("blog: {e}"))? };
    let _ = OBS.set(Loaded { api, blog, _lib: lib });
    Ok(())
}

pub fn api() -> &'static Api {
    &OBS.get().expect("obs::init ran in obs_module_load").api
}

pub fn log(level: c_int, text: &str) {
    if let Some(l) = OBS.get() {
        let msg = CString::new(format!("[floppa-native] {text}").replace('\0', " ")).unwrap_or_default();
        unsafe { (l.blog)(level, c"%s".as_ptr(), msg.as_ptr()) };
    }
}

/// The main canvas size (what the source is as big as, like the browser source it replaces)
pub fn canvas_size() -> (u32, u32) {
    let mut ovi = obs_video_info::default();
    if OBS.get().is_some() && unsafe { (api().obs_get_video_info)(&mut ovi) } && ovi.base_width > 0 {
        (ovi.base_width, ovi.base_height)
    } else {
        (1920, 1080)
    }
}
