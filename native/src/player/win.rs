use super::Timeline;
use anyhow::{Context, Result, bail};
use raw_window_handle::{RawWindowHandle, WindowHandle};
use windows::{
    Win32::{
        Foundation::{HWND, RECT, RPC_E_CHANGED_MODE},
        Media::MediaFoundation::*,
        System::Com::*,
        UI::WindowsAndMessaging::*,
    },
    core::{BSTR, Interface, implement, w},
};

// Media Engine requires an event sink. All player state is polled on the
// window thread, so the asynchronous callbacks need no access to egui.
#[implement(IMFMediaEngineNotify)]
struct Events;
impl IMFMediaEngineNotify_Impl for Events_Impl {
    fn EventNotify(&self, _event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        Ok(())
    }
}

struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}
struct Media;
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
struct Surface(HWND);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub(crate) struct Player {
    // Release the engine before destroying the child window and COM apartment.
    engine: IMFMediaEngineEx,
    surface: Surface,
    _media: Media,
    _apartment: Apartment,
}

impl Player {
    pub fn new(handle: WindowHandle<'_>, url: &str) -> Result<Self> {
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            bail!("Missing Windows window");
        };
        // The parent window is owned by eframe. All child HWND and COM
        // operations, including teardown, run on that same UI thread.
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if init != RPC_E_CHANGED_MODE {
                init.ok()?;
            }
            let apartment = Apartment(init.is_ok());
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let media = Media;
            let surface = Surface(CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!(""),
                WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED,
                0,
                0,
                1,
                1,
                Some(HWND(handle.hwnd.get() as *mut _)),
                None,
                None,
                None,
            )?);
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2)?;
            let attrs = attrs.context("Missing media attributes")?;
            let sink: IMFMediaEngineNotify = Events.into();
            attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &sink)?;
            attrs.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, surface.0.0 as usize as u64)?;
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = factory
                .CreateInstance(0, &attrs)?
                .cast::<IMFMediaEngineEx>()?;
            let player = Self {
                engine,
                surface,
                _media: media,
                _apartment: apartment,
            };
            player.engine.SetAutoPlay(true)?;
            player.engine.SetSource(&BSTR::from(url))?;
            player.engine.Load()?;
            Ok(player)
        }
    }

    pub fn place(&self, rect: Option<[i32; 4]>) -> Result<()> {
        unsafe {
            if let Some([x, y, w, h]) = rect {
                SetWindowPos(
                    self.surface.0,
                    None,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
                if self.engine.HasVideo().as_bool() {
                    let area = RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    self.engine.UpdateVideoStream(None, Some(&area), None)?;
                }
            } else {
                let _ = ShowWindow(self.surface.0, SW_HIDE);
            }
        }
        Ok(())
    }

    pub fn timeline(&self) -> Result<Timeline> {
        unsafe {
            if let Ok(error) = self.engine.GetError() {
                bail!("Media Foundation playback error {}", error.GetErrorCode());
            }
            let mut ranges = Vec::new();
            if let Ok(buffered) = self.engine.GetBuffered() {
                for i in 0..buffered.GetLength().min(512) {
                    ranges.push((buffered.GetStart(i)?, buffered.GetEnd(i)?));
                }
            }
            Ok(Timeline {
                duration: self.engine.GetDuration(),
                position: self.engine.GetCurrentTime(),
                paused: self.engine.IsPaused().as_bool() || self.engine.IsEnded().as_bool(),
                waiting: self.engine.IsSeeking().as_bool() || self.engine.GetReadyState() < 3,
                ranges,
            })
        }
    }
    pub fn pause(&self, pause: bool) -> Result<()> {
        unsafe {
            if pause {
                self.engine.Pause()?;
            } else {
                self.engine.Play()?;
            }
        }
        Ok(())
    }
    pub fn seek(&self, seconds: f64) -> Result<()> {
        Ok(unsafe { self.engine.SetCurrentTime(seconds) }?)
    }
    pub fn volume(&self, level: f32) -> Result<()> {
        Ok(unsafe { self.engine.SetVolume(level.into()) }?)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}
