//! Run in a separate process because the window station is process-wide.
//! A desktop by itself would still share the user's clipboard.
use crate::{native, output, settings::Output};
use std::{
    ffi::c_void,
    io,
    process::Command,
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::Duration,
};
use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};

type Handle = *mut c_void;
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, sa: *const c_void)
    -> Handle;
    fn SetProcessWindowStation(station: Handle) -> i32;
    fn GetProcessWindowStation() -> Handle;
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const c_void,
        flags: u32,
        access: u32,
        sa: *const c_void,
    ) -> Handle;
    fn SetThreadDesktop(desktop: Handle) -> i32;
    fn GetThreadDesktop(tid: u32) -> Handle;
    fn GetUserObjectInformationW(
        object: Handle,
        field: i32,
        data: *mut c_void,
        len: u32,
        needed: *mut u32,
    ) -> i32;
    fn OpenClipboard(owner: Handle) -> i32;
    fn CloseClipboard() -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

fn check(ok: bool) {
    assert!(
        ok,
        "Windows test isolation failed: {}",
        io::Error::last_os_error()
    );
}

fn check_name(object: Handle, expected: &str) {
    const UOI_NAME: i32 = 2;
    let mut buf = [0u16; 128];
    let mut bytes = 0;
    check(unsafe {
        GetUserObjectInformationW(
            object,
            UOI_NAME,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut bytes,
        ) != 0
    });
    let len = buf.iter().position(|&c| c == 0).unwrap();
    assert_eq!(String::from_utf16(&buf[..len]).unwrap(), expected);
}

fn private_station() -> Handle {
    const CWF_CREATE_ONLY: u32 = 1;
    const GENERIC_ALL: u32 = 0x10000000;
    let name = format!("SnapInkTest{}", std::process::id());
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // Keep both handles until the child exits. Never switch back or fall back
    // to WinSta0 if a sandbox prevents creating a private station.
    unsafe {
        let station = CreateWindowStationW(wide.as_ptr(), CWF_CREATE_ONLY, GENERIC_ALL, null());
        check(!station.is_null());
        check(SetProcessWindowStation(station) != 0);
        check_name(GetProcessWindowStation(), &name);
        let desktop = CreateDesktopW(wide.as_ptr(), null(), null(), 0, GENERIC_ALL, null());
        check(!desktop.is_null());
        check(SetThreadDesktop(desktop) != 0);
        check_name(GetThreadDesktop(GetCurrentThreadId()), &name);
        desktop
    }
}

fn paste_in_edit() -> String {
    unsafe {
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            null(),
            WS_POPUP,
            0,
            0,
            640,
            50,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        check(!edit.is_null());
        SendMessageW(edit, WM_PASTE, 0, 0);
        let mut buf = [0u16; 128];
        let len = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
        DestroyWindow(edit);
        String::from_utf16(&buf[..len as usize]).unwrap()
    }
}

#[test]
#[ignore = "Requires permission to create a private Windows window station"]
fn ocr_paste_in_private_station() {
    const CHILD: &str = "SNAPINK_PRIVATE_STATION_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "isolated_tests::ocr_paste_in_private_station",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        println!("{stdout}");
        assert!(
            result.status.success() && stdout.contains("Contended paste passed"),
            "Isolated child failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }
    check_paste(private_station() as usize);
}

#[test]
#[ignore = "Replaces the live clipboard with synthetic OCR text. Explicit consent required."]
fn live_text_paste() {
    assert_eq!(
        std::env::var("SNAPINK_ALLOW_TEST_TEXT").as_deref(),
        Ok("yes")
    );
    check_paste(0);
}

fn check_paste(desktop: usize) {
    let mut card = image::RgbaImage::from_pixel(700, 130, image::Rgba([255; 4]));
    native::label(&mut card, (18, 14), "Test capture 4827", 48, [0, 0, 0, 255]).unwrap();
    let result = output::deliver(card, true, [Output::Clipboard; 2], output::copy).unwrap();
    assert!(matches!(result, output::Delivery::Copied(_)));
    thread::sleep(Duration::from_millis(200));
    let text = paste_in_edit();
    assert!(
        text.contains("4827") && text.to_lowercase().contains("capture"),
        "{text:?}"
    );
    println!("Clean OCR paste passed");

    // Use a distinct value so a stale clipboard cannot satisfy the assertion.
    let expected = format!("{text} — 第二次");
    let (tx, rx) = mpsc::sync_channel(0);
    let holder = thread::spawn(move || unsafe {
        if desktop != 0 {
            check(SetThreadDesktop(desktop as Handle) != 0);
        }
        check((0..40).any(|_| {
            thread::sleep(Duration::from_millis(5));
            OpenClipboard(null_mut()) != 0
        }));
        tx.send(()).unwrap();
        thread::sleep(Duration::from_millis(120));
        check(CloseClipboard() != 0);
    });
    rx.recv().unwrap();
    let copied = output::copy(output::Content::Text(expected.clone()));
    holder.join().unwrap();
    copied.unwrap();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(paste_in_edit(), expected);
    println!("Contended paste passed");
}
