use super::*;
use tokio::sync::watch;

const MINI_SIZE: [f32; 2] = [520.0, 158.0];

pub(super) struct Monitor {
    hash: String,
    index: usize,
    updates: watch::Receiver<StreamStatus>,
    floating: bool,
    screen: cinema::Screen,
}

impl Monitor {
    pub(super) fn new(
        hash: &str,
        index: usize,
        updates: watch::Receiver<StreamStatus>,
        endpoint: tokio::sync::oneshot::Receiver<String>,
    ) -> Self {
        Self {
            hash: hash.into(),
            index,
            updates,
            floating: false,
            screen: cinema::Screen::new(endpoint),
        }
    }
}

pub(super) fn speed_status(stats: BufferStats) -> (&'static str, Color32) {
    if stats.through_end {
        ("Buffered to end", ACID)
    } else if stats.download_bps < stats.demand_bps {
        ("Too slow", ALARM)
    } else if stats.download_bps < stats.demand_bps.saturating_mul(5) / 4 {
        ("Little headroom", VOLT)
    } else {
        ("Speed sufficient", ACID)
    }
}

impl TorrentApp {
    pub(super) fn player_screen(
        &mut self,
        ctx: &Context,
        frame: &eframe::Frame,
        snapshot: &Snapshot,
        p: Palette,
    ) -> bool {
        let Some(monitor) = self.monitor.as_mut() else {
            return false;
        };
        if monitor.updates.has_changed().is_err() {
            monitor.screen.exit_fullscreen(ctx);
            self.monitor = None;
            return false;
        }
        let Some(t) = snapshot.torrents.iter().find(|t| t.hash == monitor.hash) else {
            return false;
        };
        let Some(file) = t.files.get(monitor.index) else {
            return false;
        };
        if self.add_open
            || self.settings_open
            || self.deleting.is_some()
            || self.selected.is_some()
            || self.playback.is_some()
        {
            return false;
        }
        let state = *monitor.updates.borrow();
        match monitor.screen.show(ctx, frame, file, state, p) {
            cinema::View::Hidden => false,
            cinema::View::Open => true,
            cinema::View::Closed => {
                self.monitor = None;
                true
            }
        }
    }

    pub(super) fn stream_monitor(&mut self, ctx: &Context, snapshot: &Snapshot, p: Palette) {
        let Some(monitor) = self.monitor.as_mut() else {
            return;
        };
        if monitor.updates.has_changed().is_err() {
            self.monitor = None;
            return;
        }
        let Some(torrent) = snapshot.torrents.iter().find(|t| t.hash == monitor.hash) else {
            return;
        };
        let Some(file) = torrent.files.get(monitor.index) else {
            return;
        };
        let state = *monitor.updates.borrow();
        let frame = Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::symmetric(24, 12));
        // Docked panels follow the page column, which can outgrow a `Margin`.
        let docked = Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::symmetric(0, 12));
        let mut stop = false;
        if monitor.floating {
            TopBottomPanel::bottom("floating-stream")
                .frame(docked)
                .show_separator_line(false)
                .show(ctx, |ui| {
                    top_rule(ui, p);
                    gutter(ui, |ui| {
                        ui.horizontal(|ui| {
                            icon_badge(ui, Glyph::Play, ACID, 28.0);
                            muted(ui, "Stream monitor is floating", p);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if compact(ui, "Dock monitor", None, p).clicked() {
                                    monitor.floating = false;
                                }
                            });
                        });
                    });
                });
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("stream-monitor"),
                ViewportBuilder::default()
                    .with_title("Stream monitor")
                    .with_inner_size(MINI_SIZE)
                    .with_resizable(false)
                    .with_always_on_top(),
                |child, _| {
                    if child.input(|i| i.viewport().close_requested()) {
                        monitor.floating = false;
                    }
                    CentralPanel::default().frame(frame).show(child, |ui| {
                        stop = monitor.draw(ui, file, state, p);
                    });
                    child.request_repaint_after(Duration::from_millis(500));
                },
            );
        } else {
            TopBottomPanel::bottom("stream-monitor")
                .frame(docked)
                .show_separator_line(false)
                .show(ctx, |ui| {
                    top_rule(ui, p);
                    gutter(ui, |ui| stop = monitor.draw(ui, file, state, p));
                });
        }
        if stop {
            // Closing the last receiver cancels just the local server.
            self.monitor = None;
            self.notice("Stream stopped. Torrent stays in your library.", false);
        }
    }
}

/// The rule between a bottom panel with 12px of padding and what is above it.
fn top_rule(ui: &Ui, p: Palette) {
    let r = ui.max_rect();
    ui.painter().hline(
        ui.ctx().content_rect().x_range(),
        r.top() - 11.0,
        Stroke::new(2.0_f32, p.line),
    );
}

impl Monitor {
    fn draw(&mut self, ui: &mut Ui, file: &TorrentFile, state: StreamStatus, p: Palette) -> bool {
        let full = file.completed == file.size;
        let timeline = self.screen.timeline();
        let state = match (&timeline, state) {
            (Some(t), StreamStatus::Streaming(s)) => {
                StreamStatus::Streaming(cinema::playback_stats(s, t, file.size))
            }
            _ => state,
        };
        let stats = match state {
            StreamStatus::Buffering(stats) | StreamStatus::Streaming(stats) => Some(stats),
            _ => None,
        };
        let starting = matches!(state, StreamStatus::Buffering(_) | StreamStatus::Preparing);
        let (label, tone) = match state {
            _ if full => ("Downloaded", ACID),
            StreamStatus::Preparing => ("Preparing", PAPER),
            StreamStatus::Waiting => ("Waiting for player", PAPER),
            StreamStatus::Buffering(s) | StreamStatus::Streaming(s) => speed_status(s),
        };
        let mut stop = false;
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            if self.screen.can_show() {
                if icon_button(ui, Glyph::Play, "Show video player", p).clicked() {
                    self.screen.expand();
                    self.floating = false;
                }
            } else {
                icon_badge(ui, Glyph::Play, ACID, 34.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                stop = ghost(ui, if starting { "Cancel" } else { "Stop stream" }, None, p)
                    .on_hover_text("End this stream and keep downloading")
                    .clicked();
                if compact(
                    ui,
                    if self.floating { "Dock" } else { "Float" },
                    Some(Glyph::External),
                    p,
                )
                .on_hover_text(if self.floating {
                    "Return to the main window"
                } else {
                    "Keep the monitor above other windows"
                })
                .clicked()
                {
                    self.floating = !self.floating;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = file
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&file.name);
                    ui.add(Label::new(display(name, 14.5).color(p.text)).truncate())
                        .on_hover_text(&file.name);
                });
            });
        });
        let fraction = stats.map_or(0.0, BufferStats::fraction);
        ui.horizontal(|ui| {
            let lead = if full {
                "Available offline".to_owned()
            } else if let Some(t) = &timeline {
                format!("{} s buffered", t.ahead() as u64)
            } else if let Some(s) = stats {
                format!("≈ {} s {}",s.seconds(), if starting {"buffered"} else {"ahead"})
            } else if starting {
                "Starting stream".into()
            } else {
                "Stream ready".into()
            };
            ui.label(display(lead, 18.0).color(p.text))
                .on_hover_text(if timeline.is_some() {
                    "Continuous video loaded ahead of the playback position"
                } else {
                    "Estimated from verified pieces beyond the player's latest read. The player may also cache video."
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                status_pill(ui,label,tone,p).on_hover_text("Speed sufficient means the torrent is downloading at least 25% faster than estimated demand. Missing pieces can still cause pauses.");
            });
        });
        let bar = if tone == PAPER { p.line } else { tone };
        progress(ui, if full { 1.0 } else { fraction }, bar, 6.0, p);
        if full {
            muted(
                ui,
                "The entire video is on disk. No download speed is needed.",
                p,
            );
        } else if let Some(s) = stats {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (title, value) in [("Download", s.download_bps), ("Est. need", s.demand_bps)] {
                    muted(ui, title, p);
                    ui.label(
                        RichText::new(speed(value as f64))
                            .font(mono_bold(12.0))
                            .color(p.text),
                    );
                    ui.add_space(4.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    muted(
                        ui,
                        format!(
                            "{} {:.0}%",
                            if starting { "Startup" } else { "Reserve" },
                            fraction * 100.0
                        ),
                        p,
                    );
                });
            });
        } else {
            muted(ui, "Live estimates appear as the player requests video.", p);
        }
        stop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_monitor_fits_long_names_and_live_rates_in_both_themes() {
        let ctx = Context::default();
        ctx.set_fonts(fonts());
        let (_, rx) = watch::channel(StreamStatus::Preparing);
        let mut monitor = Monitor::new("fixture", 0, rx, tokio::sync::oneshot::channel().1);
        monitor.floating = true;
        let file = TorrentFile {
            name: "A long episode name ".repeat(20),
            size: 10_000_000,
            ..Default::default()
        };
        let state = StreamStatus::Streaming(BufferStats {
            buffered: 8_000_000,
            target: 9_000_000,
            demand_bps: 1024 * 1024,
            download_bps: 125 * 1024 * 1024,
            through_end: false,
        });
        let bounds = Rect::from_min_size(Pos2::ZERO, MINI_SIZE.into());
        for light in [false, true] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::new().inner_margin(Margin::symmetric(24, 12)))
                        .show(ctx, |ui| {
                            monitor.draw(ui, &file, state, Palette::new(light));
                            assert!(
                                bounds.contains_rect(ui.min_rect()),
                                "Monitor overflows: {:?}",
                                ui.min_rect()
                            );
                        });
                },
            );
        }
    }

    #[test]
    fn speed_labels_separate_deficit_margin_and_verified_end() {
        let mut sample = BufferStats {
            buffered: 12300,
            target: 20000,
            download_bps: 999,
            demand_bps: 1000,
            through_end: false,
        };
        assert_eq!(sample.seconds(), 12);
        assert_eq!(speed_status(sample).0, "Too slow");
        sample.download_bps = 1000;
        assert_eq!(speed_status(sample).0, "Little headroom");
        sample.download_bps = 1250;
        assert_eq!(speed_status(sample).0, "Speed sufficient");
        sample.download_bps = 0;
        sample.through_end = true;
        assert_eq!(speed_status(sample).0, "Buffered to end");
    }
}
