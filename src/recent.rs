use crate::settings::Mode;
use image::RgbaImage;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
#[cfg(windows)]
use windows_sys::Win32::Foundation::SYSTEMTIME;

const LIMIT: usize = 12;
const MAX_BYTES: usize = 192 * 1024 * 1024;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(time: *mut SYSTEMTIME);
}

#[derive(Clone)]
pub struct Capture {
    pub id: u64,
    pub image: Arc<RgbaImage>,
    pub mode: Mode,
    pub ocr: bool,
    time: [u16; 3],
}
impl Capture {
    pub fn clock(&self) -> String {
        format!(
            "{:02}:{:02}:{:02}",
            self.time[0], self.time[1], self.time[2]
        )
    }
}

#[derive(Default)]
struct Store {
    next: u64,
    items: VecDeque<Capture>,
}
impl Store {
    fn trim(&mut self, budget: usize) {
        let mut bytes = self.items.iter().map(|c| c.image.len()).sum::<usize>();
        // Keep at least the newest capture, including a very large desktop.
        while self.items.len() > 1 && (bytes > budget || self.items.len() > LIMIT) {
            bytes -= self.items.pop_back().unwrap().image.len();
        }
    }
}

// Bound image memory on the worker even while Windows suppresses repaint
// events. The UI clones references only, never holding this lock to draw.
#[derive(Clone, Default)]
pub struct Recent(Arc<Mutex<Store>>);
impl Recent {
    pub fn add(&self, image: Arc<RgbaImage>, mode: Mode, ocr: bool) -> u64 {
        #[cfg(windows)]
        let time = {
            let mut t = SYSTEMTIME::default();
            unsafe { GetLocalTime(&mut t) };
            [t.wHour, t.wMinute, t.wSecond]
        };
        #[cfg(target_os = "macos")]
        let time = crate::macos::clock();
        let mut store = self.0.lock().unwrap();
        store.next += 1;
        let id = store.next;
        store.items.push_front(Capture {
            id,
            image,
            mode,
            ocr,
            time,
        });
        store.trim(MAX_BYTES);
        id
    }
    pub fn snapshot(&self) -> Vec<Capture> {
        self.0.lock().unwrap().items.iter().cloned().collect()
    }
    pub fn len(&self) -> usize {
        self.0.lock().unwrap().items.len()
    }
    pub fn remove(&self, id: u64) {
        self.0.lock().unwrap().items.retain(|item| item.id != id);
    }
    pub fn clear_through(&self, newest: u64) {
        self.0.lock().unwrap().items.retain(|item| item.id > newest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edit::Document, output, settings::Output};
    fn sample(n: u8) -> Arc<RgbaImage> {
        Arc::new(RgbaImage::from_pixel(40, 30, image::Rgba([n, 44, 70, 255])))
    }
    #[test]
    fn newest_first_and_bounded_without_repaints() {
        let recent = Recent::default();
        let worker = recent.clone();
        std::thread::spawn(move || {
            for n in 1..=30 {
                worker.add(sample(n), Mode::Fixed, n % 2 == 0);
            }
        })
        .join()
        .unwrap();
        let items = recent.snapshot();
        assert_eq!(items.len(), LIMIT);
        assert_eq!(items[0].image[(0, 0)][0], 30);
        assert!(items[0].ocr);
        assert_eq!(items.last().unwrap().id, 19);
        recent.0.lock().unwrap().trim(2 * 40 * 30 * 4);
        assert_eq!(recent.len(), 2);
        recent.0.lock().unwrap().trim(1);
        assert_eq!(recent.snapshot()[0].id, 30);
        assert_eq!(recent.len(), 1);
    }
    #[test]
    fn remove_and_clear_leave_editor_and_newer_shots_intact() {
        let recent = Recent::default();
        let id = recent.add(sample(1), Mode::Window, false);
        let mut doc = Document::from_capture(recent.snapshot()[0].image.clone());
        doc.replace((*sample(200)).clone());
        assert_eq!(recent.snapshot()[0].image[(0, 0)][0], 1);
        recent.remove(id);
        assert_eq!(recent.len(), 0);
        doc.undo();
        assert_eq!(doc.image[(0, 0)][0], 1);
        let prior = recent.add(sample(2), Mode::Full, false);
        let new = recent.add(sample(3), Mode::Free, true);
        recent.clear_through(prior);
        assert_eq!(recent.snapshot()[0].id, new);
        recent.clear_through(new);
        assert_eq!(recent.len(), 0);
    }
    #[test]
    fn original_survives_clipboard_errors_and_ocr_processing() {
        let recent = Recent::default();
        for read in [false, true] {
            let pixels = sample(128);
            recent.add(pixels.clone(), Mode::Free, read);
            let _ = output::deliver(pixels, read, [Output::Clipboard; 2], |_| Err("busy".into()));
            assert_eq!(recent.snapshot()[0].image, sample(128));
        }
    }
}
