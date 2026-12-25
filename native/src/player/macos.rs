use super::Timeline;
use anyhow::{Context, Result, bail};
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use objc2::{AnyThread, MainThreadMarker, rc::Retained};
use objc2_av_foundation::{
    AVPlayer, AVPlayerItemVideoOutput, AVPlayerTimeControlStatus, NSValueAVFoundationExtensions,
};
use objc2_core_media::CMTime;
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use raw_window_handle::WindowHandle;

pub(crate) struct Player {
    av: Retained<AVPlayer>,
    output: Retained<AVPlayerItemVideoOutput>,
    texture: Option<TextureHandle>,
}

impl Player {
    pub fn new(_handle: WindowHandle<'_>, url: &str) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("Playback requires the main thread")?;
        let url = NSURL::URLWithString(&NSString::from_str(url)).context("Invalid stream URL")?;
        // AVFoundation decodes asynchronously. Request a packed format so the
        // video and controls can share eframe's OpenGL surface.
        unsafe {
            let av = AVPlayer::playerWithURL(&url, mtm);
            let key: &NSString = kCVPixelBufferPixelFormatTypeKey.as_ref();
            let format = NSNumber::numberWithUnsignedInt(kCVPixelFormatType_32BGRA);
            let attrs = NSDictionary::from_slices(&[key], &[format.as_ref()]);
            let output = AVPlayerItemVideoOutput::initWithPixelBufferAttributes(
                AVPlayerItemVideoOutput::alloc(),
                Some(&attrs),
            );
            av.currentItem()
                .context("Missing video item")?
                .addOutput(&output);
            av.play();
            Ok(Self {
                av,
                output,
                texture: None,
            })
        }
    }

    pub fn paint(&mut self, ui: &mut egui::Ui) -> Result<()> {
        let frame = unsafe {
            let now = self.av.currentTime();
            if self.output.hasNewPixelBufferForItemTime(now) {
                self.output
                    .copyPixelBufferForItemTime_itemTimeForDisplay(now, std::ptr::null_mut())
            } else {
                None
            }
        };
        if let Some(frame) = frame {
            let image = frame_image(&frame, ui.ctx().input(|i| i.max_texture_side))?;
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "movie",
                        image,
                        TextureOptions::LINEAR,
                    ))
                }
            }
        }
        if let Some(texture) = &self.texture {
            let area = ui.max_rect();
            let size = texture.size_vec2();
            let scale = (area.width() / size.x).min(area.height() / size.y);
            let rect = egui::Rect::from_center_size(area.center(), size * scale);
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Ok(())
    }

    pub fn timeline(&self) -> Result<Timeline> {
        // loadedTimeRanges is an immutable array of boxed CMTimeRange values.
        unsafe {
            let item = self.av.currentItem().context("Missing video item")?;
            if let Some(error) = item.error().or_else(|| self.av.error()) {
                bail!("{}", error.localizedDescription());
            }
            let status = self.av.timeControlStatus();
            let ranges = item.loadedTimeRanges();
            let mut result = Timeline {
                position: self.av.currentTime().seconds(),
                duration: item.duration().seconds(),
                paused: status == AVPlayerTimeControlStatus::Paused,
                waiting: status == AVPlayerTimeControlStatus::WaitingToPlayAtSpecifiedRate,
                ranges: Vec::new(),
            };
            for i in 0..ranges.count().min(512) {
                let range = ranges.objectAtIndex(i).CMTimeRangeValue();
                let start = range.start.seconds();
                result
                    .ranges
                    .push((start, start + range.duration.seconds()));
            }
            Ok(result)
        }
    }

    pub fn pause(&self, pause: bool) -> Result<()> {
        unsafe {
            if pause {
                self.av.pause();
            } else {
                self.av.play();
            }
        }
        Ok(())
    }

    pub fn seek(&self, seconds: f64) -> Result<()> {
        unsafe {
            self.av.seekToTime(CMTime::with_seconds(seconds, 600));
        }
        Ok(())
    }

    pub fn volume(&self, level: f32) -> Result<()> {
        unsafe {
            self.av.setVolume(level);
        }
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            self.av.pause();
            self.av.replaceCurrentItemWithPlayerItem(None);
        }
    }
}

// Core Video owns the backing memory. Keep it locked only while copying
// visible pixels, excluding any alignment padding at the end of each row.
fn frame_image(frame: &CVPixelBuffer, limit: usize) -> Result<ColorImage> {
    let w = CVPixelBufferGetWidth(frame);
    let h = CVPixelBufferGetHeight(frame);
    let stride = CVPixelBufferGetBytesPerRow(frame);
    let len = stride.checked_mul(h).context("Invalid frame dimensions")?;
    if CVPixelBufferGetPixelFormatType(frame) != kCVPixelFormatType_32BGRA
        || w == 0
        || h == 0
        || w > limit
        || h > limit
        || stride / 4 < w
        || len > CVPixelBufferGetDataSize(frame)
        || len > 256 * 1024 * 1024
    {
        bail!("Unsupported video dimensions or pixel format ({w} × {h})");
    }
    struct Locked<'a>(&'a CVPixelBuffer);
    impl Drop for Locked<'_> {
        fn drop(&mut self) {
            unsafe {
                CVPixelBufferUnlockBaseAddress(self.0, CVPixelBufferLockFlags::ReadOnly);
            }
        }
    }
    // SAFETY: the retained, packed buffer is read-locked, with its bounds
    // validated above. The returned image owns its pixels before unlock.
    unsafe {
        if CVPixelBufferLockBaseAddress(frame, CVPixelBufferLockFlags::ReadOnly) != 0 {
            bail!("Cannot read video frame");
        }
        let _lock = Locked(frame);
        let ptr = CVPixelBufferGetBaseAddress(frame).cast::<u8>();
        if ptr.is_null() {
            bail!("Video frame has no pixel data");
        }
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = std::slice::from_raw_parts(ptr.add(y * stride), w * 4);
            pixels.extend(
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|v| Color32::from_rgb(v[2], v[1], v[0])),
            );
        }
        Ok(ColorImage::new([w, h], pixels))
    }
}
