use super::*;
use tokio::sync::watch;

impl TorrentFile {
    pub(super) fn is_video(&self) -> bool {
        self.size > 0 && crate::streaming::video_type(&self.path).is_some()
    }
}

impl TorrentApp {
    pub(super) fn stream_result(
        &mut self,
        ui: &mut Ui,
        result: &SearchResult,
        existing: Option<&Torrent>,
        p: Palette,
    ) {
        if matches!(result.category.as_str(), "Audio" | "Applications" | "Games") {
            return;
        }
        if compact(ui, "Stream", Some(Glyph::Play), p)
            .on_hover_text("Download and play a video in Torrent Desktop")
            .clicked()
        {
            self.result_detail = None;
            if let Some(t) = existing {
                if t.paused || t.error.is_some() {
                    self.selected = Some(t.hash.clone());
                    self.notice("Resume or retry this torrent before streaming.", true);
                    return;
                }
            } else {
                self.engine.send(Command::AddMagnet(result.magnet.clone()));
            }
            self.playback = Some((result.hash.to_ascii_lowercase(), Instant::now()));
        }
    }

    pub(super) fn play_file(&mut self, hash: &str, index: usize) {
        let (tx, rx) = watch::channel(StreamStatus::Preparing);
        let (endpoint, ready) = tokio::sync::oneshot::channel();
        self.engine
            .send(Command::Stream(hash.to_owned(), index, tx, endpoint));
        self.playback = None;
        self.selected = None;
        self.monitor = Some(monitor::Monitor::new(hash, index, rx, ready));
    }

    pub(super) fn playback_modal(&mut self, ctx: &Context, snapshot: &Snapshot, p: Palette) {
        let Some((hash, since)) = self.playback.as_ref() else {
            return;
        };
        let mut close = false;
        let mut selected = None;
        let modal = Modal::new(Id::new("play-video"))
            .backdrop_color(veil(p))
            .frame(modal_frame(p))
            .show(ctx, |ui| {
                ui.set_width(490.0_f32.min(ctx.content_rect().width() - 80.0));
                close = dialog_header(
                    ui,
                    "Stream video",
                    "Closing this dialog keeps the download running.",
                    Glyph::Play,
                    ACID,
                    p,
                    true,
                );
                ui.add_space(12.0);
                let Some(t) = snapshot.torrents.iter().find(|t| &t.hash == hash) else {
                    close |= since.elapsed() > Duration::from_secs(5);
                    tuning(ui, "Adding torrent…", p);
                    return;
                };
                if let Some(error) = &t.error {
                    alert(ui, error, Glyph::Warning, ALARM, p);
                } else if t.paused {
                    muted(ui, "Resume this torrent to stream video.", p);
                } else if t.files.is_empty() || t.checking {
                    tuning(
                        ui,
                        if t.checking {
                            "Checking downloaded pieces…"
                        } else {
                            "Waiting for file details from peers…"
                        },
                        p,
                    );
                } else {
                    let mut videos = t.files.iter().enumerate().filter(|(_, f)| f.is_video());
                    let Some((first, _)) = videos.next() else {
                        muted(ui, "This torrent has no supported video files.", p);
                        return;
                    };
                    if videos.next().is_none() {
                        selected = Some((hash.clone(), first));
                        return;
                    }
                    section(ui, "Choose a video", 16.0, p);
                    ui.add_space(6.0);
                    ScrollArea::vertical()
                        .max_height(ctx.content_rect().height() * 0.55)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (i, f) in t.files.iter().enumerate().filter(|(_, f)| f.is_video()) {
                                card(p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if compact(ui, "Play", Some(Glyph::Play), p).clicked() {
                                            selected = Some((hash.clone(), i));
                                        }
                                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            ui.add(
                                                Label::new(
                                                    RichText::new(&f.name)
                                                        .font(bold(14.0))
                                                        .color(p.text),
                                                )
                                                .wrap(),
                                            );
                                            small(ui, bytes(f.size as f64), p);
                                        });
                                    });
                                });
                            }
                        });
                }
            });
        crt_on(ctx, "play-video", modal.response.rect, p);
        if close || modal.should_close() {
            self.playback = None;
        } else if let Some((hash, index)) = selected {
            self.play_file(&hash, index);
        }
    }
}

/// Snow stands in for the picture until peers answer.
fn tuning(ui: &mut Ui, text: &str, p: Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    ui.painter().rect_filled(r, 0, p.panel2);
    snow(ui.painter(), r, 0.6, p);
    scanlines(ui.painter(), r);
    ui.painter()
        .rect_stroke(r, 0, Stroke::new(2.0_f32, p.rule), StrokeKind::Inside);
    ui.add_space(4.0);
    muted(ui, text, p);
}
