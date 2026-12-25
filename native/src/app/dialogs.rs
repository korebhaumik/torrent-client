use super::TorrentApp;
use crate::{design::*, engine::Command, model::*};
use eframe::egui::*;

impl TorrentApp {
    pub(super) fn add_modal(&mut self, ctx: &Context, p: Palette) {
        let mut submit = false;
        let modal = Modal::new(Id::new("add"))
            .backdrop_color(veil(p))
            .frame(modal_frame(p))
            .show(ctx, |ui| {
                ui.set_width(480.0_f32.min(ctx.content_rect().width() - 80.0));
                if dialog_header(
                    ui,
                    "Add a torrent",
                    "Start with a magnet link or a torrent file.",
                    Glyph::Magnet,
                    ACID,
                    p,
                    !self.adding,
                ) {
                    self.add_open = false;
                }
                ui.add_space(12.0);
                ui.add_enabled_ui(!self.adding, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let width = ui.available_width() / 2.0;
                    ui.horizontal(|ui| {
                        if segment(
                            ui,
                            "Magnet link",
                            !self.file_tab,
                            Some(Glyph::Magnet),
                            p,
                            width,
                        ) {
                            self.file_tab = false;
                            self.add_error = None;
                            self.add_focus = true;
                        }
                        if segment(
                            ui,
                            "Torrent file",
                            self.file_tab,
                            Some(Glyph::File),
                            p,
                            width,
                        ) {
                            self.file_tab = true;
                            self.add_error = None;
                        }
                    });
                });
                ui.add_space(12.0);
                ui.add_enabled_ui(!self.adding, |ui| {
                    if self.file_tab {
                        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
                        let (zone, response) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::click());
                        response.widget_info(|| {
                            WidgetInfo::labeled(WidgetType::Button, true, "Choose a torrent file")
                        });
                        let active = hovering || response.hovered();
                        ui.painter()
                            .rect_filled(zone, 0, if active { p.raised } else { p.panel });
                        dashed_outline(
                            ui.painter(),
                            zone.shrink(1.0),
                            Stroke::new(
                                2.0_f32,
                                if active || response.has_focus() {
                                    p.tone(VOLT)
                                } else {
                                    p.edge
                                },
                            ),
                        );
                        let badge = Rect::from_center_size(
                            zone.center() - vec2(0.0, 35.0),
                            vec2(36.0, 36.0),
                        );
                        ui.painter().rect_filled(badge, 0, ACID);
                        icon(
                            ui.painter(),
                            badge.shrink(9.0),
                            if self.selected_file.is_some() {
                                Glyph::File
                            } else {
                                Glyph::Up
                            },
                            INK,
                        );
                        let name = self
                            .selected_file
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "Drop your .torrent file here".into());
                        let name = ui.painter().layout(
                            name,
                            bold(14.0),
                            p.text,
                            zone.width() - 32.0,
                        );
                        ui.painter().galley(
                            pos2(zone.center().x - name.size().x / 2.0, zone.center().y - 7.0),
                            name,
                            p.text,
                        );
                        let hint = self
                            .selected_file
                            .as_ref()
                            .and_then(|path| std::fs::metadata(path).ok())
                            .map(|m| format!("{} · Ready to add", bytes(m.len() as f64)))
                            .unwrap_or_else(|| "or click to browse · Up to 10 MB".into());
                        ui.painter().text(
                            zone.center() + vec2(0.0, 30.0),
                            Align2::CENTER_CENTER,
                            hint,
                            FontId::monospace(11.5),
                            p.muted,
                        );
                        if response.clicked() {
                            self.choose_torrent_file();
                        }
                        if self.selected_file.is_some() {
                            ui.horizontal(|ui| {
                                if ghost(ui, "Choose another file", Some(Glyph::Folder), p)
                                    .clicked()
                                {
                                    self.choose_torrent_file();
                                }
                                if ghost(ui, "Clear", Some(Glyph::Close), p).clicked() {
                                    self.selected_file = None;
                                    self.add_error = None;
                                }
                            });
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Magnet link or infohash").font(bold(13.5)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ghost(ui, "Paste", Some(Glyph::Clipboard), p).clicked() {
                                    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                                        Ok(text) => {
                                            self.magnet_input = text.trim().into();
                                            self.add_error = None;
                                        }
                                        Err(_) => {
                                            self.add_error = Some(format!(
                                                "Clipboard unavailable. Paste into the field with {}.",
                                                command_shortcut(ui.ctx(), Key::V)
                                            ));
                                        }
                                    }
                                }
                            });
                        });
                        let edit = TextEdit::multiline(&mut self.magnet_input)
                            .id(Id::new("magnet-input"))
                            .font(FontId::monospace(12.5))
                            .hint_text(RichText::new("magnet:?xt=urn:btih:…").color(p.faint));
                        let size = vec2(ui.available_width(), 104.0);
                        let field = field(ui, edit, None, size, p);
                        if self.add_focus {
                            field.request_focus();
                            self.add_focus = false;
                        }
                        if field.changed() {
                            self.add_error = None;
                        }
                        ui.add_space(4.0);
                        muted(
                            ui,
                            "Paste a magnet URI or a 40-character BitTorrent infohash.",
                            p,
                        );
                    }
                });
                if let Some(error) = &self.add_error {
                    ui.add_space(4.0);
                    alert(ui, error, Glyph::Warning, ALARM, p);
                }
                ui.add_space(18.0);
                let valid = if self.file_tab {
                    self.selected_file.is_some()
                } else {
                    !self.magnet_input.trim().is_empty()
                };
                ui.horizontal(|ui| {
                    if self.adding {
                        let (r, _) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::hover());
                        snow(ui.painter(), r, 0.8, p);
                        muted(ui, "Adding torrent…", p);
                    } else {
                        // The monospace face carries the ↵ glyph on macOS.
                        ui.label(mono(
                            format!("{} to add", command_shortcut(ui.ctx(), Key::Enter)),
                            11.5,
                            p.faint,
                        ));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(valid && !self.adding, |ui| {
                            if primary(
                                ui,
                                if self.adding { "Adding…" } else { "Add torrent" },
                                (!self.adding).then_some(Glyph::Plus),
                            )
                            .clicked()
                            {
                                submit = true;
                            }
                        });
                        ui.add_enabled_ui(!self.adding, |ui| {
                            if secondary(ui, "Cancel", None, p).clicked() {
                                self.add_open = false;
                            }
                        });
                    });
                });
                if valid
                    && !self.adding
                    && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
                {
                    submit = true;
                }
            });
        crt_on(ctx, "add", modal.response.rect, p);
        if submit {
            if self.file_tab {
                if let Some(path) = &self.selected_file {
                    self.engine.send(Command::AddFile(path.clone()));
                    self.adding = true;
                    self.add_error = None;
                }
            } else {
                match crate::engine::parse_magnet(&self.magnet_input) {
                    Ok(_) => {
                        self.engine
                            .send(Command::AddMagnet(self.magnet_input.trim().into()));
                        self.adding = true;
                        self.add_error = None;
                    }
                    Err(_) => {
                        self.add_error = Some(
                            "Enter a valid magnet link or a 40-character hexadecimal infohash."
                                .into(),
                        )
                    }
                }
            }
        }
        if modal.should_close() && !self.adding {
            self.add_open = false;
            self.add_error = None;
        }
    }
    pub(super) fn choose_torrent_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Torrent", &["torrent"])
            .pick_file()
        {
            self.selected_file = Some(path);
            self.add_error = None;
        }
    }

    pub(super) fn delete_modal(&mut self, ctx: &Context, p: Palette) {
        let Some(t) = self.deleting.clone() else {
            return;
        };
        let modal = Modal::new(Id::new("delete"))
            .backdrop_color(veil(p))
            .frame(modal_frame(p))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if dialog_header(
                    ui,
                    "Remove this torrent?",
                    "Choose what happens to its downloaded files.",
                    Glyph::Trash,
                    ALARM,
                    p,
                    true,
                ) {
                    self.deleting = None;
                }
                ui.add_space(14.0);
                card(p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    clipped_text(ui, &t.name, bold(14.5), p.text, 2, 38.0);
                    small(
                        ui,
                        format!(
                            "{}  ·  {} {}",
                            bytes(t.size as f64),
                            t.files.len(),
                            if t.files.len() == 1 { "file" } else { "files" }
                        ),
                        p,
                    );
                });
                ui.add_space(8.0);
                card(p)
                    .stroke(Stroke::new(
                        2.0_f32,
                        if self.delete_files { ALARM } else { p.rule },
                    ))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.checkbox(
                            &mut self.delete_files,
                            RichText::new("Also delete downloaded files").font(bold(13.5)),
                        );
                        ui.add_space(2.0);
                        muted(
                            ui,
                            if self.delete_files {
                                "Files will be permanently deleted from disk."
                            } else {
                                if cfg!(target_os = "macos") {
                                    "Your downloaded files will stay on this Mac."
                                } else {
                                    "Your downloaded files will stay on this computer."
                                }
                            },
                            p,
                        );
                    });
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action(
                            ui,
                            if self.delete_files {
                                "Remove & delete files"
                            } else {
                                "Remove torrent"
                            },
                            Some(Glyph::Trash),
                            ButtonKind::Danger,
                            p,
                        )
                        .clicked()
                        {
                            self.engine
                                .send(Command::Remove(t.hash.clone(), self.delete_files));
                            self.deleting = None;
                            self.selected = None;
                        }
                        if secondary(ui, "Cancel", None, p).clicked() {
                            self.deleting = None;
                        }
                    });
                });
            });
        crt_on(ctx, "delete", modal.response.rect, p);
        if modal.should_close() {
            self.deleting = None;
        }
    }

    pub(super) fn preferences(&mut self, ctx: &Context, p: Palette) {
        let modal = Modal::new(Id::new("preferences"))
            .backdrop_color(veil(p))
            .frame(modal_frame(p))
            .show(ctx, |ui| {
                ui.set_width(500.0);
                if dialog_header(
                    ui,
                    "Preferences",
                    if cfg!(target_os = "macos") {
                        "Make Torrent feel at home on your Mac."
                    } else {
                        "Make Torrent feel at home on your PC."
                    },
                    Glyph::Settings,
                    VOLT,
                    p,
                    true,
                ) {
                    self.settings_open = false;
                }
                ScrollArea::vertical()
                    .id_salt("preferences-scroll")
                    .max_height((ctx.content_rect().height() - 216.0).max(240.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add_space(12.0);
                        section(ui, "Appearance", 16.0, p);
                        ui.add_space(4.0);
                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let width = ui.available_width() / 2.0;
                            ui.horizontal(|ui| {
                                let light = self.settings.light;
                                if segment(ui, "Dark", !light, Some(Glyph::Moon), p, width) {
                                    self.settings.light = false;
                                    self.persist_settings();
                                }
                                if segment(ui, "Light", light, Some(Glyph::Sun), p, width) {
                                    self.settings.light = true;
                                    self.persist_settings();
                                }
                            });
                        });
                        ui.add_space(20.0);
                        section(ui, "Download location", 16.0, p);
                        muted(ui, "Choose where new torrents save their files.", p);
                        card(p)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let button = button_width(
                                        ui,
                                        "Choose…",
                                        Some(Glyph::Folder),
                                        ButtonKind::Compact,
                                    );
                                    let width = (ui.available_width() - button - 14.0).max(120.0);
                                    ui.add_sized(
                                        [width, 34.0],
                                        Label::new(mono(
                                            self.settings.download_dir.display().to_string(),
                                            12.0,
                                            p.text,
                                        ))
                                        .truncate(),
                                    )
                                    .on_hover_text(
                                        self.settings.download_dir.display().to_string(),
                                    );
                                    if compact(ui, "Choose…", Some(Glyph::Folder), p).clicked()
                                        && let Some(path) = rfd::FileDialog::new()
                                            .set_directory(&self.settings.download_dir)
                                            .pick_folder()
                                    {
                                        self.engine.send(Command::SetFolder(path.clone()));
                                        self.settings.download_dir = path;
                                        self.persist_settings();
                                    }
                                });
                            });
                        muted(
                            ui,
                            "Existing torrents keep their current download location.",
                            p,
                        );
                        ui.add_space(20.0);
                        section(ui, "Bring your library along", 16.0, p);
                        muted(
                            ui,
                            "Import saved magnets from your previous WebTorrent session.",
                            p,
                        );
                        ui.add_space(4.0);
                        if compact(ui, "Import session…", Some(Glyph::Library), p).clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_title("Choose the old downloads/.state.json")
                                .add_filter("Session JSON", &["json"])
                                .pick_file()
                        {
                            self.engine.send(Command::Import(path));
                        }
                        ui.add_space(8.0);
                        CollapsingHeader::new(
                            RichText::new("Storage & shortcuts")
                                .font(mono_bold(12.0))
                                .color(p.text),
                        )
                        .show(ui, |ui| {
                            small(ui, self.paths.data.display().to_string(), p);
                            muted(
                                ui,
                                format!(
                                    "{}  Add torrent     {}  Open file     {}  Search",
                                    command_shortcut(ui.ctx(), Key::K),
                                    command_shortcut(ui.ctx(), Key::O),
                                    command_shortcut(ui.ctx(), Key::F)
                                ),
                                p,
                            );
                        });
                    });
                ui.add_space(14.0);
                divider(ui, p);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    sticker_tile(ui.painter(), r);
                    small(ui, "Pirate Signal · Torrent 2.1", p);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary(ui, "Done", None).clicked() {
                            self.settings_open = false;
                        }
                    });
                });
            });
        crt_on(ctx, "preferences", modal.response.rect, p);
        if modal.should_close() {
            self.settings_open = false;
        }
    }
}
