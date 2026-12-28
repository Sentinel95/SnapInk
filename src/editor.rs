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
const TASKBAR_BITS: u32 = WS_EX_APPWINDOW | WS_EX_TOOLWINDOW;

fn tray_style(style: u32) -> u32 {
    (style & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW
}

// The native window owns the marker. Temporary hides for foreground captures
// never set it. Only an explicit Open or loss of the tray icon clears it.
pub fn parked(hwnd: HWND) -> bool {
    unsafe { !GetPropW(hwnd, PARKED).is_null() }
}

pub fn parked_or_minimized(hwnd: HWND) -> bool {
    parked(hwnd) || unsafe { IsIconic(hwnd) != 0 }
}

pub fn foreground_ui(hwnd: HWND) -> bool {
    !parked_or_minimized(hwnd) && unsafe { IsWindowVisible(hwnd) != 0 }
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
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if !parked(hwnd) {
            // Store only the original taskbar flags. A non-null value also
            // represents windows that originally had neither bit set.
            SetPropW(
                hwnd,
                PARKED,
                ((style & TASKBAR_BITS) + 1) as usize as HANDLE,
            );
        }
        // Called on the window thread, so returning from Close means it's hidden.
        ShowWindow(hwnd, SW_HIDE);
        if parked(hwnd) && style != tray_style(style) {
            SetWindowLongW(hwnd, GWL_EXSTYLE, tray_style(style) as i32);
        }
    }
}

fn leave_tray(hwnd: HWND) {
    unsafe {
        let saved = RemovePropW(hwnd, PARKED) as usize;
        if saved != 0 {
            let current = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let restored = (current & !TASKBAR_BITS) | ((saved - 1) as u32 & TASKBAR_BITS);
            SetWindowLongW(hwnd, GWL_EXSTYLE, restored as i32);
        }
    }
}

pub fn open(hwnd: HWND) {
    unsafe {
        leave_tray(hwnd);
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
        } else if msg == WM_STYLECHANGING && lp != 0 && parked(hwnd) {
            // winit also writes the full cached window style after ShowWindow.
            // This path bypasses SWP_SHOWWINDOW, including on the first frame.
            let style = &mut *(lp as *mut STYLESTRUCT);
            match wp as i32 {
                GWL_STYLE => style.styleNew &= !WS_VISIBLE,
                GWL_EXSTYLE => style.styleNew = tray_style(style.styleNew),
                _ => {}
            }
        } else if msg == WM_WINDOWPOSCHANGED
            && parked(hwnd)
            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0
        {
            // SWP_NOSENDCHANGING can skip the pre-change hook altogether.
            ShowWindow(hwnd, SW_HIDE);
        } else if msg == WM_NCDESTROY {
            RemovePropW(hwnd, PARKED);
            RemoveWindowSubclass(hwnd, Some(guard), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
#[test]
fn parked_editor_rejects_framework_style_rewrite() {
    use std::ptr::{null, null_mut};
    unsafe {
        // A hidden parent keeps even the failure case off the desktop.
        let parent = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            2,
            2,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!parent.is_null());
        let hwnd = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            WS_CHILD,
            0,
            0,
            1,
            1,
            parent,
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!hwnd.is_null());
        install(hwnd as isize, true);
        park(hwnd as isize);
        let bits = || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & TASKBAR_BITS;
        assert_eq!(bits(), WS_EX_TOOLWINDOW);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        SetWindowLongW(hwnd, GWL_STYLE, (style | WS_VISIBLE | WS_BORDER) as i32);
        let updated = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            1,
            1,
            SWP_NOSENDCHANGING | SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let delayed = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        leave_tray(hwnd);
        assert_eq!(bits(), 0);
        SetWindowLongW(hwnd, GWL_STYLE, (style | WS_VISIBLE) as i32);
        let reopened = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        DestroyWindow(parent);
        assert_ne!(updated & WS_BORDER, 0);
        assert_eq!(updated & WS_VISIBLE, 0);
        assert_eq!(delayed & WS_VISIBLE, 0);
        assert_ne!(reopened & WS_VISIBLE, 0);
    }
}

#[test]
#[ignore = "Explicit interactive visibility check. Shows a small window."]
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
