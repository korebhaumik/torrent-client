//! Video plays inside the eframe window from a loopback URL supplied by the
//! torrent worker. macOS decodes with the bundled FFmpeg on background threads
//! and Windows uses Media Foundation. Only the UI thread owns a `Player`.
#[cfg(target_os = "macos")]
mod audio;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod media;
#[cfg(target_os = "macos")]
mod playback;
#[cfg(target_os = "macos")]
pub(crate) use macos::Player;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub(crate) use win::Player;

#[derive(Default)]
pub(crate) struct Timeline {
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    pub waiting: bool,
    pub ranges: Vec<(f64, f64)>,
}

impl Timeline {
    pub fn normalize(&mut self) {
        if !self.duration.is_finite() || self.duration < 0.0 {
            self.duration = 0.0;
        }
        self.position = self.position.max(0.0).min(self.duration);
        self.ranges.retain_mut(|(start, end)| {
            if !start.is_finite() || !end.is_finite() {
                return false;
            }
            *start = start.max(0.0);
            *end = end.min(self.duration);
            *end > *start
        });
        self.ranges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    }

    pub fn ahead(&self) -> f64 {
        let mut frontier = self.position;
        for &(start, end) in &self.ranges {
            if start > frontier {
                break;
            }
            frontier = frontier.max(end);
        }
        frontier - self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffered_time_stops_at_gaps_and_tracks_seeks() {
        let mut t = Timeline {
            duration: 100.0,
            position: 4.0,
            ranges: vec![(45.0, 120.0), (f64::NAN, 50.0), (10.0, 20.0), (-1.0, 12.0)],
            ..Default::default()
        };
        t.normalize();
        assert_eq!(t.ahead(), 16.0);
        t.position = 35.0;
        assert_eq!(t.ahead(), 0.0);
        t.position = 70.0;
        assert_eq!(t.ahead(), 30.0);
    }
}
