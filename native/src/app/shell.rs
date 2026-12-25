//! What surrounds every page: the header, the telemetry deck, the footer, and notices.

use super::*;

impl TorrentApp {
    pub(super) fn header(&mut self, ctx: &Context, snapshot: &Snapshot, p: Palette) {
        TopBottomPanel::top("header")
            .exact_height(66.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.bg))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().hline(
                    full.x_range(),
                    full.bottom() - 1.0,
                    Stroke::new(2.0_f32, p.line),
                );
                let side = gutter_width(full.width());
                let bar =
                    Rect::from_min_max(full.min + vec2(side, 0.0), full.max - vec2(side, 2.0));
                let mut ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(bar)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                ui.spacing_mut().item_spacing.x = 0.0;
                let wide = bar.width() >= 1060.0;
                let size = if wide {
                    vec2(289.0, 47.0)
                } else {
                    vec2(44.0, 44.0)
                };
                let (mark, brand) = ui.allocate_exact_size(size, Sense::hover());
                brand.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Image, true, "Pirate Signal Torrent")
                });
                if wide {
                    logo(ui.painter(), mark.min, mark.height());
                } else {
                    sticker_tile(ui.painter(), mark);
                }
                ui.add_space(22.0);
                if nav(&mut ui, "Library", self.view == "library", p.line, p) {
                    self.view = "library".into();
                }
                if nav(&mut ui, "Discover", self.view == "discover", MAGENTA, p) {
                    self.view = "discover".into();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if primary(ui, "Add torrent", Some(Glyph::Plus))
                        .on_hover_text(format!(
                            "Add a magnet link or torrent file · {}",
                            command_shortcut(ui.ctx(), Key::K)
                        ))
                        .clicked()
                    {
                        self.open_add();
                    }
                    if icon_button(ui, Glyph::Settings, "Preferences", p).clicked() {
                        self.settings_open = true;
                    }
                    let (glyph, tip) = if self.settings.light {
                        (Glyph::Sun, "Switch to dark theme")
                    } else {
                        (Glyph::Moon, "Switch to light theme")
                    };
                    if icon_button(ui, glyph, tip, p).clicked() {
                        self.settings.light = !self.settings.light;
                        self.persist_settings();
                    }
                    ui.add_space(2.0);
                    let clock = 128.0;
                    let room = ui.available_width() - 16.0;
                    let width = (room - clock).clamp(170.0, 260.0).min(room);
                    if self.view == "discover" {
                        self.search_field(ui, width, p);
                    } else {
                        self.library_filter(ui, width, p);
                    }
                    if ui.available_width() > clock {
                        on_air(ui, snapshot.ready, p);
                    }
                });
            });
    }

    fn library_filter(&mut self, ui: &mut Ui, width: f32, p: Palette) {
        let edit = TextEdit::singleline(&mut self.query)
            .id(Id::new("library-filter"))
            .hint_text(
                RichText::new(if width < 220.0 {
                    "Filter"
                } else {
                    "Filter library"
                })
                .color(p.faint),
            )
            .font(FontId::monospace(13.0));
        let response = field(ui, edit, Some(Glyph::Search), vec2(width, 38.0), p);
        let shortcut = command_shortcut(ui.ctx(), Key::F);
        if field_end(
            ui,
            response.rect,
            &shortcut,
            self.query.is_empty(),
            "Clear library filter",
            p,
        ) {
            self.query.clear();
            response.request_focus();
        }
    }

    fn search_field(&mut self, ui: &mut Ui, width: f32, p: Palette) {
        let edit = TextEdit::singleline(&mut self.search_query)
            .id(Id::new("discovery-search"))
            .hint_text(
                RichText::new(if width < 240.0 {
                    "Search"
                } else {
                    "Search the airwaves"
                })
                .color(p.faint),
            )
            .font(FontId::monospace(13.0));
        let response = field(ui, edit, Some(Glyph::Search), vec2(width, 38.0), p);
        if response.changed() {
            self.schedule_search();
        }
        let shortcut = command_shortcut(ui.ctx(), Key::F);
        if field_end(
            ui,
            response.rect,
            &shortcut,
            self.search_query.is_empty(),
            "Clear search",
            p,
        ) {
            self.search_query.clear();
            self.schedule_search();
            response.request_focus();
        }
    }

    /// Live totals that stay in view while the page scrolls.
    pub(super) fn deck(&self, ctx: &Context, s: &Snapshot, p: Palette) {
        TopBottomPanel::bottom("deck")
            .exact_height(34.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.bg))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                ui.painter()
                    .hline(r.x_range(), r.top() + 1.0, Stroke::new(2.0_f32, p.line));
                let side = gutter_width(r.width());
                let mut ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            r.min + vec2(side, 2.0),
                            r.max - vec2(side, 0.0),
                        ))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let color = p.tone(if s.ready { ACID } else { VOLT });
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                beacon(ui.painter(), dot.center(), color);
                small(
                    &mut ui,
                    if s.ready {
                        "Engine ready"
                    } else {
                        "Starting engine…"
                    },
                    p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    small(
                        ui,
                        format!("Ratio {}", ratio(s.uploaded(), s.downloaded())),
                        p,
                    );
                    for (glyph, tone, value, what) in [
                        (Glyph::Up, MAGENTA, s.up(), "Upload"),
                        (Glyph::Down, ACID, s.down(), "Download"),
                    ] {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(speed(value))
                                .font(mono_bold(11.5))
                                .color(p.text),
                        )
                        .on_hover_text(what);
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        icon(ui.painter(), r, glyph, p.tone(tone));
                    }
                });
            });
    }

    /// Two lines of display type, then the transfer totals.
    pub(super) fn hero(
        &self,
        ui: &mut Ui,
        (first, second): (&str, &str),
        note: &str,
        accent: Color32,
        s: &Snapshot,
        p: Palette,
    ) {
        gutter(ui, |ui| {
            let width = ui.available_width();
            let size = (width * 0.062).clamp(44.0, 76.0);
            ui.add_space(size * 0.55);
            let (r, response) = ui.allocate_exact_size(vec2(width, size * 1.68), Sense::hover());
            let heading = format!("{first} {second}");
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &heading));
            let mut job = text::LayoutJob::simple_singleline(
                first.to_uppercase(),
                display_font(size),
                p.text,
            );
            job.wrap = text::TextWrapping::truncate_at_width(width);
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            // Both lines hang from the tops of their capitals.
            let top = galley.rows.first().map_or(0.0, |row| {
                row.pos.y + row.glyphs.first().map_or(size, |g| g.pos.y) - size * CAP_HEIGHT
            });
            ui.painter()
                .galley(r.min - vec2(size * 0.04, top), galley, p.text);
            outlined(
                ui.painter(),
                r.min + vec2(-size * 0.02, size * 0.92),
                second,
                size,
                p.tone(accent),
            );
            ui.painter().text(
                r.right_bottom(),
                Align2::RIGHT_BOTTOM,
                note,
                FontId::monospace(13.0),
                p.muted,
            );
            ui.add_space(22.0);
            self.totals(ui, s, p);
            ui.add_space(26.0);
        });
    }

    fn totals(&self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let total = s.torrents.len();
        let share = if s.uploaded() == 0 {
            "No uploads yet"
        } else if s.uploaded() < s.downloaded() {
            "Building your ratio"
        } else {
            "Healthy sharing"
        };
        let cells = [
            (
                "Download",
                speed(s.down()),
                format!("{} received", bytes(s.downloaded() as f64)),
            ),
            (
                "Upload",
                speed(s.up()),
                format!("{} shared", bytes(s.uploaded() as f64)),
            ),
            (
                "Active swarm",
                s.active().to_string(),
                format!("{} idle · {total} total", total.saturating_sub(s.active())),
            ),
            (
                "Share ratio",
                ratio(s.uploaded(), s.downloaded()),
                share.to_owned(),
            ),
        ];
        let share_of = |part: f64, whole: f64| {
            if whole > 0.0 {
                (part / whole).min(1.0) as f32
            } else if part > 0.0 {
                1.0
            } else {
                0.0
            }
        };
        let columns = if ui.available_width() < 640.0 { 2 } else { 4 };
        facts(ui, cells.len(), columns, 92.0, p, |ui, i| {
            let area = ui.max_rect();
            let (label, value, note) = &cells[i];
            fact(ui, label, value, p);
            ui.add(Label::new(mono(note, 11.5, p.faint)).truncate());
            let base = Rect::from_min_max(
                pos2(area.left() - 12.0, area.bottom() + 3.0),
                pos2(area.right() + 12.0, area.bottom() + 9.0),
            );
            match i {
                0 | 1 => {
                    let rates: Vec<f64> = self
                        .history
                        .iter()
                        .map(|h| if i == 0 { h.0 } else { h.1 })
                        .collect();
                    // Recent rates rise beside the value, clear of the text.
                    let chart = Rect::from_min_max(
                        pos2(area.center().x + 14.0, area.top() + 2.0),
                        pos2(area.right(), area.top() + 40.0),
                    );
                    let tone = p.tone(if i == 0 { ACID } else { MAGENTA });
                    sparkline(ui.painter(), chart, &rates, HISTORY_LEN, tone);
                }
                _ => {
                    let (fraction, color) = if i == 2 {
                        (share_of(s.active() as f64, total as f64), COBALT)
                    } else {
                        (share_of(s.uploaded() as f64, s.downloaded() as f64), VOLT)
                    };
                    ui.painter().rect_filled(
                        Rect::from_min_size(base.min, vec2(base.width() * fraction, base.height())),
                        0,
                        color,
                    );
                }
            }
        });
    }

    pub(super) fn notice_card(&mut self, ctx: &Context, p: Palette) {
        let Some((text, error, started)) = self.notice.clone() else {
            return;
        };
        if started.elapsed() >= Duration::from_secs(if error { 14 } else { 4 }) {
            return;
        }
        let color = if error { ALARM } else { ACID };
        let lift = if self.monitor.is_some() {
            -200.0
        } else {
            -56.0
        };
        Area::new(Id::new("notice"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, lift))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(2.0_f32, p.line))
                    .shadow(hard_shadow(6, color))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.horizontal(|ui| {
                            icon_badge(
                                ui,
                                if error { Glyph::Warning } else { Glyph::Check },
                                color,
                                30.0,
                            );
                            ui.add(Label::new(RichText::new(text).size(13.5).color(p.text)).wrap());
                            if icon_button(ui, Glyph::Close, "Dismiss notification", p).clicked() {
                                self.notice = None;
                            }
                        });
                    });
            });
    }
}

/// The on-air light with the local time. It waits in volt until the engine runs.
fn on_air(ui: &mut Ui, ready: bool, p: Palette) {
    let color = p.tone(if ready { ALARM } else { VOLT });
    let time = chrono::Local::now().format("%H:%M").to_string();
    let mut job = text::LayoutJob::default();
    for (text, color) in [
        (if ready { "On air " } else { "Tuning " }, color),
        (&time, p.text),
    ] {
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: mono_bold(12.0),
                color,
                ..Default::default()
            },
        );
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (r, response) = ui.allocate_exact_size(galley.size() + vec2(32.0, 14.0), Sense::hover());
    ui.painter()
        .rect_stroke(r, 0, Stroke::new(2.0_f32, color), StrokeKind::Inside);
    beacon(ui.painter(), pos2(r.left() + 14.0, r.center().y), color);
    ui.painter()
        .galley(pos2(r.left() + 24.0, r.top() + 7.0), galley, color);
    let state = if ready {
        "Engine ready"
    } else {
        "Starting engine"
    };
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, format!("{state}, {time}")));
    response.on_hover_text(state);
}

/// The station's sign-off, pushed to the bottom of short pages.
pub(super) fn footer(ui: &mut Ui, page_bottom: f32, p: Palette) {
    let wide = ui.available_width() - 2.0 * gutter_width(ui.available_width());
    let size = wide * 0.103;
    let height = 14.0 + 30.0 + size * 0.75 + 62.0;
    let slack = page_bottom - ui.cursor().top() - height - 44.0;
    ui.add_space(44.0 + slack.max(0.0));
    let (bars, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    test_bars(ui.painter(), bars);
    ui.painter()
        .hline(bars.x_range(), bars.top(), Stroke::new(2.0_f32, p.line));
    gutter(ui, |ui| {
        ui.add_space(30.0);
        let (r, _) = ui.allocate_exact_size(vec2(wide, size * 0.75), Sense::hover());
        let mut job =
            text::LayoutJob::simple_singleline("PIRATE SIGNAL".into(), display_font(size), p.text);
        let natural = ui.fonts_mut(|f| f.layout_job(job.clone())).size().x;
        // Fit the page column exactly, whatever the font's rounding.
        job.sections[0].format.font_id.size = size * (wide / natural.max(1.0)).min(1.2);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let font = galley.job.sections[0].format.font_id.size;
        let top = galley.rows.first().map_or(0.0, |row| {
            row.pos.y + row.glyphs.first().map_or(font, |g| g.pos.y) - font * CAP_HEIGHT
        });
        ui.painter()
            .galley(r.min - vec2(font * 0.03, top), galley, p.text);
        ui.add_space(16.0);
        divider(ui, p);
        ui.add_space(12.0);
        muted(
            ui,
            "Torrent 2.1. Broadcasting without permission, by nobody, for nobody.",
            p,
        );
        ui.add_space(16.0);
    });
}
