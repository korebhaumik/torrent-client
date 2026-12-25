//! The discovery page: public indexes as channels and results as labelled tapes.

use super::*;
use crate::search::source_name;

const SOURCES: [&str; 5] = ["all", "piratebay", "yts", "tv", "fitgirl"];

pub(super) fn source_color(source: &str) -> Color32 {
    match source {
        "piratebay" => PAPER,
        "yts" => ACID,
        "fitgirl" => VOLT,
        _ => MAGENTA,
    }
}

impl TorrentApp {
    pub(super) fn discover(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let query = self.search_query.trim().to_owned();
        let idle = query.chars().count() < 2;
        let count = self.response.results.len();
        let note = if idle {
            "Public indexes, tuned in one search".to_owned()
        } else if self.searching {
            "Scanning every channel…".to_owned()
        } else {
            format!("{count} {}", if count == 1 { "result" } else { "results" })
        };
        self.hero(
            ui,
            if idle {
                ("Search", "the airwaves")
            } else {
                (&query, "on the air")
            },
            &note,
            MAGENTA,
            s,
            p,
        );
        self.source_rail(ui, p);
        ui.add_space(30.0);
        gutter(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if self.searching {
                skeletons(ui, p);
                return;
            }
            self.search_warnings(ui, p);
            if idle {
                test_card(
                    ui,
                    "Pick a frequency",
                    "Type at least two characters in the search box, then choose an index or search them all.",
                    false,
                    p,
                    |ui| {
                        if primary(ui, "Start searching", Some(Glyph::Search)).clicked() {
                            ui.memory_mut(|m| m.request_focus(Id::new("discovery-search")));
                        }
                    },
                );
            } else if count == 0 {
                test_card(
                    ui,
                    "Dead air",
                    &format!(
                        "Nothing matches “{query}”. Try broader keywords or a different index."
                    ),
                    false,
                    p,
                    |ui| {
                        if self.source != "all" && primary(ui, "Search every index", None).clicked()
                        {
                            self.source = "all".into();
                            self.schedule_search();
                        }
                    },
                );
            } else {
                self.results(ui, s, p);
            }
        });
    }

    fn source_rail(&mut self, ui: &mut Ui, p: Palette) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        for y in [r.top() + 1.0, r.bottom() - 1.0] {
            ui.painter()
                .hline(r.x_range(), y, Stroke::new(2.0_f32, p.line));
        }
        let side = gutter_width(r.width());
        let mut rail = ui.new_child(
            UiBuilder::new()
                .max_rect(r.shrink2(vec2(side, 2.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        rail.spacing_mut().item_spacing.x = 0.0;
        for source in SOURCES {
            let active = self.source == source;
            if rail_tab(&mut rail, source_name(source), active, MAGENTA, p) {
                self.source = if active { "all" } else { source }.into();
                self.schedule_search();
            }
        }
    }

    fn search_warnings(&mut self, ui: &mut Ui, p: Palette) {
        if self.response.warnings.is_empty() {
            return;
        }
        let shown = Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(2.0_f32, p.line))
            .inner_margin(Margin {
                left: 16,
                right: 16,
                top: 22,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Some indexes are unavailable")
                            .font(bold(15.0))
                            .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact(ui, "Retry", Some(Glyph::Refresh), p).clicked() {
                            self.schedule_search();
                        }
                    });
                });
                for warning in &self.response.warnings {
                    ui.add(Label::new(mono(warning, 11.5, p.muted)).wrap());
                }
            });
        let r = shown.response.rect.shrink(2.0);
        hazard(
            ui.painter(),
            Rect::from_min_size(r.min, vec2(r.width(), 10.0)),
            VOLT,
        );
        ui.add_space(18.0);
    }

    fn results(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let results = self.response.results.clone();
        let cols = ((ui.available_width() + 18.0) / 372.0)
            .floor()
            .clamp(1.0, 4.0) as usize;
        ui.spacing_mut().item_spacing.x = 18.0;
        for chunk in results.chunks(cols) {
            ui.columns(cols, |columns| {
                for (ui, result) in columns.iter_mut().zip(chunk) {
                    let existing = s
                        .torrents
                        .iter()
                        .find(|t| t.hash.eq_ignore_ascii_case(&result.hash));
                    self.result_card(ui, result, existing, p);
                }
            });
            ui.add_space(10.0);
        }
    }

    fn result_card(
        &mut self,
        ui: &mut Ui,
        result: &SearchResult,
        existing: Option<&Torrent>,
        p: Palette,
    ) {
        let color = source_color(&result.source);
        let lit = if color == PAPER { p.line } else { color };
        let shown = card(p).inner_margin(0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            // A blank tape's printed label, as the site shows without artwork.
            let (label, open) =
                ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::click());
            let open = open.on_hover_cursor(CursorIcon::PointingHand);
            open.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("Show details of {}", result.name),
                )
            });
            ui.painter().rect_filled(label, 0, p.raised);
            let inside = label.shrink(12.0);
            hazard(
                ui.painter(),
                Rect::from_min_size(inside.min, vec2(inside.width(), 9.0)),
                lit,
            );
            let sticker = Rect::from_min_max(inside.min + vec2(0.0, 19.0), inside.max);
            let hot = open.hovered();
            let fill = if hot { lit } else { p.line };
            ui.painter().rect_filled(sticker, 0, fill);
            let mut job = text::LayoutJob::simple(
                result.name.to_uppercase(),
                display_font(14.0),
                on(fill),
                sticker.width() - 20.0,
            );
            job.wrap.max_rows = 2;
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(
                pos2(
                    sticker.left() + 10.0,
                    sticker.center().y - galley.size().y / 2.0,
                ),
                galley,
                on(fill),
            );
            if open.has_focus() {
                ui.painter().rect_stroke(
                    label.shrink(4.0),
                    0,
                    Stroke::new(3.0_f32, p.focus),
                    StrokeKind::Inside,
                );
            }
            if open.on_hover_text(&result.name).clicked() {
                self.result_detail = Some(result.clone());
            }
            Frame::new()
                .inner_margin(Margin::symmetric(12, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.horizontal(|ui| {
                        badge(ui, source_name(&result.source), lit);
                        small(ui, bytes(result.size as f64), p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            small(ui, format!("{} leech", result.leechers), p);
                            signal_meter(ui, result.seeders, "seeders", p);
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(
                                    Label::new(mono(&result.category, 11.5, p.faint)).truncate(),
                                );
                            });
                        });
                    });
                    ui.horizontal(|ui| {
                        if let Some(t) = existing {
                            if compact(ui, "In library", Some(Glyph::Check), p).clicked() {
                                self.view = "library".into();
                                self.filter = "all".into();
                                self.selected = Some(t.hash.clone());
                            }
                        } else if compact(ui, "Add", Some(Glyph::Plus), p).clicked() {
                            self.engine.send(Command::AddMagnet(result.magnet.clone()));
                        }
                        self.stream_result(ui, result, existing, p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost(ui, "Details", None, p).clicked() {
                                self.result_detail = Some(result.clone());
                            }
                        });
                    });
                });
        });
        let r = shown.response.rect;
        if ui.rect_contains_pointer(r) {
            ui.painter()
                .rect_stroke(r, 0, Stroke::new(3.0_f32, lit), StrokeKind::Middle);
        }
    }
}

/// Empty tapes full of snow while the indexes answer.
fn skeletons(ui: &mut Ui, p: Palette) {
    let cols = ((ui.available_width() + 18.0) / 372.0)
        .floor()
        .clamp(1.0, 4.0) as usize;
    ui.spacing_mut().item_spacing.x = 18.0;
    for _ in 0..2 {
        ui.columns(cols, |columns| {
            for ui in columns {
                let width = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(width, 192.0), Sense::hover());
                ui.painter().rect_filled(r, 0, p.panel2);
                snow(ui.painter(), r, 0.18, p);
                ui.painter()
                    .rect_stroke(r, 0, Stroke::new(2.0_f32, p.rule), StrokeKind::Inside);
            }
        });
        ui.add_space(10.0);
    }
}
