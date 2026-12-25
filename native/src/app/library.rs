//! The library page: the tuning dial over the filters, and a shelf of tapes.

use super::*;

/// Width of a card's coloured spine.
const SPINE: f32 = 46.0;

/// Filter id, dial label, heading, and channel number.
const STATIONS: [(&str, &str, &str, &str); 4] = [
    ("all", "All torrents", "All", "01"),
    ("downloading", "Downloading", "Downloading", "02"),
    ("seeding", "Seeding", "Seeding", "03"),
    ("paused", "Paused", "Paused", "04"),
];

impl TorrentApp {
    pub(super) fn library(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let active = STATIONS
            .iter()
            .position(|(id, ..)| *id == self.filter)
            .unwrap_or(0);
        let (_, _, title, number) = STATIONS[active];
        let accent = [ACID, ACID, MAGENTA, VOLT][active];
        let total = s.torrents.len();
        let note = format!(
            "{total} {} · {} active",
            if total == 1 { "torrent" } else { "torrents" },
            s.active()
        );
        self.hero(ui, (title, "torrents"), &note, accent, s, p);
        let stations = STATIONS.map(|(id, label, ..)| {
            let count = s.torrents.iter().filter(|t| t.matches(id, "")).count();
            (label, count)
        });
        if let Some(tuned) = dial(ui, &stations, active) {
            self.filter = STATIONS[tuned].0.into();
        }
        ui.add_space(34.0);
        gutter(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let rows: Vec<_> = s
                .torrents
                .iter()
                .filter(|t| t.matches(&self.filter, &self.query))
                .collect();
            if rows.is_empty() {
                self.library_empty(ui, s, p);
                return;
            }
            ui.horizontal(|ui| {
                let shown = if rows.len() == 1 { "tape" } else { "tapes" };
                channel(
                    ui,
                    number,
                    "On the shelf",
                    &format!("{} {shown}, smuggled and accounted for.", rows.len()),
                    accent,
                    p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if (self.filter != "all" || !self.query.is_empty())
                        && ghost(ui, "Reset filters", None, p).clicked()
                    {
                        self.reset_filters();
                    }
                });
            });
            ui.add_space(14.0);
            let cols = ((ui.available_width() + 16.0) / 372.0)
                .floor()
                .clamp(1.0, 4.0) as usize;
            ui.spacing_mut().item_spacing.x = 18.0;
            for chunk in rows.chunks(cols) {
                ui.columns(cols, |columns| {
                    for (ui, t) in columns.iter_mut().zip(chunk) {
                        self.torrent_card(ui, t, p);
                    }
                });
                ui.add_space(10.0);
            }
        });
    }

    fn reset_filters(&mut self) {
        self.filter = "all".into();
        self.query.clear();
    }

    fn library_empty(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let empty = s.torrents.is_empty();
        let hint = format!(
            "Press {} to add a torrent or {} to choose a file.",
            command_shortcut(ui.ctx(), Key::K),
            command_shortcut(ui.ctx(), Key::O)
        );
        let (title, body) = if !s.ready {
            ("Warming up the set", "The engine is starting.".to_owned())
        } else if empty {
            (
                "Nothing on the air yet",
                format!("Add a magnet link or a .torrent file to get started. {hint}"),
            )
        } else {
            (
                "Dead air",
                "No matching torrents. Try another name or reset the filters.".to_owned(),
            )
        };
        test_card(ui, title, &body, !s.ready, p, |ui| {
            if empty {
                if primary(ui, "Add torrent", Some(Glyph::Plus)).clicked() {
                    self.open_add();
                }
                if secondary(ui, "Explore torrents", Some(Glyph::Compass), p).clicked() {
                    self.view = "discover".into();
                }
            } else if primary(ui, "Reset filters", None).clicked() {
                self.reset_filters();
            }
        });
    }

    fn torrent_card(&mut self, ui: &mut Ui, t: &Torrent, p: Palette) {
        let selected = self.selected.as_deref() == Some(&t.hash);
        let accent = status_color(t);
        let shown = card(p)
            .inner_margin(Margin {
                left: SPINE as i8 + 14,
                right: 12,
                top: 12,
                bottom: 11,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
                let name = clipped_text(ui, &t.name, bold(15.5), p.text, 2, 40.0);
                let open = ui
                    .interact(name.rect, Id::new(("select", &t.hash)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                open.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        true,
                        format!("Show details of {}", t.name),
                    )
                });
                if open.clicked() {
                    self.selected = Some(t.hash.clone());
                }
                ui.horizontal(|ui| {
                    small(
                        ui,
                        if t.size == 0 {
                            "Fetching metadata…".to_owned()
                        } else {
                            format!(
                                "{} of {}",
                                bytes(t.downloaded.min(t.size) as f64),
                                bytes(t.size as f64)
                            )
                        },
                        p,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (text, color) = if t.error.is_some() {
                            ("Needs attention".into(), p.tone(ALARM))
                        } else if t.done {
                            ("Complete".into(), p.muted)
                        } else if t.paused {
                            ("Paused".into(), p.muted)
                        } else {
                            (format!("{} left", t.eta()), p.muted)
                        };
                        ui.label(mono(text, 11.5, color));
                    });
                });
                progress(ui, t.progress(), accent_on(accent, p), 6.0, p);
                ui.horizontal(|ui| {
                    ui.set_min_height(22.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (glyph, tone, value, tip) in [
                        (Glyph::Down, ACID, t.down_speed, "Download speed"),
                        (Glyph::Up, MAGENTA, t.up_speed, "Upload speed"),
                    ] {
                        let (r, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
                        icon(ui.painter(), r, glyph, p.tone(tone));
                        ui.label(mono(speed(value), 11.5, p.text))
                            .on_hover_text(tip);
                        ui.add_space(6.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        signal_meter(ui, t.peers as u64, "connected peers", p);
                    });
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    let (label, glyph) = toggle_label(t);
                    if compact(ui, label, Some(glyph), p).clicked() {
                        self.toggle(t);
                    }
                    if icon_button(ui, Glyph::Folder, "Open download folder", p).clicked() {
                        self.open_path(&t.output);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, Glyph::Trash, "Remove torrent", p).clicked() {
                            self.deleting = Some(t.clone());
                            self.delete_files = false;
                        }
                        if ghost(ui, "Details", None, p).clicked() {
                            self.selected = Some(t.hash.clone());
                        }
                    });
                });
            });
        let r = shown.response.rect;
        // The frame lights up in its channel colour. The card itself never moves.
        if selected || ui.rect_contains_pointer(r) {
            ui.painter().rect_stroke(
                r,
                0,
                Stroke::new(3.0_f32, accent_on(accent, p)),
                StrokeKind::Middle,
            );
        }
        spine(ui, r, t, accent, p);
    }
}

/// Paper tapes need an inked fill to show up on the light theme.
fn accent_on(accent: Color32, p: Palette) -> Color32 {
    if accent == PAPER { p.line } else { accent }
}

pub(super) fn toggle_label(t: &Torrent) -> (&'static str, Glyph) {
    if t.error.is_some() {
        ("Retry", Glyph::Refresh)
    } else if t.paused {
        ("Resume", Glyph::Play)
    } else {
        ("Pause", Glyph::Pause)
    }
}

/// A VHS spine: the status printed up the side, progress at the foot.
fn spine(ui: &Ui, card: Rect, t: &Torrent, accent: Color32, p: Palette) {
    let fill = if t.paused { p.raised } else { accent };
    let ink = if t.paused { p.text } else { on(fill) };
    let r = Rect::from_min_size(
        card.min + Vec2::splat(2.0),
        vec2(SPINE, card.height() - 4.0),
    );
    let response = ui.interact(r, Id::new(("status", &t.hash)), Sense::hover());
    let label = format!("{}, {:.0}% complete", t.status(), t.progress() * 100.0);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0, fill);
    for y in [10.0, 15.0] {
        painter.hline(r.x_range(), r.top() + y, Stroke::new(2.0_f32, ink));
    }
    let status = painter.layout_no_wrap(t.status().to_uppercase(), display_font(14.5), ink);
    let (w, h) = (status.size().x, status.size().y);
    let middle = (r.top() + 18.0 + r.bottom() - 26.0) / 2.0;
    painter.add(
        epaint::TextShape::new(pos2(r.center().x - h / 2.0, middle + w / 2.0), status, ink)
            .with_angle(-std::f32::consts::FRAC_PI_2),
    );
    painter.text(
        pos2(r.center().x, r.bottom() - 14.0),
        Align2::CENTER_CENTER,
        format!("{:.0}%", t.progress() * 100.0),
        mono_bold(11.5),
        ink,
    );
}
