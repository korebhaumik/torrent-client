use super::*;
use crate::player::{Player, Timeline};
use raw_window_handle::HasWindowHandle;
use tokio::sync::oneshot;

/// How long fullscreen controls stay after the last mouse movement.
const REVEAL_SECONDS: f64 = 2.0;

pub(super) enum View {
    Hidden,
    Open,
    Closed,
}

pub(super) struct Screen {
    endpoint: oneshot::Receiver<String>,
    url: Option<String>,
    player: Option<Player>,
    error: Option<String>,
    hidden: bool,
    /// The player, not the window's own button, entered fullscreen.
    fullscreen: bool,
    reveal: Reveal,
    drag: Option<f64>,
    volume: f32,
    muted: bool,
}

impl Screen {
    pub(super) fn new(endpoint: oneshot::Receiver<String>) -> Self {
        Self {
            endpoint,
            url: None,
            player: None,
            error: None,
            hidden: false,
            fullscreen: false,
            reveal: Reveal::default(),
            drag: None,
            volume: 1.0,
            muted: false,
        }
    }

    pub(super) fn can_show(&self) -> bool {
        self.url.is_some()
    }

    pub(super) fn timeline(&self) -> Option<Timeline> {
        let mut t = self.player.as_ref()?.timeline().ok()?;
        t.normalize();
        (t.duration > 0.0).then_some(t)
    }

    pub(super) fn expand(&mut self) {
        self.hidden = false;
    }

    pub(super) fn exit_fullscreen(&mut self, ctx: &Context) {
        if self.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            self.fullscreen = false;
        }
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        frame: &eframe::Frame,
        file: &TorrentFile,
        state: StreamStatus,
        p: Palette,
    ) -> View {
        #[cfg(target_os = "macos")]
        if let Some(player) = &mut self.player {
            let playing = player.timeline().is_ok_and(|t| !t.paused);
            player.sync_power(playing && !self.hidden);
        }
        if self.hidden {
            return View::Hidden;
        }
        if self.url.is_none() {
            let Ok(url) = self.endpoint.try_recv() else {
                return View::Hidden;
            };
            let opened = frame
                .window_handle()
                .map_err(anyhow::Error::from)
                .and_then(|handle| Player::new(handle, &url));
            match opened {
                Ok(player) => self.player = Some(player),
                Err(e) => self.error = Some(e.to_string()),
            }
            self.url = Some(url);
        }
        // The window can also enter or leave fullscreen through the system.
        let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        self.fullscreen &= full;
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut hide = escape && !full;
        let mut close = false;
        let mut toggle_full =
            (escape && full) || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F));
        // Only the macOS player can draw controls over the picture.
        let overlay = cfg!(target_os = "macos") && full && self.player.is_some();
        let bars = !overlay || self.reveal.update(ctx) || self.drag.is_some();
        if !bars {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        #[cfg(target_os = "macos")]
        if overlay && let Some(player) = &mut self.player {
            // Panels share this layer, so they appear above the picture.
            let painter = ctx.layer_painter(LayerId::background());
            player.paint(&painter, ctx.content_rect());
        }
        if bars {
            TopBottomPanel::top("video-title")
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(p.bg)
                        .inner_margin(Margin::symmetric(20, 12)),
                )
                .show(ctx, |ui| {
                    edge_rule(ui, ui.max_rect().bottom() + 11.0, p);
                    ui.horizontal(|ui| {
                        hide |= compact(ui, "Library", Some(Glyph::Library), p)
                            .on_hover_text("Return to the library and keep playing")
                            .clicked();
                        status_pill(ui, "On air", ALARM, p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close = icon_button(
                                ui,
                                Glyph::Close,
                                "Stop stream and keep downloading",
                                p,
                            )
                            .clicked();
                            toggle_full |= compact(
                                ui,
                                if full {
                                    "Exit fullscreen"
                                } else {
                                    "Fullscreen"
                                },
                                Some(Glyph::External),
                                p,
                            )
                            .on_hover_text("F")
                            .clicked();
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let title = file
                                    .path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(&file.name);
                                ui.add(Label::new(display(title, 17.0).color(p.text)).truncate())
                                    .on_hover_text(&file.name);
                            });
                        });
                    });
                });
        }
        if close || hide {
            self.exit_fullscreen(ctx);
            if close {
                return View::Closed;
            }
            #[cfg(windows)]
            if let Some(player) = &self.player {
                let _ = player.place(None);
            }
            self.hidden = true;
            self.drag = None;
            return View::Hidden;
        }
        if toggle_full {
            self.fullscreen = !full;
            self.reveal = Reveal::default();
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        }
        if let Some(player) = &mut self.player {
            let result = player.timeline().and_then(|mut timeline| {
                timeline.normalize();
                let mut actions = Actions::from_keys(ctx);
                if bars {
                    TopBottomPanel::bottom("transport")
                        .show_separator_line(false)
                        .frame(
                            Frame::new()
                                .fill(p.bg)
                                .inner_margin(Margin::symmetric(20, 14)),
                        )
                        .show(ctx, |ui| {
                            edge_rule(ui, ui.max_rect().top() - 13.0, p);
                            #[cfg(target_os = "macos")]
                            if let Some(notice) = player.notice() {
                                muted(ui, notice, p);
                            }
                            playback_status(ui, &timeline, file, state, p);
                            controls(
                                ui,
                                &timeline,
                                &mut actions,
                                &mut self.drag,
                                &mut self.volume,
                                self.muted,
                                p,
                            );
                        });
                }
                actions.apply(player, &timeline, self.volume, &mut self.muted)?;
                // A paused seek still has to show its picture.
                #[cfg(target_os = "macos")]
                if !timeline.paused || timeline.waiting {
                    ctx.request_repaint_after(Duration::from_millis(12));
                }
                if overlay {
                    return Ok(());
                }
                CentralPanel::default()
                    .frame(Frame::new().fill(Color32::BLACK))
                    .show(ctx, |ui| {
                        #[cfg(target_os = "macos")]
                        {
                            player.paint(ui.painter(), ui.max_rect());
                            Ok(())
                        }
                        #[cfg(windows)]
                        {
                            let area = ui.max_rect();
                            let scale = ctx.pixels_per_point();
                            player.place(Some(
                                [area.left(), area.top(), area.width(), area.height()]
                                    .map(|v| (v * scale).round() as i32),
                            ))
                        }
                    })
                    .inner
            });
            if let Err(error) = result {
                self.error = Some(error.to_string());
                self.player = None;
            }
        }
        if let Some(error) = &self.error {
            let mut external = false;
            CentralPanel::default()
                .frame(Frame::new().fill(p.bg).inner_margin(32))
                .show(ctx, |ui| {
                    ui.add_space(24.0);
                    let body = format!(
                        "{error}\nCheck the file format and available peers. The download will continue."
                    );
                    test_card(ui, "Cannot play this video", &body, true, p, |ui| {
                        external = primary(ui, "Try an external player", Some(Glyph::External))
                            .clicked();
                    });
                });
            if external && let Some(url) = self.url.clone() {
                let result = crate::platform::video_player()
                    .and_then(|player| crate::platform::launch_video(player, &url));
                match result {
                    Ok(()) => {
                        self.hidden = true;
                        self.exit_fullscreen(ctx);
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
        View::Open
    }
}

/// Shows fullscreen controls only around recent mouse movement or Tab navigation.
#[derive(Default)]
struct Reveal {
    until: f64,
}

impl Reveal {
    fn update(&mut self, ctx: &Context) -> bool {
        ctx.input(|i| {
            if i.pointer.delta() != Vec2::ZERO || i.pointer.any_down() || i.key_pressed(Key::Tab) {
                self.until = i.time + REVEAL_SECONDS;
            }
            i.time < self.until
        })
    }
}

/// What the user asked for this frame, by keyboard or through the controls.
#[derive(Default)]
struct Actions {
    toggle: bool,
    mute: bool,
    shift: f64,
    seek: Option<f64>,
    volume_changed: bool,
}

impl Actions {
    fn from_keys(ctx: &Context) -> Self {
        let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        Self {
            toggle: key(Key::Space),
            mute: key(Key::M),
            shift: if key(Key::ArrowLeft) {
                -10.0
            } else if key(Key::ArrowRight) {
                10.0
            } else {
                0.0
            },
            ..Self::default()
        }
    }

    fn apply(
        self,
        player: &Player,
        t: &Timeline,
        volume: f32,
        muted: &mut bool,
    ) -> anyhow::Result<()> {
        let mut seek = self.seek;
        if t.duration > 0.0 && self.shift != 0.0 {
            seek = Some((t.position + self.shift).clamp(0.0, t.duration));
        }
        if let Some(to) = seek {
            player.seek(to)?;
        }
        if self.toggle {
            if finished(t) {
                player.seek(0.0)?;
            }
            player.pause(!t.paused)?;
        }
        if self.mute || self.volume_changed {
            *muted = self.mute && !*muted;
            player.volume(if *muted { 0.0 } else { volume })?;
        }
        Ok(())
    }
}

/// A 2px rule across the whole window at `y`, closing off a bar.
fn edge_rule(ui: &Ui, y: f32, p: Palette) {
    ui.painter().with_clip_rect(ui.ctx().content_rect()).hline(
        ui.ctx().content_rect().x_range(),
        y,
        Stroke::new(2.0_f32, p.line),
    );
}

fn finished(t: &Timeline) -> bool {
    t.duration > 0.0 && t.position >= t.duration - 0.1 && t.paused
}

fn clock(seconds: f64) -> String {
    let secs = seconds.max(0.0) as u64;
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

pub(super) fn playback_stats(mut stats: BufferStats, t: &Timeline, size: u64) -> BufferStats {
    if t.duration > 0.0 {
        stats.demand_bps = (size as f64 / t.duration).ceil() as u64;
        // The decoder can have minutes cached beyond the server's read cursor.
        stats.buffered = (t.ahead() * stats.demand_bps as f64) as u64;
        stats.through_end = t.position + t.ahead() >= t.duration;
    }
    stats
}

fn playback_status(ui: &mut Ui, t: &Timeline, file: &TorrentFile, state: StreamStatus, p: Palette) {
    ui.horizontal(|ui| {
        status_pill(
            ui,
            &format!("{} s buffered", t.ahead().floor() as u64),
            ACID,
            p,
        )
        .on_hover_text("Green marks the video loaded by the player. Red shows playback progress.");
        if t.waiting && !t.paused {
            muted(ui, "Buffering…", p);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if file.completed == file.size {
                status_pill(ui, "Available offline", ACID, p);
            } else if let StreamStatus::Streaming(stats) = state {
                let stats = playback_stats(stats, t, file.size);
                let (label, tone) = monitor::speed_status(stats);
                status_pill(ui, label, tone, p);
                muted(
                    ui,
                    format!(
                        "Download {}   ·   Est. need {}   ·   {} on disk",
                        speed(stats.download_bps as f64),
                        speed(stats.demand_bps as f64),
                        bytes(file.completed as f64)
                    ),
                    p,
                );
            } else {
                muted(
                    ui,
                    format!("{} downloaded", bytes(file.completed as f64)),
                    p,
                );
            }
        });
    });
}

fn controls(
    ui: &mut Ui,
    t: &Timeline,
    actions: &mut Actions,
    drag: &mut Option<f64>,
    volume: &mut f32,
    muted_audio: bool,
    p: Palette,
) {
    actions.seek = seek_bar(ui, t, drag, p);
    ui.horizontal(|ui| {
        let (label, icon) = if finished(t) {
            ("Replay", Glyph::Refresh)
        } else if t.paused {
            ("Play", Glyph::Play)
        } else {
            ("Pause", Glyph::Pause)
        };
        actions.toggle |= action(ui, label, Some(icon), ButtonKind::Primary, p)
            .on_hover_text("Space")
            .clicked();
        if compact(ui, "−10 s", None, p)
            .on_hover_text("Seek back 10 seconds · Left arrow")
            .clicked()
        {
            actions.shift = -10.0;
        }
        if compact(ui, "+10 s", None, p)
            .on_hover_text("Seek forward 10 seconds · Right arrow")
            .clicked()
        {
            actions.shift = 10.0;
        }
        ui.label(
            RichText::new(format!(
                "{}  /  {}",
                clock(drag.unwrap_or(t.position)),
                clock(t.duration)
            ))
            .font(mono_bold(13.0))
            .color(p.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().slider_width = 90.0;
            actions.volume_changed = ui
                .add(
                    Slider::new(volume, 0.0..=1.0)
                        .show_value(false)
                        .text("Volume"),
                )
                .changed();
            actions.mute |= compact(ui, if muted_audio { "Unmute" } else { "Mute" }, None, p)
                .on_hover_text("M")
                .clicked();
        });
    });
}

// Keep the accessible slider for pointer capture and keyboard interaction.
// The custom track paints each loaded time range separately, preserving gaps.
fn seek_bar(ui: &mut Ui, t: &Timeline, drag: &mut Option<f64>, p: Palette) -> Option<f64> {
    let mut value = drag.unwrap_or(t.position);
    let response = ui
        .scope(|ui| {
            ui.set_opacity(0.0);
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().interact_size.y = 22.0;
            ui.add_enabled(
                t.duration > 0.0,
                Slider::new(&mut value, 0.0..=t.duration.max(0.01))
                    .show_value(false)
                    .smart_aim(false),
            )
        })
        .inner;
    response.widget_info(|| {
        WidgetInfo::slider(
            ui.is_enabled() && t.duration > 0.0,
            value,
            "Playback position in seconds",
        )
    });
    let rect = response.rect;
    let rail = rect.shrink2(vec2(rect.height() / 2.5, (rect.height() - 8.0) / 2.0));
    let x = |seconds: f64| {
        lerp(
            rail.x_range(),
            (seconds / t.duration.max(0.01)).clamp(0.0, 1.0) as f32,
        )
    };
    let paint = |start, end, color| {
        if end > start {
            ui.painter().rect_filled(
                Rect::from_x_y_ranges(x(start)..=x(end), rail.y_range()),
                0,
                color,
            );
        }
    };
    ui.painter().rect_filled(rail, 0, p.rule);
    for &(start, end) in &t.ranges {
        paint(start, end, ACID);
    }
    paint(0.0, value, ALARM);
    // A square needle marks the playhead.
    let lift = if response.hovered() || response.dragged() {
        9.0
    } else {
        7.0
    };
    let at = pos2(x(value), rail.center().y);
    ui.painter().rect(
        Rect::from_center_size(at, vec2(8.0, lift * 2.0)),
        0,
        p.line,
        Stroke::new(2.0_f32, p.bg),
        StrokeKind::Outside,
    );
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 0, Stroke::new(2.0_f32, p.focus), StrokeKind::Inside);
    }
    if let Some(pos) = response.hover_pos() {
        let hover = remap_clamp(pos.x, rail.x_range(), 0.0..=1.0);
        response
            .clone()
            .on_hover_text_at_pointer(clock(f64::from(hover) * t.duration));
    }
    if response.dragged() {
        *drag = Some(value);
        None
    } else if response.drag_stopped() || response.changed() {
        *drag = None;
        Some(value)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(reveal: &mut Reveal, ctx: &Context, time: f64, events: Vec<Event>) -> bool {
        let input = RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut shown = false;
        let _ = ctx.run(input, |ctx| shown = reveal.update(ctx));
        shown
    }

    #[test]
    fn fullscreen_controls_appear_only_around_mouse_or_tab_use() {
        let (mut reveal, ctx) = (Reveal::default(), Context::default());
        let at = |x| vec![Event::PointerMoved(pos2(x, 10.0))];
        let press = |key| {
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]
        };
        assert!(!shown(&mut reveal, &ctx, 10.0, at(10.0)));
        assert!(!shown(&mut reveal, &ctx, 10.1, press(Key::Space)));
        assert!(shown(&mut reveal, &ctx, 11.0, at(20.0)));
        assert!(shown(&mut reveal, &ctx, 12.9, vec![]));
        assert!(!shown(&mut reveal, &ctx, 13.1, at(20.0)));
        assert!(shown(&mut reveal, &ctx, 14.0, press(Key::Tab)));
        assert!(!shown(&mut reveal, &ctx, 16.1, vec![]));
    }
}
