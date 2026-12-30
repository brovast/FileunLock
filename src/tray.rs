//! Windows system tray icon with a "show window / exit" menu.

use std::sync::atomic::{AtomicBool, Ordering};

static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn exit_requested() -> bool {
    EXIT_REQUESTED.load(Ordering::Acquire)
}

#[cfg(windows)]
pub fn hide_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    unsafe {
        let hwnd = find_main_window();
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_main_window() {}

#[cfg(windows)]
pub fn spawn() {
    let _ = std::thread::Builder::new()
        .name("fileunlock-tray".into())
        .spawn(|| unsafe { run_tray() });
}

#[cfg(not(windows))]
pub fn spawn() {}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
unsafe fn find_main_window() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let class = wide("Zed::Window");
    let title = wide("FileunLock");
    unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) }
}

#[cfg(windows)]
unsafe fn show_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let hwnd = unsafe { find_main_window() };
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(windows)]
unsafe fn append_menu(hmenu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU, id: usize, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::AppendMenuW;
    let w = wide(text);
    unsafe {
        AppendMenuW(hmenu, windows_sys::Win32::UI::WindowsAndMessaging::MF_STRING, id, w.as_ptr());
    }
}

#[cfg(windows)]
unsafe extern "system" fn tray_wndproc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const WM_TRAY: u32 = WM_APP + 1;
    const ID_SHOW: usize = 1001;
    const ID_EXIT: usize = 1002;

    unsafe {
        match msg {
            WM_TRAY => {
                let event = (lparam & 0xFFFF) as u32;
                if event == WM_LBUTTONDBLCLK {
                    show_main_window();
                    return 0;
                }
                if event == WM_RBUTTONUP {
                    let hmenu = CreatePopupMenu();
                    if hmenu.is_null() {
                        return 0;
                    }
                    append_menu(hmenu, ID_SHOW, "显示主窗口");
                    append_menu(hmenu, ID_EXIT, "退出 FileunLock");
                    let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(
                        hmenu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        std::ptr::null(),
                    );
                    DestroyMenu(hmenu);
                    match cmd as usize {
                        ID_SHOW => show_main_window(),
                        ID_EXIT => {
                            EXIT_REQUESTED.store(true, Ordering::Release);
                            let main = find_main_window();
                            if !main.is_null() {
                                PostMessageW(main, WM_CLOSE, 0, 0);
                            } else {
                                PostQuitMessage(0);
                            }
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(windows)]
unsafe fn run_tray() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const WM_TRAY: u32 = WM_APP + 1;

    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("FileunLockTrayClass");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        let title = wide("FileunLock Tray");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let hicon = LoadImageW(
            hinstance,
            1 as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = hicon;
        let tip = wide("FileunLock");
        for (i, c) in tip.iter().take(127).enumerate() {
            nid.szTip[i] = *c;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, hwnd, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}
