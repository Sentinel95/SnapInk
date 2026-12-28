use serde::{Deserialize, Serialize};
use std::{env, fs, io, path::PathBuf};
#[cfg(windows)]
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
#[cfg(windows)]
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
        UI::Input::KeyboardAndMouse::*,
    },
    core::w,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Free,
    Fixed,
    Window,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Output {
    #[default]
    Preview,
    Clipboard,
}

impl Output {
    pub const ALL: [Self; 2] = [Self::Preview, Self::Clipboard];
    pub fn label(self, index: usize) -> &'static str {
        match self {
            Self::Preview => "Preview in editor",
            Self::Clipboard if index == 1 => "Copy text to clipboard",
            Self::Clipboard => "Copy image to clipboard",
        }
    }
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Free, Self::Fixed, Self::Window, Self::Full];
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free capture",
            Self::Fixed => "Fixed region",
            Self::Window => "App window",
            Self::Full => "Full screen",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn valid(self) -> bool {
        self.w > 0
            && self.h > 0
            && self.x.checked_add(self.w).is_some()
            && self.y.checked_add(self.h).is_some()
    }
    #[cfg(windows)]
    pub fn inside(self, outer: Self) -> bool {
        self.valid()
            && outer.valid()
            && self.x >= outer.x
            && self.y >= outer.y
            && self.x + self.w <= outer.x + outer.w
            && self.y + self.h <= outer.y + outer.h
    }
    #[cfg(windows)]
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        self.valid()
            && (self.x..self.x + self.w).contains(&x)
            && (self.y..self.y + self.h).contains(&y)
    }
}

#[cfg(target_os = "macos")]
pub const MODS: [(u32, &str); 10] = [
    (6, "Ctrl + Shift"),
    (3, "Ctrl + Option"),
    (5, "Option + Shift"),
    (7, "Ctrl + Option + Shift"),
    (9, "Cmd + Option"),
    (10, "Cmd + Ctrl"),
    (12, "Cmd + Shift"),
    (2, "Ctrl"),
    (1, "Option"),
    (0, "None"),
];
#[cfg(windows)]
pub const MODS: [(u32, &str); 8] = [
    (MOD_CONTROL | MOD_SHIFT, "Ctrl + Shift"),
    (MOD_CONTROL | MOD_ALT, "Ctrl + Alt"),
    (MOD_ALT | MOD_SHIFT, "Alt + Shift"),
    (MOD_CONTROL | MOD_SHIFT | MOD_ALT, "Ctrl + Alt + Shift"),
    (MOD_CONTROL, "Ctrl"),
    (MOD_ALT, "Alt"),
    (MOD_SHIFT, "Shift"),
    (0, "None"),
];
pub fn keys() -> impl Iterator<Item = u32> {
    (0x30..=0x39)
        .chain(0x41..=0x5a)
        .chain(0x70..=0x7a)
        .chain(cfg!(windows).then_some(0x2c))
}
pub fn key_name(vk: u32) -> String {
    match vk {
        0x2c => "PrtSc".to_string(),
        0x70..=0x7a => format!("F{}", vk - 0x6f),
        _ => char::from_u32(vk).unwrap_or('?').to_string(),
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub mods: u32,
    pub key: u32,
}
impl Shortcut {
    fn is_copy(self) -> bool {
        self.key == u32::from(b'C')
            && (self.mods == 2 || (cfg!(target_os = "macos") && self.mods == 8))
    }
    pub fn modifier(self) -> &'static str {
        MODS.iter().find(|m| m.0 == self.mods).map_or("?", |m| m.1)
    }
    pub fn label(self) -> String {
        if self.mods == 0 {
            key_name(self.key)
        } else {
            format!("{} + {}", self.modifier(), key_name(self.key))
        }
    }
    pub fn valid(self) -> bool {
        !self.is_copy()
            && MODS.iter().any(|m| m.0 == self.mods)
            && keys().any(|v| v == self.key)
            && (self.mods != 0 || self.key >= 0x70 || self.key == 0x2c)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[cfg(windows)]
    pub language: crate::ocr::Tag,
    pub mode: Mode,
    pub fixed: Option<Area>,
    pub shortcuts: [Shortcut; 2],
    // Index 0 is Capture and index 1 is Capture + OCR, as for the shortcuts.
    pub output: [Output; 2],
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            #[cfg(windows)]
            language: Default::default(),
            mode: Mode::Free,
            fixed: None,
            output: [Output::Preview, Output::Clipboard],
            shortcuts: [0x34, 0x35].map(|key| Shortcut { mods: 6, key }),
        }
    }
}
impl Prefs {
    pub(crate) fn data_dir() -> io::Result<PathBuf> {
        #[cfg(target_os = "macos")]
        let root = PathBuf::from(
            env::var_os("HOME").ok_or(io::Error::other("Home directory unavailable"))?,
        )
        .join("Library/Application Support");
        #[cfg(windows)]
        let root =
            env::var_os("LOCALAPPDATA").ok_or(io::Error::other("Local app data unavailable"))?;
        Ok(PathBuf::from(root).join("SnapInk"))
    }
    fn path() -> io::Result<PathBuf> {
        Ok(Self::data_dir()?.join("settings.json"))
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(fs::read)
            .ok()
            .and_then(|s| Self::decode(&s))
            .unwrap_or_default()
    }
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut prefs = serde_json::from_slice::<Self>(bytes).ok()?;
        // Preserve unrelated settings when upgrading an old global Copy binding.
        let defaults = Self::default().shortcuts;
        for i in 0..2 {
            if prefs.shortcuts[i].is_copy() {
                prefs.shortcuts[i] = if prefs.shortcuts[1 - i] == defaults[i] {
                    defaults[1 - i]
                } else {
                    defaults[i]
                };
            }
        }
        Some(prefs).filter(|p| {
            p.shortcuts.iter().all(|k| k.valid())
                && p.shortcuts[0] != p.shortcuts[1]
                && p.fixed.is_none_or(Area::valid)
        })
    }
    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec_pretty(&self)?)?;
        fs::rename(temp, path)
    }
}

#[cfg(windows)]
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
#[cfg(windows)]
fn command(path: &Path) -> Vec<u16> {
    std::iter::once(34)
        .chain(path.as_os_str().encode_wide())
        .chain("\" --tray\0".encode_utf16())
        .collect()
}
#[cfg(windows)]
pub fn startup() -> io::Result<bool> {
    let mut buf = vec![0u16; 32768];
    let mut len = (buf.len() * 2) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("SnapInk"),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    match code {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => Ok(buf[..len as usize / 2] == command(&env::current_exe()?)),
        _ => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
#[cfg(windows)]
pub fn set_startup(enabled: bool) -> io::Result<()> {
    let data = command(&env::current_exe()?);
    let code = unsafe {
        if enabled {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                w!("SnapInk"),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("SnapInk"))
        }
    };
    if code == ERROR_SUCCESS || (!enabled && code == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

#[cfg(target_os = "macos")]
pub use crate::macos::{set_startup, startup};
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_cannot_trigger_a_global_capture_or_ocr() {
        let copy = Shortcut { mods: 2, key: 67 };
        assert!(!copy.valid());
        assert!(Shortcut { mods: 6, key: 67 }.valid());
        for i in 0..2 {
            let mut p = Prefs {
                mode: Mode::Window,
                output: [Output::Clipboard; 2],
                ..Default::default()
            };
            p.shortcuts[1 - i] = p.shortcuts[i];
            p.shortcuts[i] = copy;
            let restored = Prefs::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
            p.shortcuts[i] = Prefs::default().shortcuts[1 - i];
            assert_eq!(restored, p);
        }
    }
    #[test]
    fn upgrade_keeps_shortcuts_previews_images_and_copies_ocr() {
        let prior = r#"{"mode":"Window","fixed":null,"shortcuts":[{"mods":3,"key":71},{"mods":6,"key":53}]}"#;
        let mut p: Prefs = serde_json::from_str(prior).unwrap();
        assert_eq!(p.mode, Mode::Window);
        assert_eq!(
            p.shortcuts[0].label(),
            if cfg!(windows) {
                "Ctrl + Alt + G"
            } else {
                "Ctrl + Option + G"
            }
        );
        assert_eq!(p.output, [Output::Preview, Output::Clipboard]);
        p.output = [Output::Clipboard, Output::Preview];
        let saved = serde_json::to_vec(&p).unwrap();
        assert_eq!(serde_json::from_slice::<Prefs>(&saved).unwrap(), p);
    }
    #[test]
    fn settings_round_trip() {
        let p = Prefs {
            mode: Mode::Fixed,
            fixed: Some(Area {
                x: -1280,
                y: 34,
                w: 400,
                h: 360,
            }),
            ..Default::default()
        };
        assert_eq!(
            serde_json::from_slice::<Prefs>(&serde_json::to_vec(&p).unwrap()).unwrap(),
            p
        );
        assert_eq!(p.shortcuts[1].label(), "Ctrl + Shift + 5");
    }
    #[test]
    fn avoid_plain_typing_keys() {
        assert!(!Shortcut { mods: 0, key: 0x41 }.valid());
        assert!(Shortcut { mods: 0, key: 0x75 }.valid());
        assert!(!Shortcut { mods: 0, key: 0x7b }.valid());
    }
    #[test]
    #[cfg(windows)]
    fn startup_path_is_quoted() {
        let args = command(Path::new(r"C:\My Tools\SnapInk.exe"));
        assert_eq!(
            String::from_utf16(&args).unwrap(),
            "\"C:\\My Tools\\SnapInk.exe\" --tray\0"
        );
    }
}
