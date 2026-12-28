//! Offline translation of the editable OCR text. The source stays in Recognition.
use crate::offline::{TARGETS, translate_text};
use eframe::egui::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

struct Job {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<String, String>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub struct PanelState {
    target: usize,
    job: Option<Job>,
    translated: Option<String>,
    showing: bool,
    #[cfg(test)]
    pub worker: Option<TestWorker>,
}

#[cfg(test)]
type TestWorker = fn(&str, usize, &AtomicBool) -> Result<String, String>;

impl PanelState {
    pub fn visible(&self) -> Option<&str> {
        self.translated.as_deref().filter(|_| self.showing)
    }

    pub fn field_id(&self) -> Id {
        if self.visible().is_some() {
            Id::unique("translated-result")
        } else {
            Id::unique("ocr-result")
        }
    }

    pub fn edited(&mut self) {
        self.job = None;
        self.translated = None;
        self.showing = false;
    }

    fn start(&mut self, ctx: Context, text: String) -> Result<(), &'static str> {
        let target = self.target;
        let (tx, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        #[cfg(not(test))]
        let run = translate_text;
        #[cfg(test)]
        let run = self.worker.unwrap_or(translate_text);
        std::thread::Builder::new()
            .name("Offline text translation".into())
            .spawn(move || {
                let _ = tx.send(run(&text, target, &stop));
                ctx.request_repaint();
            })
            .map_err(|_| "Could not start translation.")?;
        self.job = Some(Job { cancel, result });
        Ok(())
    }

    pub fn poll(&mut self, status: &mut String) {
        let Some(job) = &self.job else { return };
        let outcome = match job.result.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Translation stopped unexpectedly.".into()),
        };
        self.job = None;
        match outcome {
            Ok(text) => {
                self.translated = Some(text);
                self.showing = true;
                *status = "Translation ready".into();
            }
            Err(message) => *status = message,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.showing {
            TARGETS[self.target]
        } else {
            "Extracted text"
        }
    }

    pub fn show(&mut self, ui: &mut Ui, text: &str, status: &mut String) {
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Translating offline...");
            });
            if ui.button("Cancel translation").clicked() {
                self.job = None;
                *status = "Translation cancelled".into();
            }
            return;
        }
        if self.showing {
            if ui.button("Show original").clicked() {
                self.showing = false;
            }
            return;
        }
        #[cfg(test)]
        let simulated = self.worker.is_some();
        #[cfg(not(test))]
        let simulated = false;
        if !simulated && !crate::offline::installed() {
            ui.weak("Add an optional translation pack in Dashboard > Languages...");
            return;
        }
        let old_target = self.target;
        ComboBox::from_id_salt("translation-target")
            .width(ui.available_width())
            .selected_text(format!("To {}", TARGETS[self.target]))
            .show_ui(ui, |ui| {
                for (i, name) in TARGETS.iter().enumerate() {
                    ui.selectable_value(&mut self.target, i, *name);
                }
            });
        if self.target != old_target {
            self.edited();
        }
        let label = if self.translated.is_some() {
            "Show translation"
        } else {
            "Translate offline"
        };
        if ui
            .add_enabled(
                !text.trim().is_empty(),
                Button::new(label).min_size(vec2(ui.available_width(), 29.)),
            )
            .clicked()
        {
            if self.translated.is_some() {
                self.showing = true;
            } else if let Err(error) = self.start(ui.ctx().clone(), text.trim().into()) {
                *status = error.into();
            }
        }
    }
}

#[test]
fn editing_cancels_pending_translation_and_drops_cached_output() {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, result) = mpsc::channel();
    let mut state = PanelState {
        job: Some(Job {
            cancel: cancel.clone(),
            result,
        }),
        ..Default::default()
    };
    state.edited();
    assert!(cancel.load(Ordering::Acquire));
    assert!(tx.send(Ok("old result".to_owned())).is_err());
    state.translated = Some("cached".into());
    state.edited();
    assert!(state.translated.is_none());
}
