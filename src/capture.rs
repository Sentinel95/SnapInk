use crate::{
    editor,
    native::Surface,
    output::{self, Delivery},
    recent::Recent,
    settings::{self, Area, Mode, Output, Prefs, Shortcut},
    tray::{self, Choice},
};
use eframe::egui::Context;
use image::RgbaImage;
use std::{
    ptr::{null, null_mut},
    sync::Arc,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const REQUEST: u32 = WM_APP + 77;
const SET_MODE: u32 = WM_APP + 78;
const REBIND: u32 = WM_APP + 79;
const HIDE: u32 = WM_APP + 80;
const SET_OUTPUT: u32 = WM_APP + 81;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[derive(Clone, Copy)]
pub enum Action {
    Capture,
    Read,
    SetArea,
}
pub enum Event {
    Ready(u32, [bool; 2], bool),
    Config(Prefs, [bool; 2]),
    Startup(bool),
    Copied(&'static str),
    Recent { id: u64, background: bool },
    Image(Arc<RgbaImage>, bool),
    Error(String),
    Quit,
    Tray(bool),
}
pub fn request(tid: u32, action: Action) -> bool {
    post(tid, REQUEST, action as usize, 0)
}
pub fn mode(tid: u32, value: Mode) -> bool {
    post(tid, SET_MODE, value as usize, 0)
}
pub fn after(tid: u32, index: usize, value: Output) -> bool {
    post(tid, SET_OUTPUT, index, value as isize)
}
pub fn bind(tid: u32, index: usize, key: Shortcut) -> bool {
    post(tid, REBIND, index, ((key.mods << 8) | key.key) as isize)
}
pub fn hide(tid: u32, owner: isize) -> bool {
    // Mark the editor before posting. WM_HOTKEY can jump ahead of HIDE.
    editor::park(owner);
    if post(tid, HIDE, 0, 0) {
        true
    } else {
        editor::open(owner as HWND);
        false
    }
}
pub fn stop(tid: u32) {
    post(tid, WM_QUIT, 0, 0);
}
fn post(tid: u32, what: u32, w: usize, l: isize) -> bool {
    tid != 0 && unsafe { PostThreadMessageW(tid, what, w, l) != 0 }
}

struct Bindings([Option<i32>; 2], HWND);
impl Bindings {
    fn set(&mut self, i: usize, keys: &mut [Shortcut; 2], key: Shortcut) -> Result<(), String> {
        let owner = self.1;
        self.change(
            i,
            keys,
            key,
            |id| unsafe { RegisterHotKey(owner, id, key.mods | MOD_NOREPEAT, key.key) != 0 },
            |old| unsafe {
                UnregisterHotKey(owner, old);
            },
        )
    }
    fn change(
        &mut self,
        i: usize,
        keys: &mut [Shortcut; 2],
        key: Shortcut,
        register: impl FnOnce(i32) -> bool,
        release: impl FnOnce(i32),
    ) -> Result<(), String> {
        if !key.valid() {
            return Err("Choose a modifier for a letter or number.".into());
        }
        if key == keys[1 - i] {
            return Err("Use different shortcuts for capture and OCR.".into());
        }
        if keys[i] == key && self.0[i].is_some() {
            return Ok(());
        }
        // Reserve the new combination before releasing the previous one.
        let id = (1..=3).find(|id| !self.0.contains(&Some(*id))).unwrap();
        if !register(id) {
            return Err(format!(
                "{} is unavailable. Choose another combination.",
                key.label()
            ));
        }
        if let Some(old) = self.0[i].replace(id) {
            release(old)
        }
        keys[i] = key;
        Ok(())
    }
    fn active(&self) -> [bool; 2] {
        self.0.map(|v| v.is_some())
    }
}
impl Drop for Bindings {
    fn drop(&mut self) {
        for id in self.0.into_iter().flatten() {
            unsafe {
                UnregisterHotKey(self.1, id);
            }
        }
    }
}

pub fn start(
    owner: isize,
    ctx: Context,
    mut prefs: Prefs,
    recent: Recent,
) -> (Receiver<Event>, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || unsafe {
        let hwnd = owner as HWND;
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut msg = MSG::default();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();
        let icon = tray::Tray::new();
        let mut bindings = Bindings([None; 2], icon.hwnd());
        for (i, key) in prefs.shortcuts.into_iter().enumerate() {
            let _ = bindings.set(i, &mut prefs.shortcuts, key);
        }
        let emit = |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        };
        let mut summary = String::new();
        let fail = |message: String, summary: &mut String| {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                icon.error(&message);
            }
            summary.clone_from(&message);
            emit(Event::Error(message));
        };
        let save = |prefs: Prefs, active, summary: &mut String| {
            emit(Event::Config(prefs, active));
            if let Err(e) = prefs.save() {
                fail(format!("Could not save settings. {e}"), summary)
            } else {
                summary.clear();
            }
        };
        let has_tray = icon.add();
        if !has_tray && editor::parked(hwnd) {
            editor::open(hwnd);
        }
        let mut attempts = 0;
        let mut retry = if has_tray {
            0
        } else {
            SetTimer(null_mut(), 0, 2000, None)
        };
        emit(Event::Ready(tid, bindings.active(), has_tray));
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsWindow(hwnd) == 0 {
                break;
            }
            let from_tray = matches!(msg.message, tray::ICON | tray::CLICK);
            let choice = match msg.message {
                tray::ICON | tray::CLICK => match msg.lParam as u32 {
                    WM_LBUTTONUP => Choice::Open,
                    WM_RBUTTONUP => match icon.menu(prefs, bindings.active(), &summary) {
                        Some(choice) => choice,
                        None => continue,
                    },
                    _ => continue,
                },
                WM_TIMER if retry != 0 && msg.wParam == retry => {
                    attempts += 1;
                    let ok = icon.present();
                    if ok || attempts >= 10 {
                        KillTimer(null_mut(), retry);
                        retry = 0;
                    }
                    if ok {
                        emit(Event::Tray(true));
                    }
                    continue;
                }
                tray::RECREATE => {
                    let ok = icon.add();
                    if !ok {
                        editor::open(hwnd);
                        if retry == 0 {
                            attempts = 0;
                            retry = SetTimer(null_mut(), 0, 2000, None);
                        }
                    }
                    emit(Event::Tray(ok));
                    continue;
                }
                HIDE => {
                    if !icon.present() {
                        editor::open(hwnd);
                        emit(Event::Tray(false));
                    }
                    continue;
                }
                tray::OPEN => Choice::Open,
                tray::EXIT => Choice::Quit,
                SET_MODE if msg.wParam < Mode::ALL.len() => Choice::Mode(Mode::ALL[msg.wParam]),
                SET_OUTPUT if msg.wParam < 2 && (0..2).contains(&msg.lParam) => {
                    Choice::After(msg.wParam, Output::ALL[msg.lParam as usize])
                }
                REBIND if msg.wParam < 2 => Choice::Bind(
                    msg.wParam,
                    Shortcut {
                        key: msg.lParam as u32 & 255,
                        mods: msg.lParam as u32 >> 8,
                    },
                ),
                WM_HOTKEY => match bindings
                    .0
                    .iter()
                    .position(|id| *id == Some(msg.wParam as i32))
                {
                    Some(0) => Choice::Capture,
                    Some(1) => Choice::Read,
                    _ => continue,
                },
                tray::CAPTURE => Choice::Capture,
                tray::OCR => Choice::Read,
                REQUEST if msg.wParam == Action::SetArea as usize => Choice::SetArea,
                REQUEST if msg.wParam == Action::Read as usize => Choice::Read,
                REQUEST => Choice::Capture,
                _ => {
                    DispatchMessageW(&msg);
                    continue;
                }
            };
            let action = match choice {
                Choice::Open => {
                    editor::open(hwnd);
                    ctx.request_repaint();
                    continue;
                }
                Choice::Quit => {
                    emit(Event::Quit);
                    continue;
                }
                Choice::Startup(on) => {
                    match settings::set_startup(on) {
                        Ok(()) => {
                            summary.clear();
                            emit(Event::Startup(on))
                        }
                        Err(e) => fail(format!("Startup setting unchanged. {e}"), &mut summary),
                    }
                    continue;
                }
                Choice::Mode(_) | Choice::After(..) | Choice::Bind(..) => {
                    match apply_setting(choice, &mut prefs, &mut bindings) {
                        Ok(()) => save(prefs, bindings.active(), &mut summary),
                        Err(e) => fail(e, &mut summary),
                    }
                    continue;
                }
                Choice::Capture => Action::Capture,
                Choice::Read => Action::Read,
                Choice::SetArea => Action::SetArea,
            };
            if IsWindowEnabled(hwnd) == 0 {
                continue;
            }
            let visible = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
            let background = editor::parked(hwnd) || !visible;
            if visible {
                ShowWindowAsync(hwnd, SW_HIDE);
                for _ in 0..40 {
                    if IsWindowVisible(hwnd) == 0 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(8));
                }
            }
            if visible || from_tray || matches!(msg.message, tray::OCR | tray::CAPTURE) {
                thread::sleep(Duration::from_millis(100));
                DwmFlush();
            }
            let result = if visible && IsWindowVisible(hwnd) != 0 {
                Err("Could not hide SnapInk. Try again.".into())
            } else {
                take(prefs, action)
            };
            // Restore only a previously visible editor. A tray setting, cancel,
            // error or direct copy must never activate a hidden editor.
            let background = background || editor::parked(hwnd);
            if !background {
                ShowWindowAsync(hwnd, SW_SHOWNA);
            }
            match result {
                Ok(Some((image, area))) => {
                    if let Some(area) = area {
                        prefs.fixed = Some(area);
                        prefs.mode = Mode::Fixed;
                        save(prefs, bindings.active(), &mut summary);
                    }
                    if let Some(image) = image {
                        let read = matches!(action, Action::Read);
                        match finish_capture(
                            &recent,
                            image,
                            read,
                            prefs,
                            background,
                            emit,
                            output::copy,
                        ) {
                            Ok(Delivery::Preview(image, read)) => {
                                summary.clear();
                                emit(Event::Image(image, read));
                            }
                            Ok(Delivery::Copied(message)) => {
                                summary = message.to_owned();
                                emit(Event::Copied(message));
                            }
                            Err(e) => fail(e, &mut summary),
                        }
                    }
                }
                Ok(None) => ctx.request_repaint(),
                Err(e) => fail(e, &mut summary),
            }
        }
    });
    (rx, worker)
}

fn finish_capture(
    recent: &Recent,
    image: RgbaImage,
    read: bool,
    prefs: Prefs,
    background: bool,
    emit: impl FnOnce(Event),
    write: impl FnOnce(output::Content<'_>) -> Result<(), String>,
) -> Result<Delivery, String> {
    let image = Arc::new(image);
    let id = recent.add(image.clone(), prefs.mode, read);
    emit(Event::Recent { id, background });
    // An editor preview is only meaningful when the user has the editor open.
    let outputs = if background {
        [Output::Clipboard; 2]
    } else {
        prefs.output
    };
    output::deliver(image, read, outputs, write)
}

fn apply_setting(choice: Choice, prefs: &mut Prefs, bindings: &mut Bindings) -> Result<(), String> {
    match choice {
        Choice::Mode(mode) => prefs.mode = mode,
        Choice::After(index, output) if index < 2 => prefs.output[index] = output,
        Choice::Bind(i, key) if i < 2 => bindings.set(i, &mut prefs.shortcuts, key)?,
        _ => return Err("Invalid capture setting.".into()),
    }
    Ok(())
}

fn desktop(area: Area) -> Result<Surface, String> {
    let mut screen = Surface::new(area.w, area.h)?;
    unsafe {
        let desktop = GetDC(null_mut());
        if desktop.is_null() {
            return Err("The desktop is unavailable.".into());
        }
        let ok = BitBlt(
            screen.dc,
            0,
            0,
            area.w,
            area.h,
            desktop,
            area.x,
            area.y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(null_mut(), desktop);
        if ok == 0 {
            return Err("Windows could not capture this screen.".into());
        }
    }
    screen.bytes(); // flush GDI before reading the DIB
    Ok(screen)
}
type Shot = (Option<RgbaImage>, Option<Area>);
fn take(prefs: Prefs, action: Action) -> Result<Option<Shot>, String> {
    let bounds = unsafe {
        Area {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    };
    capture_in(bounds, prefs, action, desktop)
}
fn capture_in(
    bounds: Area,
    prefs: Prefs,
    action: Action,
    read_screen: impl FnOnce(Area) -> Result<Surface, String>,
) -> Result<Option<Shot>, String> {
    let setup = matches!(action, Action::SetArea);
    let mode = if setup { Mode::Fixed } else { prefs.mode };
    if mode == Mode::Fixed
        && !setup
        && let Some(a) = prefs.fixed
    {
        if !a.inside(bounds)
            || unsafe {
                MonitorFromRect(
                    &RECT {
                        left: a.x,
                        top: a.y,
                        right: a.x + a.w,
                        bottom: a.y + a.h,
                    },
                    MONITOR_DEFAULTTONULL,
                )
                .is_null()
            }
        {
            return Err("Fixed region is off screen. Click Set area to draw a new one.".into());
        }
        return Ok(Some((Some(read_screen(a)?.image(0, 0, a.w, a.h)), None)));
    }
    let mut screen = read_screen(bounds)?;
    if mode == Mode::Full {
        return Ok(Some((Some(screen.image(0, 0, bounds.w, bounds.h)), None)));
    }
    let windows = if mode == Mode::Window {
        app_windows(bounds)
    } else {
        vec![]
    };
    if mode == Mode::Window && windows.is_empty() {
        return Err("No visible app windows. Open a window and try again.".into());
    }
    let Some(a) = select(&mut screen, bounds.x, bounds.y, mode, &windows)? else {
        return Ok(None);
    };
    let saved = (mode == Mode::Fixed).then_some(Area {
        x: a.x + bounds.x,
        y: a.y + bounds.y,
        ..a
    });
    Ok(Some((
        (!setup).then(|| screen.image(a.x, a.y, a.w, a.h)),
        saved,
    )))
}

// Enumerate once, before the overlay appears, so hit testing follows the frozen frame's z order.
fn app_windows(bounds: Area) -> Vec<Area> {
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || hwnd == GetShellWindow()
                || hwnd == GetDesktopWindow()
            {
                return 1;
            }
            let mut class = [0u16; 128];
            let n = GetClassNameW(hwnd, class.as_mut_ptr(), 128);
            if matches!(
                String::from_utf16_lossy(&class[..n as usize]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            if cloaked != 0 || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 {
                return 1;
            }
            let mut rect = RECT::default();
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut rect).cast(),
                size_of::<RECT>() as u32,
            ) < 0
                && GetWindowRect(hwnd, &mut rect) == 0
            {
                return 1;
            }
            let (bounds, windows) = &mut *(data as *mut (Area, Vec<Area>));
            if let Some(area) = clipped(*bounds, rect) {
                windows.push(area)
            }
        }
        1
    }
    let mut result = (bounds, Vec::<Area>::new());
    unsafe {
        EnumWindows(Some(visit), (&raw mut result) as isize);
    }
    result.1
}
fn clipped(b: Area, r: RECT) -> Option<Area> {
    let left = r.left.max(b.x);
    let top = r.top.max(b.y);
    let right = r.right.min(b.x + b.w);
    let bottom = r.bottom.min(b.y + b.h);
    (right > left && bottom > top).then(|| Area {
        x: left - b.x,
        y: top - b.y,
        w: right - left,
        h: bottom - top,
    })
}

fn selection(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    (
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}

fn select(
    screen: &mut Surface,
    x: i32,
    y: i32,
    mode: Mode,
    windows: &[Area],
) -> Result<Option<Area>, String> {
    let (w, h) = (screen.w, screen.h);
    let mut shade = Surface::new(w, h)?;
    let buffer = Surface::new(w, h)?;
    for (d, s) in shade.bytes().iter_mut().zip(screen.bytes()) {
        *d = (*s as u16 * 145 / 255) as u8
    }
    unsafe {
        let instance = GetModuleHandleW(null());
        let name = w!("SnapInk.FrozenSelection");
        let class = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_CROSS),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            name,
            w!("SnapInk selection"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err("Cannot open selection overlay.".into());
        }
        // Opt out of the Shell's full-screen detection before the first show.
        // Otherwise Windows can briefly enable Do Not Disturb during selection.
        let non_rude = w!("NonRudeHWND");
        if SetPropW(window, non_rude, 1usize as HANDLE) == 0 {
            DestroyWindow(window);
            return Err("Cannot prepare the selection overlay.".into());
        }
        #[cfg(test)]
        assert_eq!(GetPropW(window, non_rude) as usize, 1);
        ShowWindow(window, SW_SHOW);
        SetWindowPos(window, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
        SetForegroundWindow(window);
        SetFocus(window);
        SetTimer(window, 1, 250, None);
        #[cfg(test)]
        {
            // Exercise the actual native message loop with a synthetic bitmap.
            if x == 0 {
                PostMessageW(window, WM_LBUTTONDOWN, 1, (81 << 16) | 155);
                PostMessageW(window, WM_MOUSEMOVE, 1, (15 << 16) | 19);
                PostMessageW(window, WM_LBUTTONUP, 0, (11 << 16) | 20);
            } else {
                PostMessageW(window, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            }
        }
        let mut start = None;
        let mut msg = MSG::default();
        let mut result = None;
        let mut focused = false;
        let mut ticks = 0;
        let mut pos = POINT::default();
        GetCursorPos(&mut pos);
        let mut current = (pos.x - x, pos.y - y);
        let font = CreateFontW(-17, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, w!("Segoe UI"));
        'overlay: loop {
            let dc = buffer.dc;
            BitBlt(dc, 0, 0, w, h, shade.dc, 0, 0, SRCCOPY);
            let target_area = |point| windows.iter().copied().find(|a| a.contains(point));
            let highlight = if mode == Mode::Window {
                target_area(current)
            } else {
                start.map(|a| {
                    let (x, y, dx, dy) = selection(a, current);
                    Area {
                        x,
                        y,
                        w: dx + 1,
                        h: dy + 1,
                    }
                })
            };
            let hint = if let Some(Area {
                x: left,
                y: top,
                w: width,
                h: height,
            }) = highlight
            {
                BitBlt(dc, left, top, width, height, screen.dc, left, top, SRCCOPY);
                let outline = RECT {
                    left: left - 1,
                    top: top - 1,
                    right: left + width + 1,
                    bottom: top + height + 1,
                };
                FrameRect(dc, &outline, GetStockObject(WHITE_BRUSH) as HBRUSH);
                if mode == Mode::Window {
                    format!("  Click window   /   {width} x {height}   /   Esc to cancel  ")
                } else {
                    format!("  {width} x {height}  ")
                }
            } else if mode == Mode::Window {
                "  Click an app window    /    Esc to cancel  ".to_owned()
            } else if mode == Mode::Fixed {
                "  Drag to set fixed region    /    Esc to cancel  ".to_owned()
            } else {
                "  Drag to capture    /    Esc to cancel  ".to_owned()
            };
            let text: Vec<_> = hint.encode_utf16().collect();
            let prev = SelectObject(dc, font);
            SetTextColor(dc, 0xffffff);
            SetBkColor(dc, 0x221b18);
            let mut size = SIZE::default();
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as _, &mut size);
            let tx = if current.0 + size.cx + 25 > w {
                current.0 - size.cx - 15
            } else {
                current.0 + 15
            };
            let ty = if current.1 + size.cy + 30 > h {
                current.1 - size.cy - 16
            } else {
                current.1 + 20
            };
            TextOutW(dc, tx.max(0), ty.max(0), text.as_ptr(), text.len() as _);
            SelectObject(dc, prev);
            let target = GetDC(window);
            if target.is_null() {
                break;
            }
            BitBlt(target, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            ReleaseDC(window, target);
            ValidateRect(window, null());
            loop {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    PostQuitMessage(0);
                    break 'overlay;
                }
                if IsWindow(window) == 0 {
                    break 'overlay;
                }
                match msg.message {
                    WM_RBUTTONDOWN | WM_CLOSE => break 'overlay,
                    WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break 'overlay,
                    WM_TIMER => {
                        ticks += 1;
                        if GetForegroundWindow() == window {
                            focused = true
                        } else if focused || ticks > 8 {
                            break 'overlay;
                        }
                    }
                    WM_PAINT => {
                        ValidateRect(window, null());
                        break;
                    }
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                        let px = (msg.lParam as i16 as i32).clamp(0, w - 1);
                        let py = ((msg.lParam >> 16) as i16 as i32).clamp(0, h - 1);
                        current = (px, py);
                        if mode == Mode::Window {
                            if msg.message == WM_LBUTTONUP
                                && let Some(a) = target_area(current)
                            {
                                result = Some(a);
                                break 'overlay;
                            }
                            break;
                        }
                        if msg.message == WM_LBUTTONDOWN {
                            start = Some(current);
                            SetCapture(window);
                        }
                        if msg.message == WM_LBUTTONUP
                            && let Some(a) = start.take()
                        {
                            ReleaseCapture();
                            let (l, t, r, b) = selection(a, current);
                            if r >= 1 && b >= 1 {
                                result = Some(Area {
                                    x: l,
                                    y: t,
                                    w: r + 1,
                                    h: b + 1,
                                });
                                break 'overlay;
                            }
                        }
                        break;
                    }
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
        ReleaseCapture();
        KillTimer(window, 1);
        ShowWindow(window, SW_HIDE);
        RemovePropW(window, non_rude);
        DestroyWindow(window);
        DeleteObject(font);
        Ok(result)
    }
}

#[test]
fn native_drag_and_escape() {
    let mut sample = Surface::new(350, 145).unwrap();
    for p in sample.bytes().as_chunks_mut::<4>().0 {
        p.copy_from_slice(&[12, 34, 56, 0])
    }
    let a = select(&mut sample, 0, 0, Mode::Free, &[]).unwrap().unwrap();
    let img = sample.image(a.x, a.y, a.w, a.h);
    assert_eq!(img.dimensions(), (136, 71));
    assert_eq!(img[(60, 15)].0, [56, 34, 12, 255]);
    assert!(
        select(&mut sample, 1, 0, Mode::Fixed, &[])
            .unwrap()
            .is_none()
    );
    let target = Area {
        x: 10,
        y: 10,
        w: 95,
        h: 52,
    };
    let back = Area {
        x: 0,
        y: 0,
        w: 300,
        h: 120,
    };
    assert_eq!(
        select(&mut sample, 0, 0, Mode::Window, &[target, back]).unwrap(),
        Some(target)
    );
}
#[test]
fn reverse_selection() {
    assert_eq!(selection((160, 83), (20, 11)), (20, 11, 140, 72));
}

#[test]
fn fixed_setup_and_reuse_with_ocr() {
    let bounds = Area {
        x: 0,
        y: 0,
        w: 900,
        h: 200,
    };
    let blank = |area: Area| Surface::new(area.w, area.h);
    let (unchanged, chosen) = capture_in(bounds, Prefs::default(), Action::SetArea, blank)
        .unwrap()
        .unwrap();
    assert!(unchanged.is_none());
    let area = chosen.unwrap();
    assert_eq!(
        area,
        Area {
            x: 20,
            y: 11,
            w: 136,
            h: 71
        }
    );
    let prefs = Prefs {
        mode: Mode::Fixed,
        fixed: Some(area),
        ..Default::default()
    };
    let (image, change) = capture_in(bounds, prefs, Action::Read, |a| {
        assert_eq!(a, area);
        let mut card = RgbaImage::from_pixel(a.w as u32, a.h as u32, image::Rgba([255; 4]));
        crate::native::label(&mut card, (9, 6), "4827", 43, [0, 0, 0, 255]).unwrap();
        let mut captured = blank(a)?;
        captured.bytes().copy_from_slice(&card);
        Ok(captured)
    })
    .unwrap()
    .unwrap();
    assert!(change.is_none());
    let image = image.unwrap();
    assert_eq!(image.dimensions(), (136, 71));
    assert!(crate::ocr::recognize(image).unwrap().contains("4827"));
    let offscreen = Prefs {
        fixed: Some(Area { x: 890, ..area }),
        ..prefs
    };
    assert!(capture_in(bounds, offscreen, Action::Capture, |_| panic!()).is_err());
}

#[test]
fn full_screen_does_not_reuse_fixed_rectangle() {
    let bounds = Area {
        x: -450,
        y: -100,
        w: 900,
        h: 200,
    };
    let prefs = Prefs {
        mode: Mode::Full,
        fixed: Some(Area {
            x: 0,
            y: 0,
            w: 30,
            h: 20,
        }),
        ..Prefs::default()
    };
    let (image, change) = capture_in(bounds, prefs, Action::Capture, |a| {
        assert_eq!(a, bounds);
        Surface::new(a.w, a.h)
    })
    .unwrap()
    .unwrap();
    assert_eq!(image.unwrap().dimensions(), (900, 200));
    assert!(change.is_none());
}

#[test]
fn clip_to_virtual_desktop() {
    let bounds = Area {
        x: -1920,
        y: -80,
        w: 4480,
        h: 1440,
    };
    let window = RECT {
        left: -2000,
        top: -60,
        right: -500,
        bottom: 1520,
    };
    assert_eq!(
        clipped(bounds, window),
        Some(Area {
            x: 0,
            y: 20,
            w: 1420,
            h: 1420
        })
    );
    assert!(
        !Area {
            x: 2560,
            y: 0,
            w: 12,
            h: 30
        }
        .inside(bounds)
    );
    assert!(
        Area {
            x: -1500,
            y: 0,
            w: 80,
            h: 90
        }
        .inside(bounds)
    );
    assert!(
        !Area {
            x: i32::MAX,
            y: 0,
            w: 2,
            h: 2
        }
        .inside(bounds)
    );
}
#[test]
fn shortcut_rollback_and_replacement() {
    let mut keys = Prefs::default().shortcuts;
    let before = keys;
    let mut b = Bindings([None; 2], null_mut());
    b.change(0, &mut keys, before[0], |id| id == 1, |_| panic!())
        .unwrap();
    b.change(1, &mut keys, before[1], |id| id == 2, |_| panic!())
        .unwrap();
    let next = Shortcut {
        mods: MOD_CONTROL | MOD_ALT,
        key: 0x50,
    };
    assert!(
        b.change(0, &mut keys, before[1], |_| panic!(), |_| panic!())
            .is_err()
    );
    assert!(
        b.change(0, &mut keys, next, |_| false, |_| panic!())
            .is_err()
    );
    assert_eq!(keys, before);
    assert_eq!(b.0, [Some(1), Some(2)]);
    let mut released = None;
    b.change(0, &mut keys, next, |id| id == 3, |id| released = Some(id))
        .unwrap();
    assert_eq!(released, Some(1));
    assert_eq!(keys, [next, before[1]]);
    assert_eq!(b.0, [Some(3), Some(2)]);
    b.0 = [None; 2];
}
#[test]
#[ignore = "Requires a Windows desktop with permission to register global shortcuts"]
fn hotkey_conflict_keeps_registered_binding() {
    let mut msg = MSG::default();
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
    }
    let mut keys = Prefs::default().shortcuts;
    let mut bindings = Bindings([None; 2], null_mut());
    let combo = |key| Shortcut {
        mods: MOD_ALT | MOD_SHIFT | MOD_CONTROL,
        key,
    };
    bindings.set(0, &mut keys, combo(0x79)).unwrap();
    bindings.set(1, &mut keys, combo(0x78)).unwrap();
    let old = keys;
    assert!(bindings.set(0, &mut keys, old[1]).is_err());
    assert_ne!(
        unsafe { RegisterHotKey(null_mut(), 9, combo(0).mods, 0x77) },
        0
    );
    assert!(bindings.set(0, &mut keys, combo(0x77)).is_err());
    assert_eq!(keys, old);
    assert_eq!(bindings.active(), [true, true]);
    unsafe {
        UnregisterHotKey(null_mut(), 9);
    }
    bindings.set(0, &mut keys, combo(0x77)).unwrap();
    assert_eq!(keys[0], combo(0x77));
}

#[test]
fn tray_and_editor_options_are_independent() {
    let mut prefs = Prefs::default();
    let mut bindings = Bindings([None; 2], null_mut());
    let keys = prefs.shortcuts;
    apply_setting(
        Choice::After(0, Output::Clipboard),
        &mut prefs,
        &mut bindings,
    )
    .unwrap();
    assert_eq!(prefs.output, [Output::Clipboard; 2]);
    apply_setting(Choice::After(1, Output::Preview), &mut prefs, &mut bindings).unwrap();
    apply_setting(Choice::Mode(Mode::Window), &mut prefs, &mut bindings).unwrap();
    assert_eq!(prefs.output, [Output::Clipboard, Output::Preview]);
    assert_eq!(prefs.mode, Mode::Window);
    assert_eq!(prefs.shortcuts, keys);
}

#[test]
fn tray_always_copies_newest_pixels_and_keeps_earlier_shots() {
    let recent = Recent::default();
    let mut prefs: Prefs =
        serde_json::from_str(r#"{"stay_in_tray":false,"output":["Preview","Preview"]}"#).unwrap();
    let mut clipboard = Vec::new();
    for (idx, mode) in Mode::ALL.into_iter().enumerate() {
        prefs.mode = mode;
        let n = idx as u8 + 1;
        let img = RgbaImage::from_pixel(12, 9, image::Rgba([n, 2, 3, 255]));
        let delivery = finish_capture(
            &recent,
            img,
            false,
            prefs,
            true,
            |event| {
                assert!(matches!(event,Event::Recent{background:true,id} if id==n as u64));
            },
            |content| {
                let output::Content::Image(pixels) = content else {
                    panic!()
                };
                assert_eq!(pixels, recent.snapshot()[0].image.as_ref());
                clipboard.push(pixels[(0, 0)][0]);
                Ok(())
            },
        )
        .unwrap();
        assert!(matches!(delivery, Delivery::Copied("Image copied")));
    }
    assert_eq!(clipboard, [1, 2, 3, 4]);
    assert_eq!(
        recent
            .snapshot()
            .iter()
            .map(|s| s.image[(0, 0)][0])
            .collect::<Vec<_>>(),
        [4, 3, 2, 1]
    );
    let result = finish_capture(
        &recent,
        RgbaImage::new(80, 80),
        false,
        prefs,
        false,
        |_| {},
        |_| panic!(),
    )
    .unwrap();
    assert!(matches!(result, Delivery::Preview(_, false)));
}

#[test]
fn tray_ocr_copies_text_and_keeps_image_even_with_preview_selected() {
    let recent = Recent::default();
    let prefs = Prefs {
        output: [Output::Preview; 2],
        ..Default::default()
    };
    let mut image = RgbaImage::from_pixel(700, 130, image::Rgba([255; 4]));
    crate::native::label(
        &mut image,
        (18, 14),
        "Test capture 4827",
        48,
        [0, 0, 0, 255],
    )
    .unwrap();
    let result = finish_capture(
        &recent,
        image.clone(),
        true,
        prefs,
        true,
        |_| {},
        |content| {
            let output::Content::Text(text) = content else {
                panic!()
            };
            assert!(text.contains("4827"));
            Ok(())
        },
    )
    .unwrap();
    assert!(matches!(result, Delivery::Copied("Text copied")));
    assert_eq!(*recent.snapshot()[0].image, image);
    let busy = finish_capture(
        &recent,
        image.clone(),
        false,
        prefs,
        true,
        |_| {},
        |_| Err("busy".into()),
    );
    assert_eq!(busy.unwrap_err(), "busy");
    assert_eq!(recent.len(), 2);
    assert_eq!(*recent.snapshot()[0].image, image);
}
