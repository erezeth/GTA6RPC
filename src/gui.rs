//! Minimal Win32 GUI via raw FFI: pick the game exe (native file dialog),
//! Start/Stop the watcher, and a status line.
//!
//! shortcut: control handles in static muts, single window only;
//! upgrade path = GWLP_USERDATA if a second window ever appears.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, OnceLock};

use super::{exe_name, load_config, save_config, Watcher, POLL};

type HWND = *mut c_void;
type WndProc = extern "system" fn(HWND, u32, usize, isize) -> isize;

const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const ID_BROWSE: usize = 1002;
const ID_START: usize = 1005;

pub struct Shared {
    running: bool,
    exe_path: String,
    status: String,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static mut HW_EXE: HWND = std::ptr::null_mut();
static mut HW_STATUS: HWND = std::ptr::null_mut();
static mut HW_START: HWND = std::ptr::null_mut();

#[repr(C)]
struct WndClassW {
    style: u32,
    proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    private: u32,
}

#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    owner: HWND,
    instance: *mut c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_cust_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    def_ext: *const u16,
    cust_data: isize,
    hook: *mut c_void,
    template_name: *const u16,
    reserved: *mut c_void,
    reserved2: u32,
    flags_ex: u32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn PostQuitMessage(code: i32);
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn SetTimer(hwnd: HWND, id: usize, millis: u32, proc: *mut c_void) -> usize;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetOpenFileNameW(open: *mut OpenFileNameW) -> i32;
}

fn set_text(hwnd: HWND, text: &str) {
    if !hwnd.is_null() {
        // SAFETY: hwnd from CreateWindowExW; text is NUL-terminated.
        unsafe { SetWindowTextW(hwnd, wide(text).as_ptr()) };
    }
}

fn control(parent: HWND, class: &str, text: &str, id: usize, x: i32, y: i32, w: i32, h: i32, style: u32) -> HWND {
    let class_w = wide(class);
    let text_w = wide(text);
    // SAFETY: parent is the main window; id passed as HMENU (valid for child controls).
    unsafe {
        CreateWindowExW(
            0,
            class_w.as_ptr(),
            text_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as isize as *mut c_void,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    }
}

fn shared_lock() -> MutexGuard<'static, Shared> {
    SHARED.get().unwrap().lock().unwrap()
}

fn pick_exe(owner: HWND) -> Option<String> {
    let filter = wide("Game exe\0*.exe\0All files\0*.*\0\0");
    let mut buf = vec![0u16; 520];
    let mut open = OpenFileNameW {
        struct_size: size_of::<OpenFileNameW>() as u32,
        owner,
        instance: std::ptr::null_mut(),
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_cust_filter: 0,
        filter_index: 1,
        file: buf.as_mut_ptr(),
        max_file: buf.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: std::ptr::null(),
        flags: 0x800 | 0x1000, // OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST
        def_ext: std::ptr::null(),
        cust_data: 0,
        hook: std::ptr::null_mut(),
        template_name: std::ptr::null(),
        reserved: std::ptr::null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    // SAFETY: all pointers valid for the call; buf outlives it.
    let ok = unsafe { GetOpenFileNameW(&mut open) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn on_browse(hwnd: HWND) {
    if let Some(path) = pick_exe(hwnd) {
        set_text(unsafe { HW_EXE }, &path);
        // Persist immediately: exe_path + its file name as watched process.
        let mut cfg = load_config();
        cfg.exe_path = path.clone();
        cfg.process_name = exe_name(&path);
        save_config(&cfg);
        let mut s = shared_lock();
        s.exe_path = path.clone();
        s.status = format!("Exe selected: {path} — press Start");
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_CREATE => {
            let s = shared_lock();
            control(hwnd, "STATIC", "Game exe:", 0, 20, 12, 200, 20, 0);
            // SAFETY: single GUI thread owns these handles.
            unsafe {
                HW_EXE = control(hwnd, "EDIT", &s.exe_path, 1001, 20, 36, 320, 24, WS_BORDER | WS_TABSTOP);
                HW_STATUS = control(hwnd, "STATIC", &s.status, 1006, 20, 120, 440, 50, 0);
                HW_START = control(hwnd, "BUTTON", "Start", ID_START, 20, 80, 140, 30, WS_TABSTOP);
            }
            drop(s);
            control(hwnd, "BUTTON", "Browse...", ID_BROWSE, 350, 36, 110, 24, WS_TABSTOP);
            // SAFETY: timer id 1 on this window only.
            unsafe { SetTimer(hwnd, 1, 500, std::ptr::null_mut()) };
            0
        }
        WM_COMMAND => {
            match wparam & 0xffff {
                ID_BROWSE => on_browse(hwnd),
                ID_START => {
                    let mut s = shared_lock();
                    s.running = !s.running;
                    let label = if s.running { "Stop" } else { "Start" };
                    set_text(unsafe { HW_START }, label);
                    s.status = if s.running {
                        "Starting watcher...".into()
                    } else {
                        "Stopped — press Start".into()
                    };
                }
                _ => {}
            }
            0
        }
        WM_TIMER => {
            let s = shared_lock();
            set_text(unsafe { HW_STATUS }, &s.status);
            0
        }
        WM_DESTROY => {
            // SAFETY: standard quit path.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            // SAFETY: default handling for everything else.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

pub fn run() {
    let cfg = load_config();
    let initial_exe = if !cfg.exe_path.is_empty() {
        cfg.exe_path.clone()
    } else {
        cfg.process_name.clone()
    };
    let _ = SHARED.set(Mutex::new(Shared {
        running: false,
        exe_path: initial_exe,
        status: "Pick the game exe, then press Start.".into(),
    }));

    std::thread::spawn(move || {
        let mut watcher = Watcher::new();
        loop {
            let running = shared_lock().running;
            let status = if running {
                let cfg = load_config();
                watcher.step(&cfg)
            } else {
                if watcher.shown {
                    watcher.clear();
                }
                "Stopped — press Start".to_string()
            };
            shared_lock().status = status;
            std::thread::sleep(POLL);
        }
    });

    let class_name = wide("Gta6RpcWindow");
    let class = WndClassW {
        style: 0,
        proc: Some(wnd_proc),
        cls_extra: 0,
        wnd_extra: 0,
        // SAFETY: module handle valid for RegisterClassW duration and beyond (process lifetime).
        instance: unsafe { GetModuleHandleW(std::ptr::null()) },
        icon: std::ptr::null_mut(),
        cursor: std::ptr::null_mut(),
        background: 6 as *mut c_void, // COLOR_WINDOW + 1
        menu_name: std::ptr::null(),
        class_name: class_name.as_ptr(),
    };
    // SAFETY: class struct lives until after RegisterClassW; strings copied by the OS.
    unsafe {
        RegisterClassW(&class);
        let title = wide("GTA VI RPC");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            500,
            230,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            class.instance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        ShowWindow(hwnd, 1);
        UpdateWindow(hwnd);
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
            private: 0,
        };
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
