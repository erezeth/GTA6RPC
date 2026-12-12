//! Minimal Win32 GUI via raw FFI: pick the game exe (native file dialog),
//! Start/Stop the watcher, and a status line.
//!
//! shortcut: control handles in static muts, single window only;
//! upgrade path = GWLP_USERDATA if a second window ever appears.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, OnceLock};

use super::{exe_name, load_config, plugin_installed, save_config, support_line, Watcher, POLL};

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
const WM_CLOSE: u32 = 0x0010;
const WM_USER: u32 = 0x0400;
const TRAY_CALLBACK: u32 = WM_USER + 1001;
const WM_LBUTTONDBLCLK: usize = 0x0203;
const WM_RBUTTONUP: usize = 0x0205;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const BS_CHECKBOX: u32 = 0x0002;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: isize = 1;
const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x0001;
const NIF_ICON: u32 = 0x0002;
const NIF_TIP: u32 = 0x0004;
const ID_BROWSE: usize = 1002;
const ID_START: usize = 1005;
const ID_TRAY: usize = 1007;
const ID_TRAY_OPEN: usize = 2001;
const ID_TRAY_EXIT: usize = 2002;

pub struct Shared {
    running: bool,
    exe_path: String,
    status: String,
    tray_enabled: bool,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static mut HW_EXE: HWND = std::ptr::null_mut();
static mut HW_STATUS: HWND = std::ptr::null_mut();
static mut HW_START: HWND = std::ptr::null_mut();
static mut HW_TRAY: HWND = std::ptr::null_mut();
static mut SINGLE_INSTANCE: *mut c_void = std::ptr::null_mut();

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
    fn LoadIconW(instance: *mut c_void, name: *const u16) -> *mut c_void;
    fn Shell_NotifyIconW(op: u32, data: *mut NotifyIconDataW) -> i32;
    fn CreatePopupMenu() -> *mut c_void;
    fn AppendMenuW(menu: *mut c_void, flags: u32, item: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: *mut c_void, flags: u32, x: i32, y: i32, reserved: i32, hwnd: HWND, rect: *mut c_void) -> i32;
    fn DestroyMenu(menu: *mut c_void) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: HWND) -> i32;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn SendMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn FindWindowW(class_name: *const u16, title: *const u16) -> HWND;
}

/// One GUI instance per session. A second launch restores the first
/// window and exits. Handle intentionally leaked for process lifetime.
fn claim_single_instance() -> bool {
    // SAFETY: mutex name is a static string owned by this call via wide().
    unsafe {
        let name = wide("Local\\GTA6RPC");
        let handle = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
        if handle.is_null() {
            return true; // fail open: a second copy beats no window
        }
        SINGLE_INSTANCE = handle;
        if GetLastError() == 183 {
            // ERROR_ALREADY_EXISTS: bring the running window forward.
            let class = wide("Gta6RpcWindow");
            let hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            false
        } else {
            true
        }
    }
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: HWND,
    uid: u32,
    flags: u32,
    callback_message: u32,
    icon: *mut c_void,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid_item: [u8; 16],
    balloon_icon: *mut c_void,
}

fn notify_data(hwnd: HWND) -> NotifyIconDataW {
    // SAFETY: all-zero is a valid NotifyIconDataW; fields we use are set below.
    let mut data: NotifyIconDataW = unsafe { std::mem::zeroed() };
    data.cb_size = size_of::<NotifyIconDataW>() as u32;
    data.hwnd = hwnd;
    data.uid = 1;
    data
}

/// App icon embedded from assets/app.ico (resource id 1), null if absent.
fn app_icon() -> *mut c_void {
    // SAFETY: resource id 1 is linked by build.rs when windres is available.
    unsafe { LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as *const u16) }
}

fn add_tray_icon(hwnd: HWND) {
    let mut data = notify_data(hwnd);
    data.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.callback_message = TRAY_CALLBACK;
    data.icon = app_icon();
    for (i, c) in "GTA VI RPC".encode_utf16().enumerate() {
        data.tip[i] = c;
    }
    // SAFETY: data outlives the call; Shell_NotifyIconW copies what it needs.
    unsafe { Shell_NotifyIconW(NIM_ADD, &mut data) };
}

fn remove_tray_icon(hwnd: HWND) {
    let mut data = notify_data(hwnd);
    // SAFETY: same lifetime as add_tray_icon.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &mut data) };
}

fn show_tray_menu(hwnd: HWND) {
    // SAFETY: menu handles are created and destroyed in this function.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, 0, ID_TRAY_OPEN, wide("Open").as_ptr());
        AppendMenuW(menu, 0, ID_TRAY_EXIT, wide("Exit").as_ptr());
        let mut pt = Point { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, 0x0002, pt.x, pt.y, 0, hwnd, std::ptr::null_mut());
        DestroyMenu(menu);
    }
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
        s.status = format!("Exe selected: {path}. Press Start");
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
                HW_TRAY = control(hwnd, "BUTTON", "Minimize to tray", ID_TRAY, 170, 80, 170, 30, WS_TABSTOP | BS_CHECKBOX);
                // SAFETY: HW_TRAY was just created above.
                SendMessageW(HW_TRAY, BM_SETCHECK, s.tray_enabled as usize, 0);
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
                        "Stopped. Press Start".into()
                    };
                }
                ID_TRAY => {
                    // SAFETY: HW_TRAY created in WM_CREATE.
                    // The click notification arrives with the pre-click state
                    // in this window, so flip it here and write it back.
                    let checked = unsafe { SendMessageW(HW_TRAY, BM_GETCHECK, 0, 0) } != BST_CHECKED;
                    // SAFETY: HW_TRAY created in WM_CREATE.
                    unsafe {
                        SendMessageW(HW_TRAY, BM_SETCHECK, checked as usize, 0);
                    }
                    shared_lock().tray_enabled = checked;
                    let mut cfg = load_config();
                    cfg.minimize_to_tray = checked;
                    save_config(&cfg);
                    if checked {
                        add_tray_icon(hwnd);
                    } else {
                        remove_tray_icon(hwnd);
                    }
                }
                ID_TRAY_OPEN => {
                    // SAFETY: hwnd is the living main window.
                    unsafe {
                        ShowWindow(hwnd, SW_SHOW);
                        SetForegroundWindow(hwnd);
                    }
                }
                ID_TRAY_EXIT => {
                    // SAFETY: destroying the main window quits via WM_DESTROY.
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        x if x == TRAY_CALLBACK => {
            match lparam as usize {
                WM_LBUTTONDBLCLK => {
                    // SAFETY: hwnd is the living main window.
                    unsafe {
                        ShowWindow(hwnd, SW_SHOW);
                        SetForegroundWindow(hwnd);
                    }
                }
                WM_RBUTTONUP => show_tray_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            if shared_lock().tray_enabled {
                // SAFETY: hwnd is the living main window.
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            } else {
                // SAFETY: default close handling destroys the window.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_TIMER => {
            let s = shared_lock();
            set_text(unsafe { HW_STATUS }, &s.status);
            0
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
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
    if !claim_single_instance() {
        return;
    }
    let cfg = load_config();
    let initial_exe = if !cfg.exe_path.is_empty() {
        cfg.exe_path.clone()
    } else {
        cfg.process_name.clone()
    };
    let _ = SHARED.set(Mutex::new(Shared {
        tray_enabled: cfg.minimize_to_tray,
        running: false,
        exe_path: initial_exe,
        status: format!(
            "Pick the game exe, then press Start.\n{}",
            support_line(None, plugin_installed(&cfg))
        ),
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
                "Stopped. Press Start".to_string()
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
        icon: app_icon(),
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
        if shared_lock().tray_enabled {
            add_tray_icon(hwnd);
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
