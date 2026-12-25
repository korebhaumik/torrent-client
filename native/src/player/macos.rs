use super::{Timeline, audio::Output, playback::Shared};
use anyhow::{Result, bail};
use eframe::egui::{self, Color32, ImageData, TextureHandle, TextureOptions};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, ns_string};
use raw_window_handle::WindowHandle;
use std::sync::Arc;

/// Keeps the display awake while a video plays.
struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    fn new() -> Self {
        let options =
            NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled;
        Self(
            NSProcessInfo::processInfo()
                .beginActivityWithOptions_reason(options, ns_string!("Playing video")),
        )
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the token came from beginActivityWithOptions and ends once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
    }
}

pub(crate) struct Player {
    shared: Arc<Shared>,
    texture: Option<TextureHandle>,
    shown: u64,
    aspect: f32,
    awake: Option<Awake>,
}

impl Player {
    pub fn new(_handle: WindowHandle<'_>, url: &str) -> Result<Self> {
        let shared = Shared::start(url, |fill| Ok(Box::new(Output::open(fill)?)))?;
        Ok(Self {
            shared,
            texture: None,
            shown: 0,
            aspect: 1.0,
            awake: None,
        })
    }

    /// Draws the current picture centered in `area` on black.
    pub fn paint(&mut self, painter: &egui::Painter, area: egui::Rect) {
        let picture = self.shared.lock().picture().cloned();
        if let Some(picture) = picture.filter(|p| p.serial != self.shown) {
            self.shown = picture.serial;
            self.aspect = picture.aspect;
            let image = ImageData::Color(picture.image);
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    let texture =
                        painter
                            .ctx()
                            .load_texture("movie", image, TextureOptions::LINEAR);
                    self.texture = Some(texture);
                }
            }
        }
        painter.rect_filled(area, 0.0, Color32::BLACK);
        if let Some(texture) = &self.texture {
            let width = area.width().min(area.height() * self.aspect);
            let size = egui::vec2(width, width / self.aspect);
            painter.image(
                texture.id(),
                egui::Rect::from_center_size(area.center(), size),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    pub fn timeline(&self) -> Result<Timeline> {
        let mut state = self.shared.lock();
        if let Some(error) = &state.error {
            bail!("{error}");
        }
        state.tick();
        Ok(state.timeline())
    }

    /// Explains why a playing video has no sound.
    pub fn notice(&self) -> Option<String> {
        self.shared.lock().notice.clone()
    }

    /// Let the audio device and display sleep whenever playback is paused.
    pub fn sync_power(&mut self, playing: bool) {
        self.shared.sync_output();
        if playing != self.awake.is_some() {
            self.awake = playing.then(Awake::new);
        }
    }

    pub fn pause(&self, pause: bool) -> Result<()> {
        self.shared.pause(pause);
        Ok(())
    }

    pub fn seek(&self, seconds: f64) -> Result<()> {
        self.shared.seek(seconds);
        Ok(())
    }

    pub fn volume(&self, level: f32) -> Result<()> {
        self.shared.lock().volume = level;
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.close();
    }
}
