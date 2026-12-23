//! What is pressed, for the input overlay. Keys and buttons are asked for once per frame (no keyboard or mouse hook);
//! the wheel and mouse movement come from Windows raw input on a small thread of their own (Linux: see below). Nothing is stored or sent.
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
/// Linux: keys, buttons, wheel and movement are read from /dev/input (needs the "input" group, docs/LINUX.md).
/// Without that permission, keys and buttons are asked from the X server instead, which on Wayland only knows about
/// them while an X11 window is in front (most games under Proton are). Nothing is stored or sent.
#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const WORDS: usize = 12; // 768 key codes, all of them
    type Keys = [u64; WORDS];

    /// held keys of all devices together
    static HELD: Mutex<Keys> = Mutex::new([0; WORDS]);
    /// true while at least one device in /dev/input can be read
    static EVDEV: AtomicBool = AtomicBool::new(false);

    /// Windows virtual key (what the layouts use) to the Linux key code
    pub(super) fn code(vk: u16) -> Option<u16> {
        const LETTERS: [u16; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
        Some(match vk {
            0x30 => 11,
            0x31..=0x39 => vk - 0x31 + 2,
            0x41..=0x5a => LETTERS[(vk - 0x41) as usize],
            0x09 => 15,
            0x20 => 57,
            0x25 => 105,
            0x26 => 103,
            0x27 => 106,
            0x28 => 108,
            0xa0 => 42,
            0xa2 => 29,
            0xa4 => 56,
            0x01 => 272,
            0x02 => 273,
            0x04 => 274,
            0x05 => 275,
            0x06 => 276,
            _ => return None,
        })
    }

    struct Dev {
        file: std::fs::File,
        keys: Keys,
    }

    fn scan(devs: &mut HashMap<PathBuf, Dev>) {
        let Ok(dir) = std::fs::read_dir("/dev/input") else { return };
        for entry in dir.flatten() {
            let path = entry.path();
            if !entry.file_name().to_string_lossy().starts_with("event") || devs.contains_key(&path) {
                continue;
            }
            if let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path) {
                devs.insert(path, Dev { file, keys: [0; WORDS] });
            }
        }
    }

    fn publish(devs: &HashMap<PathBuf, Dev>) {
        let mut all = [0u64; WORDS];
        for d in devs.values() {
            for (a, k) in all.iter_mut().zip(d.keys) {
                *a |= k;
            }
        }
        *HELD.lock().unwrap_or_else(|e| e.into_inner()) = all;
    }

    fn event(keys: &mut Keys, kind: u16, code: u16, value: i32) {
        match (kind, code) {
            (1, c) if (c as usize) < WORDS * 64 => {
                let (w, b) = (c as usize / 64, 1u64 << (c % 64));
                if value == 0 { keys[w] &= !b } else { keys[w] |= b }
            }
            (2, 0) => { DX.fetch_add(value, Ordering::Relaxed); }
            (2, 1) => { DY.fetch_add(value, Ordering::Relaxed); }
            (2, 8) => {
                WHEEL_DIR.store(value.signum(), Ordering::Relaxed);
                WHEEL_AT.store(now_ms(), Ordering::Relaxed);
            }
            _ => {}
        }
    }

    fn read_loop(mut devs: HashMap<PathBuf, Dev>) {
        const SIZE: usize = std::mem::size_of::<libc::input_event>();
        let mut scanned = Instant::now();
        let mut buf = [0u8; SIZE * 64];
        loop {
            if scanned.elapsed() > Duration::from_secs(2) {
                scan(&mut devs); // a keyboard or mouse plugged in later
                EVDEV.store(!devs.is_empty(), Ordering::Relaxed);
                scanned = Instant::now();
            }
            let mut fds: Vec<libc::pollfd> = devs.values().map(|d| libc::pollfd { fd: d.file.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
            if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 500) } <= 0 {
                continue;
            }
            let mut gone = Vec::new();
            for (path, d) in devs.iter_mut() {
                loop {
                    match d.file.read(&mut buf) {
                        Ok(n) if n >= SIZE => {
                            for chunk in buf[..n].chunks_exact(SIZE) {
                                let e: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
                                event(&mut d.keys, e.type_, e.code, e.value);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        _ => {
                            gone.push(path.clone()); // unplugged
                            break;
                        }
                    }
                }
            }
            for path in gone {
                devs.remove(&path);
            }
            publish(&devs);
        }
    }

    fn start_evdev() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let mut devs = HashMap::new();
            scan(&mut devs);
            EVDEV.store(!devs.is_empty(), Ordering::Relaxed);
            std::thread::spawn(move || read_loop(devs));
        });
    }

    // --- the X server, when /dev/input can't be read ---------------------------------------------------------------
    struct X {
        display: *mut c_void,
        root: c_ulong,
        keymap: unsafe extern "C" fn(*mut c_void, *mut c_char) -> c_int,
        pointer: unsafe extern "C" fn(*mut c_void, c_ulong, *mut c_ulong, *mut c_ulong, *mut c_int, *mut c_int,
                                      *mut c_int, *mut c_int, *mut c_uint) -> c_int,
        _lib: libloading::Library,
    }
    // only ever used behind the mutex below
    unsafe impl Send for X {}

    struct Snapshot {
        x: X,
        keys: [c_char; 32],
        mask: c_uint,
        at: Option<Instant>,
    }

    fn open_x() -> Option<X> {
        unsafe {
            let lib = libloading::Library::new("libX11.so.6").ok()?;
            let open = *lib.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(b"XOpenDisplay\0").ok()?;
            let default_root = *lib.get::<unsafe extern "C" fn(*mut c_void) -> c_ulong>(b"XDefaultRootWindow\0").ok()?;
            let keymap = *lib.get(b"XQueryKeymap\0").ok()?;
            let pointer = *lib.get(b"XQueryPointer\0").ok()?;
            let display = open(std::ptr::null());
            if display.is_null() {
                return None;
            }
            Some(X { display, root: default_root(display), keymap, pointer, _lib: lib })
        }
    }

    fn x_down(code: u16) -> bool {
        static X_STATE: std::sync::OnceLock<Option<Mutex<Snapshot>>> = std::sync::OnceLock::new();
        let state = X_STATE.get_or_init(|| open_x().map(|x| Mutex::new(Snapshot { x, keys: [0; 32], mask: 0, at: None })));
        let Some(state) = state else { return false };
        let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
        // one question to the server per frame, not one per key
        if s.at.map_or(true, |t| t.elapsed() > Duration::from_millis(4)) {
            let (display, root) = (s.x.display, s.x.root);
            unsafe {
                (s.x.keymap)(display, s.keys.as_mut_ptr());
                let (mut r, mut c, mut rx, mut ry, mut wx, mut wy) = (0, 0, 0, 0, 0, 0);
                let mut mask = 0;
                (s.x.pointer)(display, root, &mut r, &mut c, &mut rx, &mut ry, &mut wx, &mut wy, &mut mask);
                s.mask = mask;
            }
            s.at = Some(Instant::now());
        }
        match code {
            272 => s.mask & (1 << 8) != 0,
            274 => s.mask & (1 << 9) != 0,
            273 => s.mask & (1 << 10) != 0,
            c if c < 248 => {
                let x = c as usize + 8; // X key codes are the Linux ones plus 8
                s.keys[x / 8] as u8 & (1 << (x % 8)) != 0
            }
            _ => false,
        }
    }

    pub fn down(vk: u16) -> bool {
        let Some(code) = code(vk) else { return false };
        start_evdev();
        if EVDEV.load(Ordering::Relaxed) {
            HELD.lock().unwrap_or_else(|e| e.into_inner())[code as usize / 64] & (1 << (code % 64)) != 0
        } else {
            x_down(code)
        }
    }
    pub fn start_mouse() {
        start_evdev();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn layout_keys_have_linux_codes() {
            for (vk, linux) in [(b'W' as u16, 17), (b'A' as u16, 30), (b'S' as u16, 31), (b'D' as u16, 32), (b'1' as u16, 2), (0x20, 57), (0xa0, 42), (0x04, 274)] {
                assert_eq!(code(vk), Some(linux));
            }
        }

        #[test]
        fn events_set_and_release_keys() {
            let mut keys = [0; WORDS];
            event(&mut keys, 1, 17, 1);
            assert_ne!(keys[0] & (1 << 17), 0);
            event(&mut keys, 1, 17, 0);
            assert_eq!(keys[0], 0);
            event(&mut keys, 2, 8, -1);
            assert_eq!(WHEEL_DIR.load(Ordering::Relaxed), -1);
        }
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod os {
    pub fn down(_: u16) -> bool { false }
    pub fn start_mouse() {}
}
pub use os::{down, start_mouse};
