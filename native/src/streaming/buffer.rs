use super::Video;
use crate::model::{BufferStats, StreamStatus};
use anyhow::{Context, Result};
use std::{
    io::SeekFrom,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt},
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

const MIB: u64 = 1024 * 1024;
// librqbit 8.1.1 prioritizes this much beyond each registered reader.
const READER_WINDOW: u64 = 32 * MIB;

struct Reserve {
    demand: u64,
    risk: f64,
    previous: u64,
}

impl Reserve {
    fn new(length: u64, speed: u64, media_rate: Option<u64>) -> Self {
        // Before the player connects, use a bounded one-hour estimate.
        let demand = media_rate.unwrap_or_else(|| (length / 3600).clamp(MIB / 4, 8 * MIB));
        let mut reserve = Self {
            demand,
            risk: 0.0,
            previous: speed,
        };
        reserve.sample(speed);
        reserve
    }

    fn sample(&mut self, speed: u64) {
        // React immediately to a shortfall or sharp drop. Require sustained
        // recovery before shrinking the reserve again.
        let headroom = speed as f64 / self.demand as f64;
        let drop = 1.0 - speed as f64 / self.previous.max(1) as f64;
        let risk = (2.0 - headroom).max(2.0 * drop).clamp(0.0, 1.0);
        self.risk = risk.max(self.risk * 0.94);
        self.previous = speed;
    }

    fn observe_player(&mut self, sent: u64, elapsed: Duration) {
        let rate = (sent as f64 / elapsed.as_secs_f64()) as u64;
        // A paused or starved player is not evidence of a lower video bitrate.
        if rate > 0 && (rate >= self.demand || self.previous > self.demand) {
            let rate = rate.clamp(self.demand / 2, self.demand * 3);
            self.demand = ((3 * self.demand + rate) / 4).clamp(MIB / 8, 16 * MIB);
        }
    }

    fn stats(&self, buffered: u64, target: u64, through_end: bool) -> BufferStats {
        BufferStats {
            buffered,
            target,
            through_end,
            download_bps: self.previous,
            demand_bps: self.demand,
        }
    }

    fn startup(&self, length: u64) -> u64 {
        let seconds = 12.0 + 33.0 * self.risk;
        ((seconds * self.demand as f64) as u64)
            .clamp(4 * MIB, 64 * MIB)
            .min(length)
    }

    fn ahead(&self) -> u64 {
        let seconds = 60.0 + 60.0 * self.risk;
        let floor = READER_WINDOW as f64 * (1.0 + self.risk);
        ((seconds * self.demand as f64).max(floor) as u64).min(256 * MIB)
    }
}

impl Video {
    fn download_rate(&self) -> u64 {
        self.torrent
            .live()
            .map_or(0, |live| live.down_speed_estimator().bps())
    }

    // FileStream waits for a verified piece before returning even one byte.
    // Skip the rest of that piece without copying the movie through memory.
    async fn verify_piece(
        &self,
        reader: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncSeek + Unpin),
        at: u64,
    ) -> Result<u64> {
        reader.seek(SeekFrom::Start(at)).await?;
        reader.read_u8().await?;
        let within = (self.offset + at) % self.piece_size;
        Ok(at.saturating_add(self.piece_size - within).min(self.length))
    }

    pub(super) async fn buffer(&mut self, progress: &watch::Sender<StreamStatus>) -> Result<()> {
        let mut tail = self.torrent.clone().stream(self.index)?;
        tail.seek(SeekFrom::Start(self.length.saturating_sub(MIB)))
            .await?;
        let mut reader = self.torrent.clone().stream(self.index)?;
        let mut reserve = Reserve::new(self.length, self.download_rate(), self.media_rate);
        if matches!(self.mime, "video/mp4" | "video/quicktime") {
            let mut prefix = vec![0; self.length.min(4096) as usize];
            progress.send_replace(StreamStatus::Buffering(reserve.stats(
                0,
                reserve.startup(self.length),
                false,
            )));
            timeout(Duration::from_secs(180), reader.read_exact(&mut prefix))
                .await
                .context(
                    "Waiting for the first video pieces timed out. Check peers and try again.",
                )??;
            self.media_rate = super::mp4::average_rate(&prefix, self.length);
            reserve = Reserve::new(self.length, self.download_rate(), self.media_rate);
        }
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut ready = 0;
        let report = |reserve: &Reserve, ready| {
            let target = reserve.startup(self.length);
            let stats = reserve.stats(ready, target, ready == self.length);
            progress.send(StreamStatus::Buffering(stats)).is_err() || ready >= target
        };
        while !report(&reserve, ready) {
            // Time out a stalled piece, not a slow but progressing download.
            let piece = timeout(
                Duration::from_secs(180),
                self.verify_piece(&mut reader, ready),
            );
            tokio::pin!(piece);
            loop {
                tokio::select! {
                    result = &mut piece => {
                        ready = result.context("Buffering timed out. Check peers and try Stream again.")??;
                        break;
                    }
                    _ = tick.tick() => {
                        reserve.sample(self.download_rate());
                        if report(&reserve, ready) {
                            return Ok(());
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) async fn prefetch(
        &self,
        cursor: &AtomicU64,
        end: u64,
        report: &watch::Sender<Option<BufferStats>>,
    ) -> Result<()> {
        let mut position = cursor.load(Ordering::Relaxed);
        let mut frontier = position;
        let mut reserve = Reserve::new(self.length, self.download_rate(), self.media_rate);
        let mut sampled = Instant::now();
        let mut warmup = true;
        let mut probe = None;
        loop {
            let now = Instant::now();
            let next = now + Duration::from_secs(1);
            let current = cursor.load(Ordering::Relaxed);
            let elapsed = now - sampled;
            // Ignore the initial burst into socket and player caches.
            if elapsed >= Duration::from_secs(8) {
                if !warmup && self.media_rate.is_none() {
                    reserve.observe_player(current - position, elapsed);
                }
                warmup = false;
                position = current;
                sampled = now;
            }
            reserve.sample(self.download_rate());
            frontier = frontier.max(current);
            let ahead = reserve.ahead();
            let target = current.saturating_add(ahead).min(end + 1);
            if frontier < target {
                // Advance only through contiguous verified pieces. The extra
                // reader cannot skip an urgent gap to request later pieces.
                let reader = match &mut probe {
                    Some(reader) => reader,
                    None => probe.insert(self.torrent.clone().stream(self.index)?),
                };
                while frontier < target {
                    match tokio::time::timeout_at(next, self.verify_piece(reader, frontier)).await {
                        Ok(result) => frontier = result?,
                        Err(_) => break,
                    }
                    tokio::task::yield_now().await;
                }
            }
            if frontier >= target {
                probe = None;
            }
            // The socket can move while we wait for a piece. Subtract its
            // current position, never the position from the previous tick.
            let sent = cursor.load(Ordering::Relaxed);
            let verified = frontier.min(self.length).saturating_sub(sent);
            let goal = ahead.min(self.length.saturating_sub(sent));
            report.send_replace(Some(reserve.stats(verified, goal, frontier >= self.length)));
            if report.is_closed() {
                return Ok(());
            }
            sleep_until(next).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slowdown_expands_both_reserves_and_recovery_is_gradual() {
        let length = 3600 * MIB;
        let mut r = Reserve::new(length, 4 * MIB, None);
        let baseline = (r.startup(length), r.ahead());
        r.sample(MIB / 2);
        assert!(r.startup(length) > baseline.0);
        assert!(r.ahead() > baseline.1);
        let peak = r.ahead();
        r.sample(4 * MIB);
        assert!(r.ahead() < peak && r.ahead() > baseline.1);
        for _ in 0..100 {
            r.sample(4 * MIB);
        }
        assert!(r.ahead() < baseline.1 + MIB);
        r.sample(2 * MIB);
        assert_eq!(r.ahead(), peak);
    }

    #[test]
    fn player_bursts_pauses_and_short_files_are_bounded() {
        let mut r = Reserve::new(3600 * MIB, 0, None);
        let baseline = r.ahead();
        r.observe_player(0, Duration::from_secs(8));
        r.observe_player(MIB, Duration::from_secs(8));
        assert_eq!(r.ahead(), baseline);
        r.observe_player(200 * MIB, Duration::from_secs(8));
        assert!(r.ahead() > baseline && r.ahead() < 2 * baseline);
        for _ in 0..30 {
            r.observe_player(200 * MIB, Duration::from_secs(8));
        }
        assert_eq!(r.ahead(), 256 * MIB);
        assert_eq!(r.startup(123), 123);
        assert_eq!(r.startup(3600 * MIB), 64 * MIB);
    }
}
