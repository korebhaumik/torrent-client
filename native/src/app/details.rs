use super::TorrentApp;
use crate::search::source_name;
use crate::{design::*, engine::Command, model::*};
use eframe::egui::*;

impl TorrentApp {
    pub(super) fn drawer(&mut self, ctx: &Context, s: &Snapshot, p: Palette) {
        let torrent = self
            .selected
            .as_ref()
            .and_then(|hash| s.torrents.iter().find(|t| &t.hash == hash));
        let result = self.result_detail.clone();
        if torrent.is_none() && result.is_none() {
            return;
        }
        let width = 540.0_f32.min(ctx.content_rect().width() - 70.0);
        let modal = Modal::new(Id::new("details"))
            .backdrop_color(veil(p))
            .area(Modal::default_area(Id::new("details")).anchor(Align2::RIGHT_TOP, Vec2::ZERO))
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(2.0_f32, p.line))
                    .inner_margin(24),
            )
            .show(ctx, |ui| {
                ui.set_width(width - 52.0);
                ui.set_height(ctx.content_rect().height() - 52.0);
                let accent = torrent.map_or_else(
                    || {
                        result
                            .as_ref()
                            .map_or(MAGENTA, |r| super::discover::source_color(&r.source))
                    },
                    status_color,
                );
                ui.horizontal(|ui| {
                    if let Some(t) = torrent {
                        status_pill(ui, t.status(), accent, p);
                    } else if let Some(r) = &result {
                        badge(
                            ui,
                            source_name(&r.source),
                            if accent == PAPER { p.line } else { accent },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, Glyph::Close, "Close details", p).clicked() {
                            self.selected = None;
                            self.result_detail = None;
                        }
                    });
                });
                ui.add_space(6.0);
                let title = torrent
                    .as_ref()
                    .map(|t| t.name.as_str())
                    .or_else(|| result.as_ref().map(|r| r.name.as_str()))
                    .unwrap_or("");
                // Long titles step down, as they do on the site's detail pages.
                let size = match title.chars().count() {
                    0..=16 => 38.0,
                    17..=34 => 30.0,
                    _ => 22.0,
                };
                let mut title_job = text::LayoutJob::simple(
                    title.to_uppercase(),
                    display_font(size),
                    p.text,
                    ui.available_width(),
                );
                title_job.wrap.max_rows = 3;
                title_job.sections[0].format.line_height = Some(size * 1.02);
                let title_galley = ui.fonts_mut(|fonts| fonts.layout_job(title_job));
                let (title_rect, title_response) = ui.allocate_exact_size(
                    vec2(ui.available_width(), title_galley.size().y),
                    Sense::hover(),
                );
                ui.painter().galley(title_rect.min, title_galley, p.text);
                title_response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, title));
                ui.add_space(12.0);
                divider(ui, p);
                let body_height =
                    (ctx.content_rect().bottom() - ui.cursor().top() - 100.0).max(120.0);
                // A new drawer opens at its top, whatever was read before it.
                let shown = torrent
                    .map(|t| &t.hash)
                    .or(result.as_ref().map(|r| &r.hash));
                ScrollArea::vertical()
                    .id_salt(("drawer-scroll", shown))
                    .max_height(body_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(10.0);
                        if let Some(t) = torrent {
                            ui.horizontal(|ui| {
                                ui.label(
                                    display(format!("{:.0}%", t.progress() * 100.0), 34.0)
                                        .color(p.text),
                                );
                                small(ui, "completed", p);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    small(ui, format!("ETA {}", t.eta()), p);
                                });
                            });
                            let bar = if accent == PAPER { p.line } else { accent };
                            progress(ui, t.progress(), bar, 10.0, p);
                            ui.add_space(8.0);
                            let added = chrono::DateTime::from_timestamp_millis(t.added_at)
                                .map(|d| {
                                    d.with_timezone(&chrono::Local)
                                        .format("%d %b %Y, %H:%M")
                                        .to_string()
                                })
                                .unwrap_or_default();
                            let cells = [
                                ("Download", speed(t.down_speed)),
                                ("Upload", speed(t.up_speed)),
                                ("Total size", bytes(t.size as f64)),
                                ("Downloaded", bytes(t.downloaded as f64)),
                                ("Uploaded", bytes(t.uploaded as f64)),
                                ("Share ratio", ratio(t.uploaded, t.downloaded)),
                            ];
                            facts(ui, cells.len(), 3, 62.0, p, |ui, i| {
                                fact(ui, cells[i].0, &cells[i].1, p);
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Connected peers").size(13.0).color(p.muted),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    signal_meter(ui, t.peers as u64, "connected peers", p);
                                });
                            });
                            value_row(ui, "Added", &added, p);
                            if let Some(error) = &t.error {
                                ui.add_space(5.0);
                                alert(ui, error, Glyph::Warning, ALARM, p);
                            }
                            ui.add_space(10.0);
                            self.identifiers(ui, &t.hash, &t.magnet, p);
                            ui.add_space(10.0);
                            section(ui, &format!("Files · {}", t.files.len()), 18.0, p);
                            ui.add_space(4.0);
                            if t.files.is_empty() {
                                muted(
                                    ui,
                                    "Files will appear when torrent metadata is available.",
                                    p,
                                );
                            }
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (index, file) in t.files.iter().enumerate() {
                                self.file_row(ui, t, index, file, p);
                            }
                        } else if let Some(r) = &result {
                            let cells = [
                                ("Category", r.category.clone()),
                                ("Size", bytes(r.size as f64)),
                                ("Seeders", r.seeders.to_string()),
                                ("Leechers", r.leechers.to_string()),
                            ];
                            facts(ui, cells.len(), 2, 62.0, p, |ui, i| {
                                fact(ui, cells[i].0, &cells[i].1, p);
                            });
                            if !r.description.is_empty() {
                                ui.add_space(10.0);
                                section(ui, "About this torrent", 18.0, p);
                                ui.add_space(4.0);
                                ui.add(
                                    Label::new(
                                        RichText::new(&r.description).size(14.0).color(p.muted),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(10.0);
                            self.identifiers(ui, &r.hash, &r.magnet, p);
                            ui.add_space(6.0);
                            if !r.details_url.is_empty()
                                && ghost(ui, "View source page", Some(Glyph::External), p).clicked()
                                && (r.details_url.starts_with("https://")
                                    || r.details_url.starts_with("http://"))
                            {
                                let _ = open::that(&r.details_url);
                            }
                        }
                        ui.add_space(10.0);
                    });
                divider(ui, p);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if let Some(t) = torrent {
                        if action(
                            ui,
                            if t.error.is_some() {
                                "Retry"
                            } else if t.paused {
                                "Resume"
                            } else {
                                "Pause"
                            },
                            Some(if t.paused || t.error.is_some() {
                                Glyph::Play
                            } else {
                                Glyph::Pause
                            }),
                            ButtonKind::Primary,
                            p,
                        )
                        .clicked()
                        {
                            self.toggle(t);
                        }
                        if secondary(ui, "Open folder", Some(Glyph::Folder), p).clicked() {
                            self.open_path(&t.output);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, Glyph::Trash, "Remove torrent", p).clicked() {
                                self.deleting = Some(t.clone());
                                self.delete_files = false;
                            }
                        });
                    } else if let Some(r) = &result {
                        let torrent = s
                            .torrents
                            .iter()
                            .find(|t| t.hash.eq_ignore_ascii_case(&r.hash));
                        self.stream_result(ui, r, torrent, p);
                        let existing = torrent.is_some();
                        if action_sized(
                            ui,
                            if existing {
                                "View in library"
                            } else {
                                "Add torrent"
                            },
                            Some(if existing {
                                Glyph::Library
                            } else {
                                Glyph::Plus
                            }),
                            ButtonKind::Primary,
                            p,
                            Some(ui.available_width()),
                            42.0,
                        )
                        .clicked()
                        {
                            if existing {
                                self.selected = Some(r.hash.clone());
                                self.result_detail = None;
                                self.view = "library".into();
                                self.filter = "all".into();
                            } else {
                                self.engine.send(Command::AddMagnet(r.magnet.clone()));
                            }
                        }
                    }
                });
            });
        crt_on(ctx, "details", modal.response.rect, p);
        if modal.should_close() {
            self.selected = None;
            self.result_detail = None;
        }
    }

    /// One line of the file list, laid out like the site's episode list.
    fn file_row(&mut self, ui: &mut Ui, t: &Torrent, index: usize, file: &TorrentFile, p: Palette) {
        card(p).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(38.0, 30.0),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.set_width(38.0);
                        ui.label(display((index + 1).to_string(), 21.0).color(p.text));
                    },
                );
                ui.vertical(|ui| {
                    clipped_text(ui, &file.name, bold(14.0), p.text, 2, 36.0);
                    small(
                        ui,
                        format!(
                            "{} · {} downloaded",
                            bytes(file.size as f64),
                            bytes(file.completed as f64)
                        ),
                        p,
                    );
                    let fraction = if file.size == 0 {
                        0.0
                    } else {
                        file.completed as f32 / file.size as f32
                    };
                    progress(ui, fraction, ACID, 6.0, p);
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        if file.is_video() {
                            let ready = !t.paused && !t.checking && t.error.is_none();
                            let stream = ui.add_enabled_ui(ready, |ui| {
                                compact(ui, "Stream", Some(Glyph::Play), p).clicked()
                            });
                            if stream.inner {
                                self.play_file(&t.hash, index);
                            }
                        }
                        ui.add_enabled_ui(file.path.exists(), |ui| {
                            if ghost(ui, "Open file", None, p).clicked() {
                                self.open_path(&file.path);
                            }
                        });
                        if ghost(ui, crate::platform::REVEAL_LABEL, None, p).clicked()
                            && let Err(e) = crate::platform::reveal_file(&file.path)
                        {
                            self.notice(
                                format!("Cannot reveal {}: {e}", file.path.display()),
                                true,
                            );
                        }
                    });
                });
            });
        });
    }

    fn identifiers(&mut self, ui: &mut Ui, hash: &str, magnet: &str, p: Palette) {
        section(ui, "Identifiers", 18.0, p);
        ui.add_space(4.0);
        for (label, text) in [("Infohash", hash), ("Magnet link", magnet)] {
            card(p)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    small(ui, label, p);
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - ICON_BUTTON - 14.0).max(50.0);
                        ui.allocate_ui_with_layout(
                            vec2(width, 32.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_min_size(vec2(width, 32.0));
                                ui.add(
                                    Label::new(mono(text, 12.0, p.text))
                                        .halign(Align::Min)
                                        .truncate(),
                                )
                                .on_hover_text(text);
                            },
                        );
                        if icon_button(
                            ui,
                            Glyph::Copy,
                            &format!("Copy {}", label.to_lowercase()),
                            p,
                        )
                        .clicked()
                        {
                            ui.ctx().copy_text(text.into());
                            self.notice(format!("{label} copied to clipboard"), false);
                        }
                    });
                });
        }
    }
}
