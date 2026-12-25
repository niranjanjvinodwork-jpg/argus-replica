//! Native Windows 11 DWM Mica backdrop, rounded corners, dark caption,
//! and global `Alt + A` toggle hotkey (zero extra crate dependencies).

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

    const DWMWCP_ROUND: u32 = 2;
    const DWMSBT_MAINWINDOW: u32 = 2; // Mica

    const MOD_ALT: u32 = 0x0001;
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_A: u32 = 0x41;
    const WM_HOTKEY: u32 = 0x0312;
    const HOTKEY_ID: i32 = 0x4152;

    const SW_RESTORE: i32 = 9;
    const SW_SHOW: i32 = 5;
    const SW_MINIMIZE: i32 = 6;

    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attr: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterHotKey(hwnd: isize, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn GetForegroundWindow() -> isize;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn BringWindowToTop(hwnd: isize) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, attach: i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
    static HOTKEY_ACTIVE: AtomicBool = AtomicBool::new(false);
    static HOTKEY_THREAD: OnceLock<()> = OnceLock::new();

    /// Extract raw HWND from eframe's `CreationContext` via `raw-window-handle`.
    pub fn hwnd_from_frame(cc: &eframe::CreationContext<'_>) -> Option<isize> {
        use raw_window_handle::HasWindowHandle;
        let handle = cc.window_handle().ok()?;
        match handle.as_raw() {
            raw_window_handle::RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
            _ => None,
        }
    }

    pub fn apply_mica(hwnd: isize, dark: bool) {
        if hwnd == 0 {
            return;
        }
        let dark_flag: u32 = if dark { 1 } else { 0 };
        let corners: u32 = DWMWCP_ROUND;
        let backdrop: u32 = DWMSBT_MAINWINDOW;
        // COLORREF is 0x00BBGGRR
        let border: u32 = if dark { 0x00_26_22_20 } else { 0x00_dc_d4_d0 };
        let caption: u32 = if dark { 0x00_13_0f_0e } else { 0x00_f3_f3_f5 };
        let text: u32 = if dark { 0x00_f8_f5_f4 } else { 0x00_22_1c_1b };
        let margins = Margins {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_flag as *const u32).cast(),
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corners as *const u32).cast(),
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop as *const u32).cast(),
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border as *const u32).cast(),
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&caption as *const u32).cast(),
                4,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&text as *const u32).cast(),
                4,
            );
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }

    /// Start a zero-CPU background message loop listening for global `Alt + A`.
    pub fn start_global_hotkey(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        TARGET_HWND.store(hwnd, Ordering::Relaxed);
        HOTKEY_THREAD.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("alt-a-hotkey".into())
                .spawn(|| unsafe {
                    // Try MOD_ALT | MOD_NOREPEAT first, then plain MOD_ALT as fallback.
                    let ok = RegisterHotKey(0, HOTKEY_ID, MOD_ALT | MOD_NOREPEAT, VK_A) != 0
                        || RegisterHotKey(0, HOTKEY_ID, MOD_ALT, VK_A) != 0;
                    HOTKEY_ACTIVE.store(ok, Ordering::Relaxed);
                    if !ok {
                        return;
                    }
                    let mut msg: Msg = std::mem::zeroed();
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        if msg.message == WM_HOTKEY && msg.wparam == HOTKEY_ID as usize {
                            let target = TARGET_HWND.load(Ordering::Relaxed);
                            if target != 0 {
                                toggle_window(target);
                            }
                        }
                    }
                    HOTKEY_ACTIVE.store(false, Ordering::Relaxed);
                    let _ = UnregisterHotKey(0, HOTKEY_ID);
                });
        });
    }

    pub fn hotkey_registered() -> bool {
        HOTKEY_ACTIVE.load(Ordering::Relaxed)
    }

    pub fn toggle_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let minimized = IsIconic(hwnd) != 0;
            let visible = IsWindowVisible(hwnd) != 0;
            let fg_hwnd = GetForegroundWindow();
            let focused = fg_hwnd == hwnd;

            if minimized || !visible || !focused {
                let cur_tid = GetCurrentThreadId();
                let fg_tid = if fg_hwnd != 0 {
                    GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut())
                } else {
                    0
                };
                let attached = fg_tid != 0 && fg_tid != cur_tid
                    && AttachThreadInput(cur_tid, fg_tid, 1) != 0;

                if !visible {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                if minimized {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);

                if attached {
                    let _ = AttachThreadInput(cur_tid, fg_tid, 0);
                }
            } else {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn hwnd_from_frame(_cc: &eframe::CreationContext<'_>) -> Option<isize> {
        None
    }
    pub fn apply_mica(_hwnd: isize, _dark: bool) {}
    pub fn start_global_hotkey(_hwnd: isize) {}
    pub fn hotkey_registered() -> bool {
        false
    }
    pub fn toggle_window(_hwnd: isize) {}
}

pub use imp::{apply_mica, hotkey_registered, hwnd_from_frame, start_global_hotkey, toggle_window};
