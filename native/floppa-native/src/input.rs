//! What is pressed, for the input overlay. Keys and buttons are asked for once per frame (no keyboard or mouse hook);
//! the wheel and mouse movement come from Windows raw input on a small thread of their own. Nothing is stored or sent.
use std::sync::atomic::{AtomicI32, AtomicU64};

pub static DX: AtomicI32 = AtomicI32::new(0);
pub static DY: AtomicI32 = AtomicI32::new(0);
/// +1 up, -1 down, and when (ms since the module started)
pub static WHEEL_DIR: AtomicI32 = AtomicI32::new(0);
pub static WHEEL_AT: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> u64 {
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1000
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[repr(C)]
    struct Device { page: u16, usage: u16, flags: u32, target: *mut c_void }
    #[repr(C)]
    struct Msg { hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize, time: u32, x: i32, y: i32, private: u32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32,
                           parent: isize, menu: isize, inst: isize, param: *const c_void) -> *mut c_void;
        fn RegisterRawInputDevices(d: *const Device, n: u32, size: u32) -> i32;
        fn GetRawInputData(input: isize, cmd: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32;
        fn GetMessageW(m: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
    }
    pub fn down(vk: u16) -> bool {
        unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
    }
    pub fn start_mouse() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            std::thread::spawn(|| unsafe {
                let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
                // HWND_MESSAGE (-3): a window that only receives messages
                let w = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, -3, 0, 0, std::ptr::null());
                // usage 1/2 = mouse, RIDEV_INPUTSINK: also while a game is in front
                let d = Device { page: 1, usage: 2, flags: 0x100, target: w };
                if w.is_null() || RegisterRawInputDevices(&d, 1, std::mem::size_of::<Device>() as u32) == 0 {
                    return;
                }
                let mut m: Msg = std::mem::zeroed();
                while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                    if m.message == 0x00ff {
                        let mut buf = [0u64; 16];
                        let mut size = std::mem::size_of_val(&buf) as u32;
                        let header = 8 + 2 * std::mem::size_of::<usize>() as u32;
                        let got = GetRawInputData(m.lparam, 0x1000_0003, buf.as_mut_ptr().cast(), &mut size, header);
                        let p = buf.as_ptr().cast::<u8>();
                        if got != u32::MAX && *p.cast::<u32>() == 0 {
                            let r = p.add(header as usize);
                            let flags = *r.add(4).cast::<u16>();
                            if flags & 0x0400 != 0 { // RI_MOUSE_WHEEL (0x0800 is sideways)
                                WHEEL_DIR.store((*r.add(6).cast::<i16>()).signum() as i32, Ordering::Relaxed);
                                WHEEL_AT.store(now_ms(), Ordering::Relaxed);
                            }
                            // relative movement only
                            if *r.cast::<u16>() & 1 == 0 {
                                DX.fetch_add(*r.add(12).cast::<i32>(), Ordering::Relaxed);
                                DY.fetch_add(*r.add(16).cast::<i32>(), Ordering::Relaxed);
                            }
                        }
                    }
                    DispatchMessageW(&m);
                }
            });
        });
    }
}
#[cfg(not(windows))]
mod os {
    pub fn down(_: u16) -> bool { false }
    pub fn start_mouse() {}
}
pub use os::{down, start_mouse};
