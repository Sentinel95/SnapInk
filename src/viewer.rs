//! External viewers need a file. Only create a temporary copy on explicit request.
use crate::recent::Capture;
use image::ImageEncoder;
use std::{
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::{BufWriter, Write},
    path::PathBuf,
};
#[cfg(windows)]
use std::{os::windows::ffi::OsStrExt, ptr::null};
#[cfg(windows)]
use windows::{
    Win32::{
        System::Com::{CoTaskMemFree, IDataObject},
        UI::Shell::{
            ASSOC_FILTER_RECOMMENDED, BHID_DataObject, IAssocHandler, IShellItem,
            SHAssocEnumHandlers, SHCreateItemFromParsingName,
        },
    },
    core::{PCWSTR, PWSTR, w},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Default,
    App(usize),
}

struct CopyFile {
    id: u64,
    path: PathBuf,
}
impl Drop for CopyFile {
    fn drop(&mut self) {
        // Never remove anything the viewer may have created beside our own file.
        let _ = fs::remove_file(&self.path);
        if let Some(dir) = self.path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

impl CopyFile {
    fn create(shot: &Capture) -> Result<Self, String> {
        let nonce = RandomState::new().hash_one((std::process::id(), shot.id));
        let dir = std::env::temp_dir().join(format!("SnapInk-{nonce:016x}"));
        fs::create_dir(&dir).map_err(|e| format!("Cannot prepare a temporary folder. {e}"))?;
        let path = dir.join(format!("Capture-{}.png", shot.id));
        let handle = File::create_new(&path).map_err(|e| {
            let _ = fs::remove_dir(&dir);
            format!("Cannot create temporary PNG. {e}")
        })?;
        let copy = Self { id: shot.id, path };
        let mut file = BufWriter::new(handle);
        let img = &shot.image;
        image::codecs::png::PngEncoder::new(&mut file)
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| format!("Cannot encode the capture. {e}"))?;
        file.flush()
            .map_err(|e| format!("Cannot finish the temporary PNG. {e}"))?;
        Ok(copy)
    }
}

#[derive(Default)]
pub struct Viewer {
    files: Vec<CopyFile>,
    #[cfg(windows)]
    pub apps: Vec<(String, IAssocHandler)>,
    #[cfg(target_os = "macos")]
    pub apps: Vec<(String, PathBuf)>,
    #[cfg(test)]
    pub requests: Vec<(Target, PathBuf)>,
}
impl Viewer {
    // Use the registered PNG handlers, including packaged apps. Keep the COM objects
    // on the same UI thread and never change the user's default association.
    #[cfg(target_os = "macos")]
    pub fn refresh(&mut self) {
        self.apps = crate::macos::viewers();
    }
    #[cfg(windows)]
    pub fn refresh(&mut self) {
        self.apps.clear();
        unsafe {
            let Ok(list) = SHAssocEnumHandlers(w!(".png"), ASSOC_FILTER_RECOMMENDED) else {
                return;
            };
            loop {
                let mut slot = [None];
                if list.Next(&mut slot, None).is_err() {
                    break;
                }
                let Some(handler) = slot[0].take() else { break };
                let label = take_name(handler.GetUIName());
                let registration = take_name(handler.GetName());
                // Some installations also advertise a display-only alias alongside
                // the real executable. It has no associated launch command.
                if !label.trim().is_empty()
                    && !registration.is_empty()
                    && (registration != label || registration.contains(['.', '\\', '!']))
                {
                    self.apps.push((label, handler));
                }
            }
        }
        self.apps
            .sort_by_cached_key(|(name, _)| name.to_lowercase());
        self.apps.dedup_by(|a, b| a.0 == b.0);
    }
    pub fn open(&mut self, owner: isize, shot: &Capture, target: Target) -> String {
        self.try_open(owner, shot, target).unwrap_or_else(|e| e)
    }

    fn try_open(&mut self, owner: isize, shot: &Capture, target: Target) -> Result<String, String> {
        #[cfg(all(target_os = "macos", not(test)))]
        let _ = owner;
        let copy = CopyFile::create(shot)?;
        #[cfg(test)]
        if owner == 0 {
            self.requests.push((target, copy.path.clone()));
            self.files.push(copy);
            return Ok("Opened test copy".into());
        }
        #[cfg(target_os = "macos")]
        {
            let mut cmd = std::process::Command::new("/usr/bin/open");
            if let Target::App(index) = target {
                let (_, app) = self.apps.get(index).ok_or("That viewer is unavailable.")?;
                cmd.arg("-a").arg(app);
            }
            let status = cmd.arg(&copy.path).status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("Could not open this capture. Try another viewer.".into());
            }
        }
        #[cfg(windows)]
        {
            let wide: Vec<u16> = copy.path.as_os_str().encode_wide().chain([0]).collect();
            match target {
                Target::Default => {
                    let code = unsafe {
                        ShellExecuteW(
                            owner as HWND,
                            w!("open").as_ptr(),
                            wide.as_ptr(),
                            null(),
                            null(),
                            SW_SHOWNORMAL,
                        )
                    } as isize;
                    if code <= 32 {
                        return Err(format!(
                            "Cannot launch the default viewer (error {code}). Try Open with..."
                        ));
                    }
                }
                Target::App(index) => {
                    let (_, handler) = self.apps.get(index).ok_or("That viewer is unavailable.")?;
                    invoke(handler, PCWSTR(wide.as_ptr()))
                        .map_err(|e| format!("Could not launch viewer. {e}"))?;
                }
            }
        }
        // Shell launch is asynchronous. Keep the file available for deferred reads.
        self.files.push(copy);
        Ok("Opened a temporary copy of the original capture".into())
    }

    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.files.retain(|file| keep(file.id));
    }
}

#[cfg(windows)]
unsafe fn take_name(value: windows::core::Result<PWSTR>) -> String {
    let Ok(ptr) = value else { return String::new() };
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let result = ptr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(ptr.as_ptr().cast()));
        result
    }
}

#[cfg(windows)]
fn invoke(handler: &IAssocHandler, path: PCWSTR) -> windows::core::Result<()> {
    unsafe {
        let file: IShellItem = SHCreateItemFromParsingName(path, None)?;
        let data: IDataObject = file.BindToHandler(None, &BHID_DataObject)?;
        handler.Invoke(&data)
    }
}
