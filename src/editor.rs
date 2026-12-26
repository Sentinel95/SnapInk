//! Visibility of the main editor, independent of the temporary selection window.
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const PARKED: *const u16 = w!("SnapInk.InTray");

// The native window owns the marker. Temporary hides for foreground captures
// never set it. Only an explicit Open or loss of the tray icon clears it.
pub fn parked(hwnd: HWND) -> bool {
    unsafe { !GetPropW(hwnd, PARKED).is_null() }
}

pub fn install(owner: isize, quiet: bool) {
    unsafe {
        SetWindowSubclass(owner as HWND, Some(guard), 1, 0);
    }
    if quiet {
        park(owner);
    }
}

pub fn park(owner: isize) {
    let hwnd = owner as HWND;
    unsafe {
        SetPropW(hwnd, PARKED, hwnd);
        // Called on the window thread, so returning from Close means it's hidden.
        ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn open(hwnd: HWND) {
    unsafe {
        RemovePropW(hwnd, PARKED);
        ShowWindowAsync(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(hwnd);
    }
}

// Block delayed show requests (including the framework's first-frame show)
// without blocking the editor's message pump, tray commands or region selector.
unsafe extern "system" fn guard(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_WINDOWPOSCHANGING && lp != 0 && parked(hwnd) {
            let pos = &mut *(lp as *mut WINDOWPOS);
            pos.flags = (pos.flags & !SWP_SHOWWINDOW) | SWP_NOACTIVATE;
        } else if msg == WM_NCDESTROY {
            RemovePropW(hwnd, PARKED);
            RemoveWindowSubclass(hwnd, Some(guard), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
#[test]
fn tray_rejects_delayed_show_until_open() {
    use std::ptr::{null, null_mut};
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("SnapInk visibility test"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!hwnd.is_null());
        install(hwnd as isize, true);
        for _ in 0..3 {
            ShowWindow(hwnd, SW_SHOWNA);
            assert_eq!(IsWindowVisible(hwnd), 0);
            assert!(parked(hwnd));
            open(hwnd);
            ShowWindow(hwnd, SW_SHOWNA);
            assert!(!parked(hwnd));
            assert_ne!(IsWindowVisible(hwnd), 0);
            park(hwnd as isize);
            assert_eq!(IsWindowVisible(hwnd), 0);
        }
        DestroyWindow(hwnd);
    }
}
