use crate::settings::{self, Mode, Output, Prefs, Shortcut};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("SnapInk.Tray.2");
pub const ICON: u32 = WM_APP + 40;
pub const RECREATE: u32 = WM_APP + 41;
pub const OPEN: u32 = WM_APP + 42;
pub const CAPTURE: u32 = WM_APP + 43;
pub const OCR: u32 = WM_APP + 44;
pub const EXIT: u32 = WM_APP + 45;
pub const CLICK: u32 = WM_APP + 46;
const LEAVE_TIMER: usize = 0x5349;
const LEAVE_DELAY: Duration = Duration::from_millis(350);
static TASKBAR: OnceLock<u32> = OnceLock::new();

// TrackPopupMenu runs its own message pump. Keep state on the owning thread
// and never re-post a tray callback back into that same nested loop.
#[derive(Clone, Copy)]
struct Popup {
    owner: HWND,
    foreground: HWND,
    origin: (i32, i32),
    moved: bool,
    outside: Option<Instant>,
    shortcut: Option<(WPARAM, LPARAM)>,
}
impl Popup {
    fn new(p: POINT, owner: HWND, foreground: HWND) -> Self {
        Self {
            owner,
            foreground,
            origin: (p.x, p.y),
            moved: false,
            outside: None,
            shortcut: None,
        }
    }
    fn should_close(&mut self, pos: POINT, inside: bool, now: Instant) -> bool {
        // The initial cursor can sit just outside the menu border.
        self.moved |= self.origin != (pos.x, pos.y);
        if inside || !self.moved {
            self.outside = None;
            return false;
        }
        now.saturating_duration_since(*self.outside.get_or_insert(now)) >= LEAVE_DELAY
    }
}
thread_local! {
    static POPUP: Cell<Option<Popup>> = const {Cell::new(None)};
    // Shell callbacks can be sent directly or posted to the worker's queue.
    // A release by itself (e.g. the end of a selection drag) isn't an Open.
    static PRESSED: Cell<Option<(HWND, Instant)>> = const {Cell::new(None)};
    static OPEN_PENDING: Cell<Option<HWND>> = const {Cell::new(None)};
}

fn over_popup(owner: HWND, point: POINT) -> bool {
    // Each open submenu is its own native menu window. Include all of them,
    // but only on this tray's thread, and allow a small gap at their edges.
    struct Hit {
        point: POINT,
        found: bool,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
        unsafe {
            let mut name = [0u16; 16];
            if IsWindowVisible(window) == 0
                || GetClassNameW(window, name.as_mut_ptr(), 16) != 6
                || !name[..6].iter().copied().eq("#32768".encode_utf16())
            {
                return 1;
            }
            let mut r = RECT::default();
            let hit = &mut *(data as *mut Hit);
            if GetWindowRect(window, &mut r) != 0
                && (r.left - 4..r.right + 4).contains(&hit.point.x)
                && (r.top - 4..r.bottom + 4).contains(&hit.point.y)
            {
                hit.found = true;
                return 0;
            }
            1
        }
    }
    let mut hit = Hit {
        point,
        found: false,
    };
    unsafe {
        EnumThreadWindows(
            GetWindowThreadProcessId(owner, null_mut()),
            Some(visit),
            (&raw mut hit) as isize,
        );
    }
    hit.found
}

pub fn restore_existing(quiet: bool) -> bool {
    unsafe {
        let window = FindWindowW(CLASS, w!("SnapInk tray"));
        !window.is_null() && (quiet || PostMessageW(window, OPEN, 0, 0) != 0)
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == ICON {
            let button = l as u32;
            if POPUP.get().is_some() {
                PRESSED.set(None);
                if matches!(button, WM_LBUTTONUP | WM_RBUTTONUP) {
                    EndMenu();
                }
                return 0;
            }
            match button {
                WM_LBUTTONDOWN => PRESSED.set(Some((hwnd, Instant::now()))),
                WM_LBUTTONUP => {
                    if PRESSED.take().is_some_and(|(owner, start)| {
                        owner == hwnd && start.elapsed() < Duration::from_secs(5)
                    }) && PostMessageW(hwnd, CLICK, w, l) != 0
                    {
                        OPEN_PENDING.set(Some(hwnd));
                    }
                }
                WM_RBUTTONDOWN => PRESSED.set(None),
                WM_RBUTTONUP => {
                    PRESSED.set(None);
                    PostMessageW(hwnd, CLICK, w, l);
                }
                _ => {}
            }
            return 0;
        }
        if let Some(mut popup) = POPUP.get() {
            match msg {
                WM_TIMER if hwnd == popup.owner && w == LEAVE_TIMER => {
                    let mut p = POINT::default();
                    let foreground = GetForegroundWindow();
                    if (foreground != hwnd && foreground != popup.foreground)
                        || GetCursorPos(&mut p) == 0
                    {
                        EndMenu();
                    } else {
                        let inside = over_popup(hwnd, p);
                        let close = popup.should_close(p, inside, Instant::now());
                        POPUP.set(Some(popup));
                        if close {
                            EndMenu();
                        }
                    }
                    return 0;
                }
                WM_HOTKEY => {
                    popup.shortcut = Some((w, l));
                    POPUP.set(Some(popup));
                    EndMenu();
                    return 0;
                }
                WM_ACTIVATE if hwnd == popup.owner && w & 0xffff == WA_INACTIVE as usize => {
                    EndMenu();
                }
                WM_CANCELMODE | WM_KILLFOCUS if hwnd == popup.owner => {
                    EndMenu();
                }
                _ => {}
            }
        }
        if msg != 0 && TASKBAR.get() == Some(&msg) {
            PostMessageW(hwnd, RECREATE, 0, 0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

pub struct Tray {
    data: NOTIFYICONDATAW,
}
impl Tray {
    pub fn reset_click(&self) {
        PRESSED.set(None);
        OPEN_PENDING.set(None);
    }
    pub fn take_open_click(&self) -> bool {
        OPEN_PENDING.take() == Some(self.hwnd())
    }
    pub fn hwnd(&self) -> HWND {
        self.data.hWnd
    }
    pub fn new() -> Self {
        unsafe {
            TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("SnapInk tray"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            let mut icon = LoadIconW(module, std::ptr::without_provenance(1));
            if icon.is_null() {
                icon = LoadIconW(null_mut(), IDI_APPLICATION)
            }
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: ICON,
                hIcon: icon,
                ..Default::default()
            };
            for (dst, src) in data.szTip.iter_mut().zip("SnapInk".encode_utf16()) {
                *dst = src
            }
            Self { data }
        }
    }
    pub fn add(&self) -> bool {
        !self.data.hWnd.is_null()
            && unsafe {
                Shell_NotifyIconW(NIM_ADD, &self.data) != 0
                    || Shell_NotifyIconW(NIM_MODIFY, &self.data) != 0
            }
    }
    pub fn present(&self) -> bool {
        !self.data.hWnd.is_null()
            && unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) != 0 || self.add() }
    }

    pub fn error(&self, message: &str) {
        let mut notice = NOTIFYICONDATAW {
            cbSize: self.data.cbSize,
            hWnd: self.data.hWnd,
            uID: self.data.uID,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_WARNING | NIIF_NOSOUND,
            ..Default::default()
        };
        for (to, c) in notice.szInfoTitle.iter_mut().zip("SnapInk".encode_utf16()) {
            *to = c
        }
        for (to, c) in notice
            .szInfo
            .iter_mut()
            .take(255)
            .zip(message.encode_utf16())
        {
            *to = c
        }
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &notice);
        }
    }
    pub fn menu(&self, prefs: Prefs, active: [bool; 2], status: &str) -> Option<Choice> {
        let menu = Menu::new(prefs, active, settings::startup().ok(), status)?;
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p) == 0 || POPUP.get().is_some() {
                return None;
            }
            // A temporary owner guarantees the resident tray window cannot
            // retain keyboard focus after the native menu loop returns.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("SnapInk menu"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let previous = GetForegroundWindow();
            SetForegroundWindow(hwnd);
            POPUP.set(Some(Popup::new(p, hwnd, GetForegroundWindow())));
            let timer = SetTimer(hwnd, LEAVE_TIMER, 50, None);
            let id = TrackPopupMenu(
                menu.root,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                hwnd,
                null(),
            ) as usize;
            if timer != 0 {
                KillTimer(hwnd, LEAVE_TIMER);
            }
            let shortcut = POPUP.take().and_then(|state| state.shortcut);
            PostMessageW(self.data.hWnd, WM_NULL, 0, 0);
            // Don't take focus back if the user already switched applications.
            if GetForegroundWindow() == hwnd {
                if previous != hwnd && IsWindowVisible(previous) != 0 && IsIconic(previous) == 0 {
                    SetForegroundWindow(previous);
                }
                if GetForegroundWindow() == hwnd {
                    Shell_NotifyIconW(NIM_SETFOCUS, &self.data);
                }
            }
            DestroyWindow(hwnd);
            if let Some((w, l)) = shortcut {
                // Let the normal worker dispatch it once, after menu teardown.
                PostMessageW(self.data.hWnd, WM_HOTKEY, w, l);
                return None;
            }
            menu.chosen(id)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.reset_click();
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyWindow(self.data.hWnd);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    Capture,
    Read,
    Quit,
    SetArea,
    Language(usize),
    Mode(Mode),
    After(usize, Output),
    Bind(usize, Shortcut),
    Startup(bool),
}

// Only numeric command IDs cross the Win32 menu boundary. Closing the menu
// releases its entire tree, including all attached submenus.
struct Menu {
    root: HMENU,
    items: Vec<Choice>,
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.root);
        }
    }
}
fn append(menu: HMENU, flags: u32, id: usize, text: &str) -> bool {
    let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
    unsafe { AppendMenuW(menu, flags, id, wide.as_ptr()) != 0 }
}
fn submenu(parent: HMENU, title: &str, checked: bool) -> Option<HMENU> {
    let child = unsafe { CreatePopupMenu() };
    if child.is_null() {
        return None;
    }
    let flags = MF_POPUP | if checked { MF_CHECKED } else { 0 };
    if !append(parent, flags, child as usize, title) {
        unsafe {
            DestroyMenu(child);
        }
        return None;
    }
    Some(child)
}
fn separator(menu: HMENU) {
    unsafe {
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
}
impl Menu {
    fn chosen(&self, id: usize) -> Option<Choice> {
        self.items.get(id.checked_sub(1)?).copied()
    }
    fn item(&mut self, menu: HMENU, label: &str, choice: Choice, flags: u32) {
        if append(menu, MF_STRING | flags, self.items.len() + 1, label) {
            self.items.push(choice);
        }
    }
    fn new(p: Prefs, active: [bool; 2], startup: Option<bool>, status: &str) -> Option<Self> {
        let root = unsafe { CreatePopupMenu() };
        if root.is_null() {
            return None;
        }
        let mut menu = Self {
            root,
            items: vec![],
        };
        let check = |yes| if yes { MF_CHECKED } else { 0 };
        menu.item(root, "Open SnapInk", Choice::Open, 0);
        separator(root);
        for (index, (label, action)) in [
            ("Capture", Choice::Capture),
            ("Capture with OCR", Choice::Read),
        ]
        .into_iter()
        .enumerate()
        {
            let mut title = label.to_owned();
            if active[index] {
                title.push_str(&format!("\t{}", p.shortcuts[index].label()))
            }
            if !active[index] {
                title.push_str("\tShortcut unavailable");
            }
            menu.item(root, &title, action, 0);
        }
        separator(root);
        let options = submenu(root, "Settings", false)?;
        for (i, name) in ["Screenshot (editor open)", "Capture + OCR (editor open)"]
            .into_iter()
            .enumerate()
        {
            let branch = submenu(options, name, false)?;
            for output in Output::ALL {
                menu.item(
                    branch,
                    output.label(i),
                    Choice::After(i, output),
                    check(output == p.output[i]),
                );
            }
        }
        separator(options);
        let langs = submenu(options, "OCR language", false)?;
        for (tag, name) in crate::ocr::languages().iter() {
            menu.item(
                langs,
                &name.replace('&', "&&"),
                Choice::Language(crate::ocr::language_id(*tag)),
                check(*tag == p.language),
            );
        }
        let modes = submenu(options, "Capture mode", false)?;
        for mode in Mode::ALL {
            menu.item(
                modes,
                mode.label(),
                Choice::Mode(mode),
                check(mode == p.mode),
            );
        }
        let area = p.fixed.map_or("Set fixed region...".to_owned(), |a| {
            format!("Set fixed region...  ({} x {})", a.w, a.h)
        });
        menu.item(options, &area, Choice::SetArea, 0);
        separator(options);
        for (i, name) in ["Capture shortcut", "OCR shortcut"].into_iter().enumerate() {
            let key = p.shortcuts[i];
            let title = format!(
                "{name}\t{}{}",
                key.label(),
                if active[i] { "" } else { " (unavailable)" }
            );
            let modifiers = submenu(options, &title, false)?;
            for (mods, label) in settings::MODS {
                let keys = submenu(modifiers, label, key.mods == mods)?;
                // Columns keep the entire key list visible even on smaller displays.
                for vk in settings::keys() {
                    let candidate = Shortcut { mods, key: vk };
                    if !candidate.valid() {
                        continue;
                    }
                    let mut flags = check(key == candidate);
                    if mods != 0 && matches!(vk, 0x41 | 0x4e | 0x70) {
                        flags |= MF_MENUBARBREAK
                    }
                    if candidate == p.shortcuts[1 - i] {
                        flags |= MF_GRAYED
                    }
                    menu.item(
                        keys,
                        &settings::key_name(vk),
                        Choice::Bind(i, candidate),
                        flags,
                    );
                }
            }
        }
        separator(options);
        if let Some(on) = startup {
            menu.item(
                options,
                "Start in tray at sign-in",
                Choice::Startup(!on),
                check(on),
            );
        } else {
            append(options, MF_GRAYED, 0, "Startup setting unavailable");
        }
        append(options, MF_GRAYED, 0, "In tray: Copy and keep in Dashboard");
        if !status.is_empty() {
            let line = status
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(72)
                .collect::<String>();
            append(root, MF_GRAYED, 0, &line.replace('&', "&&"));
        }
        separator(root);
        menu.item(root, "Exit SnapInk", Choice::Quit, 0);
        Some(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parked_pointer_and_submenu_crossing_do_not_dismiss() {
        let start = Instant::now();
        let origin = POINT { x: -35, y: 70 };
        let mut popup = Popup::new(origin, null_mut(), null_mut());
        let off = POINT { x: -51, y: 60 };
        let sub = POINT { x: -340, y: 130 };
        let t = |ms| start + Duration::from_millis(ms);
        assert!(!popup.should_close(origin, false, t(0)));
        assert!(!popup.should_close(origin, false, t(1000)));
        assert!(!popup.should_close(off, false, t(1050)));
        assert!(!popup.should_close(sub, true, t(1320)));
        assert!(!popup.should_close(sub, true, t(1800)));
        assert!(!popup.should_close(off, false, t(1820)));
        assert!(!popup.should_close(off, false, t(2169)));
        assert!(popup.should_close(off, false, t(2170)));
    }

    #[test]
    fn tray_mouse_move_cannot_repost_itself() {
        let tray = Tray::new();
        let hwnd = tray.hwnd();
        assert!(!hwnd.is_null());
        let mut msg = MSG::default();
        unsafe {
            for _ in 0..100 {
                SendMessageW(hwnd, ICON, 0, WM_MOUSEMOVE as isize);
            }
            assert_eq!(PeekMessageW(&mut msg, hwnd, ICON, CLICK, PM_REMOVE), 0);
            SendMessageW(hwnd, ICON, 0, WM_RBUTTONUP as isize);
            assert_ne!(PeekMessageW(&mut msg, hwnd, ICON, CLICK, PM_REMOVE), 0);
            assert_eq!(msg.message, CLICK);
            DispatchMessageW(&msg);
            assert_eq!(PeekMessageW(&mut msg, hwnd, ICON, CLICK, PM_REMOVE), 0);
        }
    }

    #[test]
    #[ignore = "Opens real Windows menus. Run alone on an idle desktop."]
    fn popup_releases_focus_and_defers_one_hotkey() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let tray = Tray::new();
        let hwnd = tray.hwnd();
        let tid = unsafe { GetWindowThreadProcessId(hwnd, null_mut()) };
        let ctrl = || unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
        for hotkey in [false, true, false, true] {
            let initial = ctrl();
            let target = hwnd as isize;
            let helper = std::thread::spawn(move || unsafe {
                let mut info = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                for _ in 0..500 {
                    GetGUIThreadInfo(tid, &mut info);
                    if !info.hwndMenuOwner.is_null() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                let owner = info.hwndMenuOwner;
                let tray = target as HWND;
                for _ in 0..50 {
                    PostMessageW(tray, ICON, 0, WM_MOUSEMOVE as isize);
                }
                if hotkey {
                    PostMessageW(tray, WM_HOTKEY, 1, (0x34 << 16) | 6);
                } else if !owner.is_null() {
                    PostMessageW(owner, WM_CANCELMODE, 0, 0);
                }
                for _ in 0..100 {
                    if IsWindow(owner) == 0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if !owner.is_null() && IsWindow(owner) != 0 {
                    PostMessageW(owner, WM_CANCELMODE, 0, 0);
                    return false;
                }
                !owner.is_null() && owner != tray
            });
            let result = tray.menu(Prefs::default(), [true; 2], "");
            assert!(helper.join().unwrap());
            assert_eq!(result, None);
            assert!(POPUP.get().is_none());
            unsafe {
                let mut msg = MSG::default();
                assert_eq!(
                    PeekMessageW(&mut msg, hwnd, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0,
                    hotkey
                );
                if hotkey {
                    assert_eq!((msg.wParam, msg.lParam), (1, (0x34 << 16) | 6));
                }
                assert_eq!(
                    PeekMessageW(&mut msg, hwnd, WM_HOTKEY, WM_HOTKEY, PM_REMOVE),
                    0
                );
                assert!(GetActiveWindow().is_null());
                assert!(GetCapture().is_null());
                assert!(GetFocus().is_null());
            }
            assert_eq!(ctrl(), initial);
        }
    }

    fn child(menu: HMENU, pos: i32) -> HMENU {
        let sub = unsafe { GetSubMenu(menu, pos) };
        assert!(!sub.is_null());
        sub
    }
    fn item(menu: &Menu, branch: HMENU, pos: i32) -> (Choice, bool) {
        let id = unsafe { GetMenuItemID(branch, pos) };
        let flags = unsafe { GetMenuState(branch, pos as u32, MF_BYPOSITION) };
        assert_ne!(flags, u32::MAX);
        (menu.chosen(id as usize).unwrap(), flags & MF_CHECKED != 0)
    }
    #[test]
    fn windows_settings_submenu_maps_commands_and_marks_current_values() {
        let mut prefs = Prefs::default();
        for startup in [false, true] {
            let menu = Menu::new(prefs, [true, true], Some(startup), "").unwrap();
            assert_eq!(menu.chosen(0), None);
            assert_eq!(item(&menu, menu.root, 0).0, Choice::Open);
            let options = child(menu.root, 5);
            let languages = crate::ocr::languages();
            let language_menu = child(options, 3);
            for (i, (tag, _)) in languages.iter().enumerate() {
                assert_eq!(
                    item(&menu, language_menu, i as i32),
                    (
                        Choice::Language(crate::ocr::language_id(*tag)),
                        prefs.language == *tag
                    )
                );
            }
            assert_eq!(
                unsafe { GetMenuItemCount(language_menu) },
                languages.len() as i32
            );
            for i in 0..2 {
                let branch = child(options, i);
                for (j, out) in Output::ALL.into_iter().enumerate() {
                    assert_eq!(
                        item(&menu, branch, j as i32),
                        (
                            Choice::After(i as usize, out),
                            prefs.output[i as usize] == out
                        )
                    );
                }
                let mods = child(options, 7 + i);
                assert_eq!(
                    unsafe { GetMenuItemCount(mods) },
                    settings::MODS.len() as i32
                );
                let keys = child(mods, 0);
                let shortcut = prefs.shortcuts[i as usize];
                assert_eq!(
                    item(&menu, keys, 4 + i),
                    (Choice::Bind(i as usize, shortcut), true)
                );
            }
            assert_eq!(
                item(&menu, options, 10),
                (Choice::Startup(!startup), startup)
            );
            assert_eq!(item(&menu, options, 5).0, Choice::SetArea);
            assert_ne!(
                unsafe { GetMenuState(options, 11, MF_BYPOSITION) } & MF_GRAYED,
                0
            );
            assert_eq!(
                item(&menu, child(options, 4), 0),
                (Choice::Mode(Mode::Free), true)
            );
            prefs.output.reverse();
        }
    }
}

#[test]
fn stray_release_cannot_open_parked_editor() {
    let icon = Tray::new();
    let hwnd = icon.hwnd();
    let mut msg = MSG::default();
    unsafe {
        SendMessageW(hwnd, ICON, 0, WM_LBUTTONUP as isize);
        assert_eq!(PeekMessageW(&mut msg, hwnd, CLICK, CLICK, PM_REMOVE), 0);
        SendMessageW(hwnd, ICON, 0, WM_LBUTTONDOWN as isize);
        SendMessageW(hwnd, ICON, 0, WM_LBUTTONUP as isize);
        assert_ne!(PeekMessageW(&mut msg, hwnd, CLICK, CLICK, PM_REMOVE), 0);
        assert!(icon.take_open_click());
        assert!(!icon.take_open_click());
        // A queued down before a shortcut and an up after selection must
        // never be interpreted as one intentional click.
        for button in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
            assert_ne!(PostMessageW(hwnd, ICON, 0, button as isize), 0);
            assert_ne!(PeekMessageW(&mut msg, hwnd, ICON, ICON, PM_REMOVE), 0);
            DispatchMessageW(&msg);
            if button == WM_LBUTTONDOWN {
                icon.reset_click();
            }
        }
        assert_eq!(PeekMessageW(&mut msg, hwnd, CLICK, CLICK, PM_REMOVE), 0);
        SendMessageW(hwnd, ICON, 0, WM_LBUTTONDOWN as isize);
        SendMessageW(hwnd, ICON, 0, WM_LBUTTONUP as isize);
        icon.reset_click();
        assert_ne!(PeekMessageW(&mut msg, hwnd, CLICK, CLICK, PM_REMOVE), 0);
        assert!(!icon.take_open_click());
    }
}
