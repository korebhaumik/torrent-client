use super::*;
use tokio::sync::watch;

pub(super) enum Playback {
    Resolving(String, Instant),
    Buffering(watch::Receiver<f32>),
}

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
        if ghost(ui, "Stream", None, p)
            .on_hover_text("Download and play a video in IINA or VLC")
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
            self.playback = Some(Playback::Resolving(
                result.hash.to_ascii_lowercase(),
                Instant::now(),
            ));
        }
    }

    pub(super) fn play_file(&mut self, hash: &str, index: usize) {
        let (tx, rx) = watch::channel(0.0);
        self.engine
            .send(Command::Stream(hash.to_owned(), index, tx));
        self.playback = Some(Playback::Buffering(rx));
    }

    pub(super) fn playback_modal(&mut self, ctx: &Context, snapshot: &Snapshot, p: Palette) {
        let Some(state) = self.playback.as_ref() else {
            return;
        };
        let mut close = false;
        let mut selected = None;
        let modal = Modal::new(Id::new("play-video"))
            .frame(modal_frame(p))
            .show(ctx, |ui| {
                ui.set_width(490.0_f32.min(ctx.content_rect().width() - 80.0));
                close = dialog_header(
                    ui,
                    "Stream video",
                    "Closing this dialog keeps the download running.",
                    Glyph::Play,
                    BLUE,
                    p,
                    true,
                );
                ui.add_space(12.0);
                match state {
                    Playback::Buffering(rx) => {
                        close |= rx.has_changed().is_err();
                        let fraction = *rx.borrow();
                        muted(
                            ui,
                            format!("Buffering for playback · {:.0}%", fraction * 100.0),
                            p,
                        );
                        progress(ui, fraction, BLUE, 6.0, p);
                    }
                    Playback::Resolving(hash, since) => {
                        let Some(t) = snapshot.torrents.iter().find(|t| &t.hash == hash) else {
                            close |= since.elapsed() > Duration::from_secs(5);
                            muted(ui, "Adding torrent…", p);
                            return;
                        };
                        if let Some(error) = &t.error {
                            ui.colored_label(p.ink(RED), error);
                        } else if t.paused {
                            muted(ui, "Resume this torrent to stream video.", p);
                        } else if t.files.is_empty() || t.checking {
                            muted(
                                ui,
                                if t.checking {
                                    "Checking downloaded pieces…"
                                } else {
                                    "Waiting for file details from peers…"
                                },
                                p,
                            );
                        } else {
                            let mut videos =
                                t.files.iter().enumerate().filter(|(_, f)| f.is_video());
                            let Some((first, _)) = videos.next() else {
                                muted(ui, "This torrent has no supported video files.", p);
                                return;
                            };
                            if videos.next().is_none() {
                                selected = Some((hash.clone(), first));
                                return;
                            }
                            eyebrow(ui, "Choose a video", p);
                            ScrollArea::vertical()
                                .max_height(ctx.content_rect().height() * 0.55)
                                .show(ui, |ui| {
                                    for (i, f) in
                                        t.files.iter().enumerate().filter(|(_, f)| f.is_video())
                                    {
                                        inset(p).show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                Label::new(RichText::new(&f.name).color(p.text))
                                                    .wrap(),
                                            );
                                            ui.horizontal(|ui| {
                                                if secondary(ui, "Play", Some(Glyph::Play), p)
                                                    .clicked()
                                                {
                                                    selected = Some((hash.clone(), i));
                                                }
                                                muted(ui, bytes(f.size as f64), p);
                                            });
                                        });
                                    }
                                });
                        }
                    }
                }
            });
        if close || modal.should_close() {
            self.playback = None;
        } else if let Some((hash, index)) = selected {
            self.play_file(&hash, index);
        }
    }
}
