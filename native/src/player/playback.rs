//! Playback state shared by four threads: one reads packets, two decode, and
//! the audio device's own thread plays sound. The UI only takes snapshots.
//!
//! A seek raises `epoch`. Work started under an older epoch is discarded, which
//! also cancels a read that is blocked on a piece that has not arrived yet.
use super::{
    Timeline,
    audio::{Device, Fill},
    media::{Decoder, Input, Packet, RATE, Read, Resampler, Scaler},
};
use anyhow::{Context, Result, bail};
use eframe::egui::ColorImage;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};

const PICTURES: usize = 4;
const SOUND: usize = RATE as usize; // half a second of stereo samples
/// Read-ahead limits. The torrent keeps a larger verified reserve on disk.
const AHEAD_SECONDS: f64 = 60.0;
const AHEAD_BYTES: usize = 96 * 1024 * 1024;
const HARD_BYTES: usize = 2 * AHEAD_BYTES;
/// Reserve to rebuild before resuming, so a slow download does not stutter.
const RESUME_SECONDS: f64 = 2.0;
/// Once one track is read this far ahead, a silent other track has a real gap.
const GAP_SECONDS: f64 = 5.0;
const SYNC: f64 = 0.04;

#[derive(Clone)]
pub(super) struct Picture {
    pub time: f64,
    pub image: Arc<ColorImage>,
    pub aspect: f32,
    pub serial: u64,
}

#[derive(Default)]
struct Track {
    present: bool,
    packets: VecDeque<Packet>,
    bytes: usize,
    /// Presentation time read so far.
    end: f64,
    /// The decoder returned everything up to the end of the file.
    drained: bool,
}

impl Track {
    fn restart(&mut self, at: f64) {
        self.packets.clear();
        self.bytes = 0;
        self.end = at;
        self.drained = false;
    }
}

struct Clock {
    time: f64,
    since: Option<Instant>,
    /// How long to extrapolate without news from the audio device.
    limit: f64,
}

impl Clock {
    fn now(&self) -> f64 {
        let passed = self.since.map_or(0.0, |at| at.elapsed().as_secs_f64());
        self.time + passed.min(self.limit)
    }
    fn set(&mut self, time: f64, running: bool) {
        self.time = time;
        self.since = running.then(Instant::now);
    }
}

pub(super) struct State {
    opened: bool,
    pub error: Option<String>,
    /// Explains missing sound while the picture still plays.
    pub notice: Option<String>,
    duration: f64,
    paused: bool,
    buffering: bool,
    finished_reading: bool,
    seek: Option<f64>,
    target: f64,
    video: Track,
    audio: Track,
    pictures: VecDeque<Picture>,
    serial: u64,
    sound: VecDeque<f32>,
    /// Time of the first queued sample, and of the next one the device needs.
    sound_at: f64,
    cursor: f64,
    clock: Clock,
    pub volume: f32,
}

impl State {
    fn new() -> Self {
        Self {
            opened: false,
            error: None,
            notice: None,
            duration: 0.0,
            paused: false,
            buffering: true,
            finished_reading: false,
            seek: None,
            target: 0.0,
            video: Track::default(),
            audio: Track::default(),
            pictures: VecDeque::new(),
            serial: 0,
            sound: VecDeque::new(),
            sound_at: 0.0,
            cursor: 0.0,
            clock: Clock {
                time: 0.0,
                since: None,
                limit: f64::INFINITY,
            },
            volume: 1.0,
        }
    }

    fn track(&mut self, video: bool) -> &mut Track {
        if video {
            &mut self.video
        } else {
            &mut self.audio
        }
    }

    fn full(&self) -> bool {
        let now = self.clock.now();
        let bytes = self.video.bytes + self.audio.bytes;
        let every = |test: &dyn Fn(&Track) -> bool| {
            [&self.video, &self.audio]
                .into_iter()
                .all(|t| !t.present || test(t))
        };
        bytes >= HARD_BYTES
            || bytes >= AHEAD_BYTES && every(&|t| !t.packets.is_empty())
            || every(&|t| t.end - now >= AHEAD_SECONDS)
    }

    /// Continuous time read for both tracks.
    fn read_until(&self) -> f64 {
        if self.finished_reading {
            return self.duration.max(self.video.end).max(self.audio.end);
        }
        let (video, audio) = (self.video.end, self.audio.end);
        if !self.audio.present || audio + GAP_SECONDS < video {
            video
        } else if video + GAP_SECONDS < audio {
            audio
        } else {
            video.min(audio)
        }
    }

    fn starved(&self, now: f64) -> bool {
        if self.finished_reading || self.full() {
            return false;
        }
        let video = self.video.packets.is_empty()
            && self.pictures.len() <= 1
            && self.pictures.front().is_none_or(|p| now >= p.time)
            && self.audio.end < now + GAP_SECONDS;
        let audio = self.audio.present
            && self.audio.packets.is_empty()
            && self.sound.is_empty()
            && self.video.end < now + GAP_SECONDS;
        video || audio
    }

    fn ready(&self, now: f64) -> bool {
        (!self.pictures.is_empty() || self.video.drained)
            && (self.finished_reading || self.full() || self.read_until() - now >= RESUME_SECONDS)
    }

    fn ended(&self, now: f64) -> bool {
        self.finished_reading
            && self.video.drained
            && self.pictures.len() <= 1
            && self.pictures.front().is_none_or(|p| now >= p.time)
            && (!self.audio.present || self.audio.drained && self.sound.is_empty())
    }

    /// Move between playing, buffering, and finished.
    pub fn tick(&mut self) {
        if !self.opened {
            return;
        }
        let now = self.clock.now();
        if self.buffering {
            if self.ready(now) {
                self.buffering = false;
                self.clock.set(now, !self.paused);
            }
        } else if self.ended(now) {
            // The container's duration can differ slightly from its last frame.
            if self.duration <= 0.0 {
                self.duration = now;
            }
            self.paused = true;
            self.clock.set(self.duration, false);
        } else if self.starved(now) {
            self.buffering = true;
            self.clock.set(now, false);
        }
    }

    /// The picture for the current time. Older ones are released.
    pub fn picture(&mut self) -> Option<&Picture> {
        let now = self.clock.now();
        while self.pictures.get(1).is_some_and(|p| p.time <= now) {
            self.pictures.pop_front();
        }
        self.pictures.front()
    }

    pub fn timeline(&self) -> Timeline {
        let position = self.clock.now();
        let end = self.read_until();
        Timeline {
            position,
            duration: if self.duration > 0.0 {
                self.duration
            } else {
                end
            },
            paused: self.paused,
            waiting: self.buffering,
            ranges: vec![(position.min(self.target), end)],
        }
    }

    fn add_sound(&mut self, mut at: f64, mut samples: &[f32]) {
        if self.sound.is_empty() {
            self.sound_at = at;
        }
        let end = self.sound_at + (self.sound.len() / 2) as f64 / RATE;
        let count = |seconds: f64| (seconds * RATE) as usize * 2;
        if at > end + SYNC {
            // Keep the queue continuous across gaps in the track.
            let gap = count((at - end).min(30.0));
            self.sound.extend(std::iter::repeat_n(0.0, gap));
        } else if at < end - SYNC {
            let repeated = count(end - at).min(samples.len());
            samples = &samples[repeated..];
            at = end;
        }
        debug_assert!(at.is_finite());
        self.sound.extend(samples);
    }

    /// Mix the next device buffer. Sound is aligned to the cursor, so a gap in
    /// one track never shifts it against the other.
    fn mix(&mut self, out: &mut [f32]) {
        let total = out.len() / 2;
        let mut done = 0;
        while done < total {
            let left = total - done;
            let gap = self.sound_at - self.cursor;
            if self.sound.is_empty() || gap > SYNC {
                let silent = if self.sound.is_empty() {
                    left
                } else {
                    ((gap * RATE).ceil() as usize).clamp(1, left)
                };
                self.cursor += silent as f64 / RATE;
                done += silent;
            } else if gap < -SYNC {
                let late = ((-gap * RATE).ceil() as usize).min(self.sound.len() / 2);
                self.sound.drain(..late * 2);
                self.sound_at += late as f64 / RATE;
            } else {
                let count = left.min(self.sound.len() / 2);
                let target = &mut out[done * 2..(done + count) * 2];
                for (to, from) in target.iter_mut().zip(self.sound.drain(..count * 2)) {
                    *to = from * self.volume;
                }
                self.sound_at += count as f64 / RATE;
                self.cursor = self.sound_at;
                done += count;
            }
        }
    }
}

enum Work {
    Packet(Packet),
    /// No more packets follow. Release the frames held by the decoder.
    Drain,
    Restart,
    Closed,
}

pub(super) struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    epoch: AtomicU64,
    /// Epoch of the read in progress.
    reading: AtomicU64,
    closed: AtomicBool,
    // The audio callback locks `state`, so never hold `state` while locking this.
    output: Mutex<Option<Box<dyn Device>>>,
}

impl Shared {
    pub fn start(
        url: &str,
        open: impl FnOnce(Fill) -> Result<Box<dyn Device>> + Send + 'static,
    ) -> Result<Arc<Self>> {
        let shared = Arc::new(Self {
            state: Mutex::new(State::new()),
            wake: Condvar::new(),
            epoch: AtomicU64::new(0),
            reading: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            output: Mutex::new(None),
        });
        let url = url.to_owned();
        shared.spawn("video-reader", move |s| s.read(&url, open))?;
        Ok(shared)
    }

    fn spawn(
        self: &Arc<Self>,
        name: &str,
        run: impl FnOnce(&Arc<Self>) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let shared = self.clone();
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                if let Err(error) = run(&shared) {
                    let mut state = shared.lock();
                    state.paused = true;
                    state.error.get_or_insert(error.to_string());
                }
            })
            .context("Cannot start playback")?;
        Ok(())
    }

    // State stays consistent between statements, so a panic in one playback
    // thread must not take the UI down with a poisoned lock.
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn output(&self) -> MutexGuard<'_, Option<Box<dyn Device>>> {
        self.output.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        // Changes notify this. Only the passage of time needs polling.
        let timeout = if state.clock.since.is_some() { 10 } else { 200 };
        let result = self
            .wake
            .wait_timeout(state, Duration::from_millis(timeout));
        result.unwrap_or_else(PoisonError::into_inner).0
    }

    pub fn close(&self) {
        self.closed.store(true, SeqCst);
        self.wake.notify_all();
        // The output's callback holds a reference to this object.
        let output = self.output().take();
        drop(output);
    }

    /// Match the audio device to the current state. Paused videos let it sleep.
    pub fn sync_output(&self) {
        let paused = self.lock().paused;
        if let Some(output) = self.output().as_mut() {
            output.run(!paused);
        }
    }

    pub fn pause(&self, pause: bool) {
        let mut state = self.lock();
        let now = state.clock.now();
        state.paused = pause;
        let running = !pause && !state.buffering;
        state.clock.set(now, running);
        drop(state);
        self.sync_output();
    }

    pub fn seek(&self, seconds: f64) {
        let mut state = self.lock();
        if !state.opened {
            return;
        }
        let at = seconds.clamp(0.0, state.duration.max(0.0));
        self.epoch.fetch_add(1, SeqCst);
        state.seek = Some(at);
        state.target = at;
        state.cursor = at;
        state.clock.set(at, false);
        state.buffering = true;
        state.finished_reading = false;
        state.video.restart(at);
        state.audio.restart(at);
        state.sound.clear();
        let pictures = std::mem::take(&mut state.pictures);
        drop(state);
        drop(pictures);
        self.wake.notify_all();
    }

    fn cancelled(&self) -> bool {
        self.closed.load(SeqCst) || self.epoch.load(SeqCst) != self.reading.load(SeqCst)
    }

    fn read(
        self: &Arc<Self>,
        url: &str,
        open: impl FnOnce(Fill) -> Result<Box<dyn Device>>,
    ) -> Result<()> {
        let shared = self.clone();
        let mut input = match Input::open(url, Box::new(move || shared.cancelled())) {
            Err(_) if self.closed.load(SeqCst) => return Ok(()),
            input => input?,
        };
        let video = input.decoder(input.video)?;
        let mut notice = None;
        let audio = input
            .audio
            .map(|index| self.open_audio(&input, index, open));
        let audio = match audio {
            Some(Err(error)) => {
                notice = Some(format!("No sound: {error}"));
                input.audio = None;
                None
            }
            audio => audio.and_then(Result::ok),
        };
        {
            let mut state = self.lock();
            state.opened = true;
            state.duration = input.duration;
            state.notice = notice;
            state.video.present = true;
            state.audio.present = audio.is_some();
            if audio.is_some() {
                state.clock.limit = 0.25;
            }
        }
        self.spawn("video-decoder", |s| s.decode_video(video))?;
        if let Some((decoder, resampler)) = audio {
            self.spawn("audio-decoder", |s| s.decode_audio(decoder, resampler))?;
        }
        self.sync_output();

        loop {
            let mut state = self.lock();
            let epoch = self.epoch.load(SeqCst);
            self.reading.store(epoch, SeqCst);
            if self.closed.load(SeqCst) {
                return Ok(());
            }
            if let Some(at) = state.seek.take() {
                drop(state);
                if let Err(error) = input.seek(at)
                    && !self.cancelled()
                {
                    return Err(error);
                }
                continue;
            }
            if state.finished_reading || state.full() {
                drop(self.wait(state));
                continue;
            }
            drop(state);
            let read = input.read();
            let mut state = self.lock();
            if self.cancelled() {
                continue;
            }
            match read? {
                Read::End => state.finished_reading = true,
                Read::Interrupted => {}
                Read::Packet(packet) => {
                    let video = packet.stream() == input.video;
                    if video || Some(packet.stream()) == input.audio {
                        let end = input.packet_end(&packet);
                        let track = state.track(video);
                        track.end = end.map_or(track.end, |end| track.end.max(end));
                        track.bytes += packet.size();
                        track.packets.push_back(packet);
                    }
                }
            }
            state.tick();
            drop(state);
            self.wake.notify_all();
        }
    }

    fn open_audio(
        self: &Arc<Self>,
        input: &Input,
        index: i32,
        open: impl FnOnce(Fill) -> Result<Box<dyn Device>>,
    ) -> Result<(Decoder, Resampler)> {
        let decoder = input.decoder(index)?;
        let resampler = Resampler::new()?;
        let shared = self.clone();
        let output = open(Box::new(move |out, latency| shared.play(out, latency)))?;
        let mut slot = self.output();
        if self.closed.load(SeqCst) {
            bail!("Playback closed");
        }
        *slot = Some(output);
        Ok((decoder, resampler))
    }

    /// Runs on the audio device's thread, which is also the playback clock.
    fn play(&self, out: &mut [f32], latency: f64) {
        out.fill(0.0);
        let mut state = self.lock();
        state.tick();
        if !state.opened || state.paused || state.buffering {
            return;
        }
        let heard = state.cursor - latency;
        state.mix(out);
        // Extrapolate to the moment this buffer starts being audible.
        state.clock.set(heard, true);
        drop(state);
        self.wake.notify_all();
    }

    /// The next step for a decoder. Restart is returned once after each seek.
    fn work(&self, video: bool, epoch: &mut u64) -> Work {
        let mut state = self.lock();
        loop {
            if self.closed.load(SeqCst) {
                return Work::Closed;
            }
            let current = self.epoch.load(SeqCst);
            if current != *epoch {
                *epoch = current;
                return Work::Restart;
            }
            state.tick();
            state.picture();
            let finished = state.finished_reading;
            let track = state.track(video);
            if let Some(packet) = track.packets.pop_front() {
                track.bytes -= packet.size();
                drop(state);
                self.wake.notify_all();
                return Work::Packet(packet);
            }
            if finished && !track.drained {
                return Work::Drain;
            }
            state = self.wait(state);
        }
    }

    /// Wait until `room` is true. None means the decoded data is obsolete.
    fn room(&self, epoch: u64, room: impl Fn(&mut State) -> bool) -> Option<MutexGuard<'_, State>> {
        let mut state = self.lock();
        loop {
            if self.closed.load(SeqCst) || self.epoch.load(SeqCst) != epoch {
                return None;
            }
            state.tick();
            if room(&mut state) {
                return Some(state);
            }
            state = self.wait(state);
        }
    }

    fn drained(&self, video: bool, epoch: u64) {
        if let Some(mut state) = self.room(epoch, |_| true) {
            state.track(video).drained = true;
        }
    }

    fn decode_video(&self, mut decoder: Decoder) -> Result<()> {
        let mut scaler = Scaler::new()?;
        let mut epoch = 0;
        let mut first = true;
        let mut dropped = 0;
        loop {
            let work = self.work(true, &mut epoch);
            match &work {
                Work::Closed => return Ok(()),
                Work::Restart => {
                    decoder.flush();
                    first = true;
                    continue;
                }
                Work::Packet(packet) => decoder.send(Some(packet)),
                Work::Drain => decoder.send(None),
            }
            while let Some((time, length)) = decoder.receive() {
                let Some(state) = self.room(epoch, |s| {
                    s.picture();
                    s.pictures.len() < PICTURES
                }) else {
                    break;
                };
                // Decode from the keyframe without showing the way to the target.
                if time + length <= state.target {
                    continue;
                }
                // A decoder that cannot keep up skips conversion, but still
                // shows some pictures.
                let late = !state.buffering && time + length < state.clock.now() - 0.05;
                drop(state);
                if late && dropped < 8 {
                    dropped += 1;
                    continue;
                }
                dropped = 0;
                let (image, aspect) = scaler.convert(&decoder)?;
                let Some(mut state) = self.room(epoch, |_| true) else {
                    break;
                };
                if first && epoch > 0 && state.buffering && time > state.target + 1.0 {
                    // Files without an index cannot seek exactly. Continue from
                    // the place that was found instead of waiting for it.
                    state.target = time;
                    state.cursor = time;
                    state.clock.set(time, false);
                }
                first = false;
                state.serial += 1;
                let serial = state.serial;
                state.pictures.push_back(Picture {
                    time,
                    image,
                    aspect,
                    serial,
                });
            }
            if matches!(work, Work::Drain) {
                self.drained(true, epoch);
            }
        }
    }

    fn decode_audio(&self, mut decoder: Decoder, mut resampler: Resampler) -> Result<()> {
        let mut epoch = 0;
        loop {
            let work = self.work(false, &mut epoch);
            match &work {
                Work::Closed => return Ok(()),
                Work::Restart => {
                    decoder.flush();
                    continue;
                }
                Work::Packet(packet) => decoder.send(Some(packet)),
                Work::Drain => decoder.send(None),
            }
            while let Some((time, length)) = decoder.receive() {
                // One damaged audio frame is not worth stopping the video for.
                let Ok(samples) = resampler.convert(&decoder) else {
                    continue;
                };
                let Some(mut state) = self.room(epoch, |s| s.sound.len() < SOUND) else {
                    break;
                };
                if time + length > state.target {
                    state.add_sound(time, samples);
                }
            }
            if matches!(work, Work::Drain) {
                self.drained(false, epoch);
            }
        }
    }
}

#[cfg(test)]
mod tests;
