//! Owned wrappers around the FFmpeg calls the player needs. Every raw pointer
//! is freed by exactly one wrapper, and each wrapper is used by one thread at a
//! time, which is what makes the `Send` implementations sound.
use anyhow::{Context, Result, bail};
use eframe::egui::{Color32, ColorImage};
use ffmpeg_sys_next::*;
use std::{
    ffi::{CStr, CString, c_int, c_void},
    ptr::{null, null_mut},
    sync::Arc,
};

// The bindings link FFmpeg itself; these are the libraries it was built with.
#[link(name = "dav1d", kind = "static")]
unsafe extern "C" {}
#[link(name = "z")]
unsafe extern "C" {}

// The bindings omit libavutil/mastering_display_metadata.h.
#[repr(C)]
struct MasteringDisplay {
    display_primaries: [[AVRational; 2]; 3],
    white_point: [AVRational; 2],
    min_luminance: AVRational,
    max_luminance: AVRational,
    has_primaries: c_int,
    has_luminance: c_int,
}
unsafe extern "C" {
    fn av_mastering_display_metadata_create_side_data(frame: *mut AVFrame)
    -> *mut MasteringDisplay;
}

pub(super) const RATE: f64 = 48_000.0;
/// Larger pictures are scaled down so queued frames stay within bounded memory.
const MAX_SIDE: f64 = 4096.0;
/// Tone mapping costs more per pixel. This keeps 4K HDR within its frame time.
const MAX_HDR_SIDE: f64 = 2560.0;

type Interrupt = Box<dyn Fn() -> bool + Send>;

pub(super) enum Read {
    Packet(Packet),
    End,
    /// A seek or close cancelled the blocking read.
    Interrupted,
}

enum Position {
    Time(f64),
    Byte(i64),
}

fn check(code: c_int, action: &str) -> Result<c_int> {
    if code >= 0 {
        return Ok(code);
    }
    let mut text = [0; 256];
    // SAFETY: the buffer length is passed and FFmpeg terminates the string.
    let reason = unsafe {
        av_strerror(code, text.as_mut_ptr(), text.len());
        CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned()
    };
    bail!("{action}: {reason}")
}

pub(super) struct Packet(*mut AVPacket);
unsafe impl Send for Packet {}

impl Packet {
    pub fn new() -> Result<Self> {
        let packet = unsafe { av_packet_alloc() };
        (!packet.is_null())
            .then_some(Self(packet))
            .context("Out of memory")
    }
    pub fn stream(&self) -> c_int {
        unsafe { (*self.0).stream_index }
    }
    pub fn size(&self) -> usize {
        unsafe { (*self.0).size.max(0) as usize }
    }
}
impl Drop for Packet {
    fn drop(&mut self) {
        unsafe { av_packet_free(&mut self.0) }
    }
}

struct Frame(*mut AVFrame);
unsafe impl Send for Frame {}

impl Frame {
    fn new() -> Result<Self> {
        let frame = unsafe { av_frame_alloc() };
        (!frame.is_null())
            .then_some(Self(frame))
            .context("Out of memory")
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe { av_frame_free(&mut self.0) }
    }
}

pub(super) struct Input {
    context: *mut AVFormatContext,
    // FFmpeg keeps a pointer to this callback for as long as the input is open.
    _interrupt: Box<Interrupt>,
    start: f64,
    pub duration: f64,
    pub video: c_int,
    pub audio: Option<c_int>,
}
unsafe impl Send for Input {}

unsafe extern "C" fn interrupted(callback: *mut c_void) -> c_int {
    // SAFETY: `open` passes a pointer to a boxed closure owned by the Input.
    c_int::from(unsafe { (*callback.cast::<Interrupt>())() })
}

impl Input {
    pub fn open(url: &str, interrupt: Interrupt) -> Result<Self> {
        let address = CString::new(url)?;
        let interrupt = Box::new(interrupt);
        unsafe {
            av_log_set_level(AV_LOG_FATAL);
            let mut context = avformat_alloc_context();
            if context.is_null() {
                bail!("Out of memory");
            }
            (*context).interrupt_callback = AVIOInterruptCB {
                callback: Some(interrupted),
                opaque: (&raw const *interrupt).cast_mut().cast(),
            };
            let mut options = null_mut();
            // The local server drops connections that stay idle during a long
            // pause or a missing piece. Resume those at the same byte.
            for (key, value) in [(c"reconnect", c"1"), (c"reconnect_delay_max", c"30")] {
                av_dict_set(&mut options, key.as_ptr(), value.as_ptr(), 0);
            }
            // On failure this frees the context and clears the pointer.
            let opened = avformat_open_input(&mut context, address.as_ptr(), null(), &mut options);
            av_dict_free(&mut options);
            check(opened, "Cannot read this video file")?;
            let mut input = Self {
                context,
                _interrupt: interrupt,
                start: 0.0,
                duration: 0.0,
                video: 0,
                audio: None,
            };
            check(
                avformat_find_stream_info(context, null_mut()),
                "Cannot read the video tracks",
            )?;
            // Prefer a track that can be decoded. Otherwise select any, so the
            // error can name the unsupported codec.
            let best = |kind, related| {
                let mut codec = null();
                let index = av_find_best_stream(context, kind, -1, related, &mut codec, 0);
                if index >= 0 {
                    return index;
                }
                av_find_best_stream(context, kind, -1, related, null_mut(), 0)
            };
            input.video = best(AVMediaType::AVMEDIA_TYPE_VIDEO, -1);
            if input.video < 0 {
                bail!("This file has no video track");
            }
            let audio = best(AVMediaType::AVMEDIA_TYPE_AUDIO, input.video);
            input.audio = (audio >= 0).then_some(audio);
            for i in 0..(*context).nb_streams as c_int {
                if i != input.video && Some(i) != input.audio {
                    (*input.stream(i)).discard = AVDiscard::AVDISCARD_ALL;
                }
            }
            let seconds = |t: i64| t as f64 / f64::from(AV_TIME_BASE);
            if (*context).start_time != AV_NOPTS_VALUE {
                input.start = seconds((*context).start_time);
            }
            input.duration = seconds((*context).duration.max(0));
            Ok(input)
        }
    }

    fn stream(&self, index: c_int) -> *mut AVStream {
        // SAFETY: indices come from FFmpeg's own selection on this context.
        unsafe { *(*self.context).streams.offset(index as isize) }
    }

    pub fn decoder(&self, index: c_int) -> Result<Decoder> {
        Decoder::open(self.stream(index), self.start)
    }

    pub fn read(&mut self) -> Result<Read> {
        let packet = Packet::new()?;
        let code = unsafe { av_read_frame(self.context, packet.0) };
        match code {
            AVERROR_EOF => Ok(Read::End),
            AVERROR_EXIT => Ok(Read::Interrupted),
            _ => check(code, "Cannot continue reading the video").map(|_| Read::Packet(packet)),
        }
    }

    /// Presentation end of a packet, relative to the start of the video.
    pub fn packet_end(&self, packet: &Packet) -> Option<f64> {
        unsafe {
            let p = &*packet.0;
            let at = if p.pts == AV_NOPTS_VALUE {
                p.dts
            } else {
                p.pts
            };
            (at != AV_NOPTS_VALUE).then(|| {
                let base = av_q2d((*self.stream(p.stream_index)).time_base);
                (at + p.duration.max(0)) as f64 * base - self.start
            })
        }
    }

    /// Move to a keyframe at or before `seconds`.
    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        // MPEG streams have no index, so FFmpeg stops at any nearby picture.
        // Look further back until a keyframe precedes the target.
        let indexed = unsafe { (*(*self.context).iformat).flags & AVFMT_TS_DISCONT == 0 };
        if indexed {
            return self.jump(Position::Time(seconds));
        }
        for back in [1.0, 4.0, 12.0] {
            if seconds <= back {
                break;
            }
            self.jump(Position::Time(seconds - back))?;
            if let Some(position) = self.keyframe_before(seconds)? {
                return self.jump(Position::Byte(position));
            }
        }
        self.jump(Position::Byte(0))
    }

    /// Byte position of the last keyframe between here and `seconds`.
    fn keyframe_before(&mut self, seconds: f64) -> Result<Option<i64>> {
        let mut found = None;
        while let Read::Packet(packet) = self.read()? {
            if packet.stream() != self.video {
                continue;
            }
            if self.packet_end(&packet).is_some_and(|end| end > seconds) {
                break;
            }
            let packet = unsafe { &*packet.0 };
            if packet.flags & AV_PKT_FLAG_KEY as c_int != 0 && packet.pos >= 0 {
                found = Some(packet.pos);
            }
        }
        Ok(found)
    }

    fn jump(&mut self, to: Position) -> Result<()> {
        let (at, flags) = match to {
            Position::Time(seconds) => {
                let at = (seconds + self.start) * f64::from(AV_TIME_BASE);
                (at as i64, AVSEEK_FLAG_BACKWARD)
            }
            Position::Byte(at) => (at, AVSEEK_FLAG_BYTE),
        };
        unsafe {
            // A cancelled read leaves its error behind on the byte stream.
            if let Some(io) = (*self.context).pb.as_mut() {
                io.error = 0;
                io.eof_reached = 0;
            }
            check(
                av_seek_frame(self.context, -1, at, flags as c_int),
                "Cannot seek in this video",
            )?;
        }
        Ok(())
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe { avformat_close_input(&mut self.context) }
    }
}

pub(super) struct Decoder {
    context: *mut AVCodecContext,
    frame: Frame,
    start: f64,
    /// Expected time of the next frame, for files with missing timestamps.
    next: f64,
}
unsafe impl Send for Decoder {}

unsafe extern "C" fn pick_format(
    context: *mut AVCodecContext,
    formats: *const AVPixelFormat,
) -> AVPixelFormat {
    // FFmpeg calls again without the hardware format if the GPU rejects this
    // profile, so the default choice is also the software fallback.
    unsafe {
        let mut format = formats;
        while *format != AVPixelFormat::AV_PIX_FMT_NONE {
            if *format == AVPixelFormat::AV_PIX_FMT_VIDEOTOOLBOX {
                return *format;
            }
            format = format.add(1);
        }
        avcodec_default_get_format(context, formats)
    }
}

impl Decoder {
    fn open(stream: *mut AVStream, start: f64) -> Result<Self> {
        unsafe {
            let parameters = (*stream).codecpar;
            let id = (*parameters).codec_id;
            let codec = avcodec_find_decoder(id);
            if codec.is_null() {
                let name = CStr::from_ptr(avcodec_get_name(id)).to_string_lossy();
                bail!("The built-in player does not support {name}");
            }
            let context = avcodec_alloc_context3(codec);
            if context.is_null() {
                bail!("Out of memory");
            }
            let decoder = Self {
                context,
                frame: Frame::new()?,
                start,
                next: 0.0,
            };
            check(
                avcodec_parameters_to_context(context, parameters),
                "Cannot read codec settings",
            )?;
            (*context).pkt_timebase = (*stream).time_base;
            (*context).thread_count = 0;
            if (*parameters).codec_type == AVMediaType::AVMEDIA_TYPE_VIDEO {
                let rate = (*stream).avg_frame_rate;
                if rate.num > 0 && rate.den > 0 {
                    (*context).framerate = rate;
                }
                // Without a hardware device the software decoder is used.
                av_hwdevice_ctx_create(
                    &mut (*context).hw_device_ctx,
                    AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
                    null(),
                    null_mut(),
                    0,
                );
                (*context).get_format = Some(pick_format);
            }
            check(
                avcodec_open2(context, codec, null_mut()),
                "Cannot start decoder",
            )?;
            Ok(decoder)
        }
    }

    /// Feed one packet, or `None` to release the frames still held back at the
    /// end. Damaged packets are skipped: the next keyframe recovers.
    pub fn send(&mut self, packet: Option<&Packet>) {
        unsafe {
            avcodec_send_packet(self.context, packet.map_or(null(), |p| p.0.cast_const()));
        }
    }

    /// Decode the next frame and return its start time and length in seconds.
    pub fn receive(&mut self) -> Option<(f64, f64)> {
        unsafe {
            if avcodec_receive_frame(self.context, self.frame.0) < 0 {
                return None;
            }
            let (frame, context) = (&*self.frame.0, &*self.context);
            let base = av_q2d(context.pkt_timebase);
            let length = if frame.nb_samples > 0 && frame.sample_rate > 0 {
                f64::from(frame.nb_samples) / f64::from(frame.sample_rate)
            } else if frame.duration > 0 {
                frame.duration as f64 * base
            } else if context.framerate.num > 0 {
                1.0 / av_q2d(context.framerate)
            } else {
                0.04
            };
            let at = if frame.best_effort_timestamp == AV_NOPTS_VALUE {
                self.next
            } else {
                frame.best_effort_timestamp as f64 * base - self.start
            };
            self.next = at + length;
            Some((at, length))
        }
    }

    pub fn flush(&mut self) {
        unsafe { avcodec_flush_buffers(self.context) }
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { avcodec_free_context(&mut self.context) }
    }
}

/// Converts decoded pictures of any pixel format to the RGBA that egui draws.
pub(super) struct Scaler {
    convert: Scale,
    /// Shrinks HDR pictures in their own format before tone mapping.
    shrink: Scale,
}

struct Scale(*mut SwsContext);
unsafe impl Send for Scale {}

impl Scale {
    fn new() -> Result<Self> {
        unsafe {
            let context = sws_alloc_context();
            if context.is_null() {
                bail!("Out of memory");
            }
            (*context).threads = 0;
            (*context).flags = SwsFlags::SWS_BILINEAR as u32;
            // Compress HDR highlights instead of clipping them to white.
            (*context).intent = SwsIntent::SWS_INTENT_PERCEPTUAL as c_int;
            Ok(Self(context))
        }
    }

    fn run(&self, target: &Frame, source: *const AVFrame) -> Result<()> {
        // SAFETY: both frames describe their own pixel storage. FFmpeg allocates
        // the target's when it has none.
        let code = unsafe { sws_scale_frame(self.0, target.0, source) };
        check(code, "Cannot convert a video picture").map(drop)
    }
}
impl Drop for Scale {
    fn drop(&mut self) {
        unsafe { sws_free_context(&mut self.0) }
    }
}

/// Describe HDR pictures as mastered for 1000 nits. Files often claim 4000 or
/// omit it, and mapping that whole range would make ordinary scenes too dark.
/// A constant also avoids rebuilding the color table for every scene.
unsafe fn assume_peak(frame: *mut AVFrame) -> Result<()> {
    unsafe {
        for kind in [
            AVFrameSideDataType::AV_FRAME_DATA_DYNAMIC_HDR_PLUS,
            AVFrameSideDataType::AV_FRAME_DATA_MASTERING_DISPLAY_METADATA,
        ] {
            av_frame_remove_side_data(frame, kind);
        }
        let mastering = av_mastering_display_metadata_create_side_data(frame)
            .as_mut()
            .context("Out of memory")?;
        mastering.min_luminance = av_make_q(0, 1);
        mastering.max_luminance = av_make_q(1000, 1);
        mastering.has_luminance = 1;
    }
    Ok(())
}

impl Scaler {
    pub fn new() -> Result<Self> {
        Ok(Self {
            convert: Scale::new()?,
            shrink: Scale::new()?,
        })
    }

    /// Returns the picture and its display aspect ratio.
    pub fn convert(&mut self, decoder: &Decoder) -> Result<(Arc<ColorImage>, f32)> {
        unsafe {
            let mut source = decoder.frame.0;
            let mapped = Frame::new()?;
            if (*source).format == AVPixelFormat::AV_PIX_FMT_VIDEOTOOLBOX as c_int {
                check(
                    av_hwframe_map(mapped.0, source, AV_HWFRAME_MAP_READ as c_int),
                    "Cannot read a decoded picture",
                )?;
                check(
                    av_frame_copy_props(mapped.0, source),
                    "Cannot read a picture",
                )?;
                source = mapped.0;
            }
            let (width, height) = ((*source).width, (*source).height);
            if width <= 0 || height <= 0 {
                bail!("Invalid video dimensions ({width} × {height})");
            }
            if (*source).colorspace == AVColorSpace::AVCOL_SPC_UNSPECIFIED {
                // Untagged video follows the broadcast convention for its size.
                (*source).colorspace = if height >= 720 {
                    AVColorSpace::AVCOL_SPC_BT709
                } else {
                    AVColorSpace::AVCOL_SPC_SMPTE170M
                };
            }
            let hdr = matches!(
                (*source).color_trc,
                AVColorTransferCharacteristic::AVCOL_TRC_SMPTE2084
                    | AVColorTransferCharacteristic::AVCOL_TRC_ARIB_STD_B67
            );
            if hdr {
                assume_peak(source)?;
            }
            let limit = if hdr { MAX_HDR_SIDE } else { MAX_SIDE };
            let ratio = (limit / f64::from(width.max(height))).min(1.0);
            // Even dimensions keep subsampled color aligned.
            let fit = |side: i32| match ratio {
                1.0 => side,
                _ => ((f64::from(side) * ratio) as i32 & !1).max(2),
            };
            let (w, h) = (fit(width) as usize, fit(height) as usize);
            let smaller = Frame::new()?;
            if hdr && ratio < 1.0 {
                check(
                    av_frame_copy_props(smaller.0, source),
                    "Cannot read a picture",
                )?;
                (*smaller.0).width = w as c_int;
                (*smaller.0).height = h as c_int;
                (*smaller.0).format = (*source).format;
                self.shrink.run(&smaller, source)?;
                source = smaller.0;
            }
            let mut pixels = vec![Color32::BLACK; w * h];
            let target = Frame::new()?;
            let t = &mut *target.0;
            t.width = w as c_int;
            t.height = h as c_int;
            t.format = AVPixelFormat::AV_PIX_FMT_RGBA as c_int;
            t.color_range = AVColorRange::AVCOL_RANGE_JPEG;
            t.colorspace = AVColorSpace::AVCOL_SPC_RGB;
            // Matching tags skip color management for ordinary video. HDR is
            // tone mapped to the standard range that egui draws.
            (t.color_primaries, t.color_trc) = if hdr {
                (
                    AVColorPrimaries::AVCOL_PRI_BT709,
                    AVColorTransferCharacteristic::AVCOL_TRC_BT709,
                )
            } else {
                ((*source).color_primaries, (*source).color_trc)
            };
            t.data[0] = pixels.as_mut_ptr().cast();
            t.linesize[0] = (w * 4) as c_int;
            // The target describes exactly the w × h RGBA pixels above.
            self.convert.run(&target, source)?;
            let sample = (*source).sample_aspect_ratio;
            let stretch = if sample.num > 0 && sample.den > 0 {
                av_q2d(sample)
            } else {
                1.0
            };
            let aspect = f64::from(width) * stretch / f64::from(height);
            Ok((Arc::new(ColorImage::new([w, h], pixels)), aspect as f32))
        }
    }
}

/// Converts any decoded audio layout to interleaved stereo at the output rate.
pub(super) struct Resampler {
    context: *mut SwrContext,
    output: Frame,
}
unsafe impl Send for Resampler {}

impl Resampler {
    pub fn new() -> Result<Self> {
        let context = unsafe { swr_alloc() };
        if context.is_null() {
            bail!("Out of memory");
        }
        Ok(Self {
            context,
            output: Frame::new()?,
        })
    }

    pub fn convert(&mut self, decoder: &Decoder) -> Result<&[f32]> {
        unsafe {
            let (source, out) = (decoder.frame.0, self.output.0);
            if (*source).ch_layout.order == AVChannelOrder::AV_CHANNEL_ORDER_UNSPEC {
                let channels = (*source).ch_layout.nb_channels;
                av_channel_layout_default(&mut (*source).ch_layout, channels);
            }
            let describe = || {
                av_frame_unref(out);
                (*out).sample_rate = RATE as c_int;
                (*out).format = AVSampleFormat::AV_SAMPLE_FMT_FLT as c_int;
                av_channel_layout_default(&mut (*out).ch_layout, 2);
            };
            describe();
            let mut code = swr_convert_frame(self.context, out, source);
            if code == AVERROR_INPUT_CHANGED {
                // The track switched layout or rate, as broadcasts often do.
                swr_close(self.context);
                describe();
                code = swr_convert_frame(self.context, out, source);
            }
            check(code, "Cannot convert audio")?;
            let samples = (*out).nb_samples.max(0) as usize * 2;
            if samples == 0 {
                return Ok(&[]);
            }
            // SAFETY: packed stereo float output holds two values per sample,
            // and the borrow keeps this frame alive until the next conversion.
            Ok(std::slice::from_raw_parts((*out).data[0].cast(), samples))
        }
    }
}
impl Drop for Resampler {
    fn drop(&mut self) {
        unsafe { swr_free(&mut self.context) }
    }
}
