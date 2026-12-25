//! Sound output through Audio Queue Services, which follows changes of the
//! system's default device by itself.
use super::media::RATE;
use anyhow::{Result, bail};
use std::{ffi::c_void, ptr::null};

const BUFFERS: usize = 3;
const FRAMES: usize = 1024;

type Queue = *mut c_void;
/// Fills interleaved stereo samples that will be heard after `latency` seconds.
pub(super) type Fill = Box<dyn Fn(&mut [f32], f64) + Send + Sync>;

/// An open audio device that calls its `Fill` while running.
pub(super) trait Device: Send {
    /// Must not be called while holding a lock that the fill callback takes.
    fn run(&mut self, run: bool);
}

type Callback = unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer);

#[repr(C)]
struct Format {
    sample_rate: f64,
    format: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}
// The leading fields of AudioQueueBuffer. The system allocates these.
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
}
#[repr(C)]
struct Property {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        format: *const Format,
        callback: Callback,
        user: *mut c_void,
        run_loop: *const c_void,
        mode: *const c_void,
        flags: u32,
        queue: *mut Queue,
    ) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, size: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(
        queue: Queue,
        buffer: *mut Buffer,
        packets: u32,
        descriptions: *const c_void,
    ) -> i32;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> i32;
    fn AudioQueuePause(queue: Queue) -> i32;
    fn AudioQueueDispose(queue: Queue, immediate: u8) -> i32;
}
#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        property: *const Property,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

/// Delay added by the current output device. Wireless headphones report well
/// over 100 ms, which would otherwise be visible as late lip movement.
fn device_latency() -> f64 {
    let read = |object, selector: &[u8; 4], scope: &[u8; 4]| {
        let property = Property {
            selector: u32::from_be_bytes(*selector),
            scope: u32::from_be_bytes(*scope),
            element: 0,
        };
        let (mut value, mut size) = (0u32, 4u32);
        // SAFETY: each property read here is a 32-bit integer, matching `size`.
        let status = unsafe {
            AudioObjectGetPropertyData(
                object,
                &property,
                0,
                null(),
                &mut size,
                (&raw mut value).cast(),
            )
        };
        (status == 0).then_some(value)
    };
    // Object 1 is the audio system itself.
    let Some(device) = read(1, b"dOut", b"glob") else {
        return 0.0;
    };
    let frames: u32 = [b"ltnc", b"saft", b"fsiz"]
        .iter()
        .filter_map(|selector| read(device, selector, b"outp"))
        .sum();
    (f64::from(frames) / RATE).min(1.0)
}

struct Source {
    fill: Fill,
    device: std::sync::atomic::AtomicU64,
    calls: std::sync::atomic::AtomicU32,
}

impl Source {
    fn write(&self, buffer: &mut Buffer) {
        use std::sync::atomic::Ordering::Relaxed;
        // Check for a new device about once a second.
        if self.calls.fetch_add(1, Relaxed).is_multiple_of(47) {
            self.device.store(device_latency().to_bits(), Relaxed);
        }
        let queued = ((BUFFERS - 1) * FRAMES) as f64 / RATE;
        let latency = queued + f64::from_bits(self.device.load(Relaxed));
        // SAFETY: the system allocated `capacity` aligned bytes for this buffer
        // and leaves it to us until it is enqueued again.
        let samples = unsafe {
            std::slice::from_raw_parts_mut(buffer.data.cast::<f32>(), buffer.capacity as usize / 4)
        };
        (self.fill)(samples, latency);
        buffer.size = buffer.capacity;
    }
}

unsafe extern "C" fn refill(source: *mut c_void, queue: Queue, buffer: *mut Buffer) {
    // SAFETY: `Output` frees the source only after disposing the queue, which
    // waits for running callbacks.
    unsafe {
        (*source.cast::<Source>()).write(&mut *buffer);
        AudioQueueEnqueueBuffer(queue, buffer, 0, null());
    }
}

pub(super) struct Output {
    queue: Queue,
    _source: Box<Source>,
    running: bool,
}
// Audio Queue functions may be called from any thread.
unsafe impl Send for Output {}

impl Output {
    pub fn open(fill: Fill) -> Result<Self> {
        let source = Box::new(Source {
            fill,
            device: Default::default(),
            calls: Default::default(),
        });
        let format = Format {
            sample_rate: RATE,
            format: u32::from_be_bytes(*b"lpcm"),
            flags: 1 | 8, // packed native floats
            bytes_per_packet: 8,
            frames_per_packet: 1,
            bytes_per_frame: 8,
            channels: 2,
            bits: 32,
            reserved: 0,
        };
        let mut queue = std::ptr::null_mut();
        unsafe {
            let user = (&raw const *source).cast_mut().cast();
            let status = AudioQueueNewOutput(&format, refill, user, null(), null(), 0, &mut queue);
            if status != 0 {
                bail!("Cannot open the audio output (error {status})");
            }
            let output = Self {
                queue,
                _source: source,
                running: false,
            };
            for _ in 0..BUFFERS {
                let mut buffer = std::ptr::null_mut();
                let status = AudioQueueAllocateBuffer(queue, (FRAMES * 8) as u32, &mut buffer);
                if status != 0 {
                    bail!("Cannot prepare the audio output (error {status})");
                }
                output._source.write(&mut *buffer);
                AudioQueueEnqueueBuffer(queue, buffer, 0, null());
            }
            Ok(output)
        }
    }
}

impl Device for Output {
    fn run(&mut self, run: bool) {
        if self.running == run {
            return;
        }
        let status = unsafe {
            if run {
                AudioQueueStart(self.queue, null())
            } else {
                AudioQueuePause(self.queue)
            }
        };
        // Keep the old state after a failure so the next frame tries again.
        if status == 0 {
            self.running = run;
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            AudioQueueDispose(self.queue, 1);
        }
    }
}
