//! The parts of Pirate Signal's "receiver": snow, scanlines, the ticker, the
//! tuning dial, signal bars, test cards, and the sticker logo.

use super::*;

/// Lines broadcast by the ticker, shared with the Pirate Signal site.
const TICKER: &str = "EVERY FRAME CONTRABAND  ///  THIS BROADCAST WAS NEVER LICENSED  ///  STOLEN SIGNAL · CLEAN PICTURE  ///  SMUGGLED IN AT MIDNIGHT  ///  TAPE IT BEFORE THEY NOTICE  ///  YOU DIDN'T HEAR THIS FROM US  ///  ";
/// Pixels per second, matching the site's 40 second loop.
const TICKER_SPEED: f32 = 60.0;
/// Seconds without input before the ticker rests. Every frame redraws the whole
/// window, too costly for decoration on an app that is left open for hours.
const TICKER_REST: f64 = 15.0;
const SNOW_SIZE: usize = 200;

/// Whether decorative movement may run: the window is in front and the system
/// does not ask for reduced motion.
fn moving(ctx: &Context) -> bool {
    !crate::platform::reduce_motion() && ctx.input(|i| i.focused)
}

/// Analog static. It means "no picture yet" and never covers finished content.
pub(crate) fn snow(painter: &Painter, r: Rect, opacity: f32, p: Palette) {
    let ctx = painter.ctx();
    let id = Id::new("snow-texture");
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = ctx.load_texture(
                "snow",
                snow_tile(),
                TextureOptions {
                    wrap_mode: TextureWrapMode::Repeat,
                    ..TextureOptions::LINEAR
                },
            );
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    let shift = if moving(ctx) {
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
        let step = (ctx.input(|i| i.time) / 0.08) as usize % 6;
        [
            (0.0, 0.0),
            (0.55, 0.35),
            (0.4, 0.65),
            (0.3, 0.2),
            (0.7, 0.55),
            (0.25, 0.45),
        ][step]
    } else {
        (0.0, 0.0)
    };
    let uv = Rect::from_min_size(pos2(shift.0, shift.1), r.size() / SNOW_SIZE as f32);
    painter.image(texture.id(), r, uv, p.line.gamma_multiply(opacity));
}

fn snow_tile() -> ColorImage {
    // A small xorshift is enough for noise that never leaves the screen.
    let mut seed = 0x9e37_79b9_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1 << 24) as f32
    };
    let raw: Vec<f32> = (0..SNOW_SIZE * SNOW_SIZE).map(|_| next()).collect();
    let pixels = (0..raw.len())
        .map(|i| {
            // Neighbours on a line blend, which gives the grain its raster look.
            let row = i / SNOW_SIZE * SNOW_SIZE;
            let beside = raw[row + (i + 1) % SNOW_SIZE];
            let level = ((raw[i] + beside) * 1.5 - 1.3).clamp(0.0, 1.0);
            Color32::from_white_alpha((level * 255.0) as u8)
        })
        .collect();
    ColorImage::new([SNOW_SIZE, SNOW_SIZE], pixels)
}

pub(crate) fn scanlines(painter: &Painter, r: Rect) {
    let mut y = r.top();
    while y < r.bottom() {
        painter.hline(
            r.x_range(),
            y + 0.5,
            Stroke::new(1.0_f32, Color32::from_black_alpha(70)),
        );
        y += 3.0;
    }
}

/// The station's colour bars.
pub(crate) fn test_bars(painter: &Painter, r: Rect) {
    let width = r.width() / 7.0;
    for (i, color) in [PAPER, VOLT, ACID, MAGENTA, ALARM, COBALT, rgb(30, 30, 34)]
        .into_iter()
        .enumerate()
    {
        let left = r.left() + i as f32 * width;
        painter.rect_filled(
            Rect::from_min_max(pos2(left, r.top()), pos2(left + width + 0.5, r.bottom())),
            0,
            color,
        );
    }
}

/// Caution stripes across `r`.
pub(crate) fn hazard(painter: &Painter, r: Rect, color: Color32) {
    let painter = painter.with_clip_rect(r.intersect(painter.clip_rect()));
    let (h, stripe) = (r.height(), 12.0);
    let mut x = r.left() - h;
    while x < r.right() {
        painter.add(Shape::convex_polygon(
            vec![
                pos2(x, r.bottom()),
                pos2(x + h, r.top()),
                pos2(x + h + stripe, r.top()),
                pos2(x + stripe, r.bottom()),
            ],
            color,
            Stroke::NONE,
        ));
        x += stripe * 2.0;
    }
}

/// The scrolling strip under the header. Hovering holds it still.
pub(crate) fn ticker(ui: &mut Ui) {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let mut job = text::LayoutJob::default();
    job.append(
        TICKER,
        0.0,
        TextFormat {
            font_id: mono_bold(11.0),
            color: INK,
            extra_letter_spacing: 1.1,
            ..Default::default()
        },
    );
    let line = ui.fonts_mut(|f| f.layout_job(job));
    let id = response.id.with("offset");
    let mut offset = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let awake = response.id.with("awake");
    let (now, active) = ui.input(|i| (i.time, !i.raw.events.is_empty()));
    let since = ui.data_mut(|d| {
        let last = d.get_temp_mut_or(awake, now);
        if active {
            *last = now;
        }
        now - *last
    });
    if moving(ui.ctx()) && since < TICKER_REST && !response.hovered() {
        let dt = ui.input(|i| i.unstable_dt).min(0.1);
        offset = (offset + dt * TICKER_SPEED) % line.size().x.max(1.0);
        ui.data_mut(|d| d.insert_temp(id, offset));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    let p = Palette::of(ui);
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0, VOLT);
    let mut x = r.left() - offset;
    while x < r.right() && line.size().x > 0.0 {
        painter.galley(
            pos2(x, r.center().y - 1.0 - line.size().y / 2.0),
            line.clone(),
            INK,
        );
        x += line.size().x;
    }
    painter.hline(r.x_range(), r.bottom() - 1.0, Stroke::new(2.0_f32, p.line));
}

/// How strong a swarm is, as zero to five antenna bars.
pub(crate) fn reception(peers: u64) -> usize {
    match peers {
        0 => 0,
        1..5 => 1,
        5..20 => 2,
        20..100 => 3,
        100..500 => 4,
        _ => 5,
    }
}

/// Five antenna bars and the number they stand for.
pub(crate) fn signal_meter(ui: &mut Ui, count: u64, what: &str, p: Palette) -> Response {
    let lit = reception(count);
    let tone = p.tone(match lit {
        4.. => ACID,
        2.. => VOLT,
        _ => ALARM,
    });
    let label = ui
        .painter()
        .layout_no_wrap(count.to_string(), mono_bold(12.0), tone);
    let (r, response) = ui.allocate_exact_size(vec2(29.0 + label.size().x, 16.0), Sense::hover());
    let base = r.center().y + 6.0;
    for (i, height) in [0.28, 0.46, 0.64, 0.82, 1.0].into_iter().enumerate() {
        let x = r.left() + i as f32 * 5.0;
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(x, base - 12.0 * height), pos2(x + 3.0, base)),
            0,
            if i < lit { tone } else { p.rule },
        );
    }
    ui.painter().galley(
        pos2(r.left() + 29.0, r.center().y - label.size().y / 2.0),
        label,
        tone,
    );
    let text = format!("{count} {what}");
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &text));
    response.on_hover_text(text)
}

/// The tuning scale: one station per option and a needle on the active one.
/// Arrow keys, Home, and End tune it while a station has focus.
pub(crate) fn dial(ui: &mut Ui, stations: &[(&str, usize)], active: usize) -> Option<usize> {
    let p = Palette::of(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.0), Sense::hover());
    let gutter = gutter_width(r.width());
    let scale = r.shrink2(vec2(gutter, 0.0));
    let width = scale.width() / stations.len().max(1) as f32;
    // The slab is the inverse of the page, so its ink is the page colour.
    let (slab, ink) = (p.line, p.bg);
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0, slab);
    for tick in 0..=stations.len() * 10 {
        let x = scale.left() + tick as f32 * width / 10.0;
        let major = tick % 10 == 0;
        painter.vline(
            x,
            r.top()..=r.top() + if major { 20.0 } else { 10.0 },
            Stroke::new(if major { 2.0_f32 } else { 1.0 }, ink),
        );
    }
    let ids: Vec<Id> = (0..stations.len())
        .map(|i| ui.id().with(("station", i)))
        .collect();
    let mut tuned = None;
    for (i, (label, count)) in stations.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(scale.left() + i as f32 * width, r.top() + 20.0),
            vec2(width, r.height() - 20.0),
        );
        let response = ui
            .interact(cell, ids[i], Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::SelectableLabel,
                true,
                i == active,
                format!("{label}, {count}"),
            )
        });
        if response.hovered() && i != active {
            painter.rect_filled(cell, 0, ink.gamma_multiply(0.1));
        }
        if response.clicked() {
            tuned = Some(i);
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    ids[i],
                    EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            let last = stations.len() - 1;
            let next = ui.input(|input| {
                if input.key_pressed(Key::ArrowRight) {
                    Some((i + 1).min(last))
                } else if input.key_pressed(Key::ArrowLeft) {
                    Some(i.saturating_sub(1))
                } else if input.key_pressed(Key::Home) {
                    Some(0)
                } else if input.key_pressed(Key::End) {
                    Some(last)
                } else {
                    None
                }
            });
            if let Some(next) = next {
                tuned = Some(next);
                ui.memory_mut(|m| m.request_focus(ids[next]));
            }
            painter.rect_stroke(
                cell.shrink(4.0),
                0,
                Stroke::new(3.0_f32, ink),
                StrokeKind::Inside,
            );
        }
        painter.text(
            cell.min + vec2(14.0, 5.0),
            Align2::LEFT_TOP,
            count.to_string(),
            display_font(20.0),
            ink,
        );
        painter.text(
            cell.min + vec2(14.0, 36.0),
            Align2::LEFT_TOP,
            *label,
            if i == active {
                bold(13.5)
            } else {
                FontId::proportional(13.5)
            },
            if i == active {
                ink
            } else {
                mix(ink, slab, 0.25)
            },
        );
    }
    let x = scale.left() + needle(ui, active as f32) * width;
    painter.rect_filled(
        Rect::from_min_max(pos2(x, r.top()), pos2(x + 6.0, r.bottom())),
        0,
        ALARM,
    );
    painter.add(Shape::convex_polygon(
        vec![
            pos2(x, r.top()),
            pos2(x + 20.0, r.top()),
            pos2(x + 6.0, r.top() + 20.0),
            pos2(x, r.top() + 20.0),
        ],
        ALARM,
        Stroke::NONE,
    ));
    tuned
}

/// Slides to `target` and overshoots a little, like a sprung needle.
fn needle(ui: &Ui, target: f32) -> f32 {
    const SECONDS: f64 = 0.45;
    let id = ui.id().with("needle");
    let now = ui.input(|i| i.time);
    let (from, to, started) =
        ui.data(|d| d.get_temp::<(f32, f32, f64)>(id))
            .unwrap_or((target, target, now - SECONDS));
    let at = |from: f32, to: f32, started: f64| {
        let t = ((now - started) / SECONDS).clamp(0.0, 1.0) as f32 - 1.0;
        from + (to - from) * (1.0 + 2.2 * t * t * t + 1.2 * t * t)
    };
    let state = if to == target {
        (from, to, started)
    } else if crate::platform::reduce_motion() {
        (target, target, now - SECONDS)
    } else {
        (at(from, to, started), target, now)
    };
    ui.data_mut(|d| d.insert_temp(id, state));
    if now - state.2 < SECONDS {
        ui.ctx().request_repaint();
    }
    at(state.0, state.1, state.2)
}

/// Shown whenever there is nothing to show: the colour bars, what happened,
/// and a way out. `live` adds snow for things that are still arriving.
pub(crate) fn test_card(
    ui: &mut Ui,
    title: &str,
    body: &str,
    live: bool,
    p: Palette,
    actions: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(2.0_f32, p.line))
        .show(ui, |ui| {
            let (bars, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
            test_bars(ui.painter(), bars);
            if live {
                ui.painter()
                    .rect_filled(bars, 0, Color32::from_black_alpha(110));
                snow(ui.painter(), bars, 0.7, Palette::new(false));
            }
            scanlines(ui.painter(), bars);
            ui.painter()
                .hline(bars.x_range(), bars.bottom(), Stroke::new(2.0_f32, p.line));
            Frame::new()
                .inner_margin(Margin::symmetric(32, 26))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 14.0;
                    ui.add(Label::new(display(title, 32.0).color(p.text)).wrap());
                    ui.add(Label::new(RichText::new(body).size(14.5).color(p.muted)).wrap());
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        actions(ui);
                    });
                });
        });
}

/// Modals switch on like a tube: a white line that opens into the picture.
pub(crate) fn crt_on(ctx: &Context, name: &str, r: Rect, p: Palette) {
    const SECONDS: f64 = 0.22;
    if crate::platform::reduce_motion() {
        return;
    }
    let id = Id::new(("crt", name));
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let started = match ctx.data(|d| d.get_temp::<(u64, f64)>(id)) {
        Some((seen, started)) if seen + 2 >= pass => started,
        _ => now,
    };
    ctx.data_mut(|d| d.insert_temp(id, (pass, started)));
    let t = ((now - started) / SECONDS) as f32;
    if t >= 1.0 {
        return;
    }
    ctx.request_repaint();
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, id));
    // Room for the frame's hard shadow.
    let r = r.expand2(vec2(14.0, 14.0));
    let open = r.height() / 2.0 * (1.0 - (1.0 - t).powi(3));
    let (top, bottom) = (r.center().y - open, r.center().y + open);
    for band in [
        Rect::from_min_max(r.min, pos2(r.right(), top)),
        Rect::from_min_max(pos2(r.left(), bottom), r.max),
    ] {
        painter.rect_filled(band, 0, p.bg);
    }
    for y in [top, bottom] {
        painter.hline(r.x_range(), y, Stroke::new(3.0_f32, p.line));
    }
}

fn turn(center: Pos2, degrees: f32) -> impl Fn(Pos2) -> Pos2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    move |q: Pos2| {
        let d = q - center;
        center + vec2(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
    }
}

/// The suite's sticker logo. Coordinates follow `pirate-signal-logo-full.svg`,
/// with this app's magnet tile in place of the transmitter.
pub(crate) fn logo(painter: &Painter, min: Pos2, height: f32) -> f32 {
    let k = height / 512.0;
    let at = |x: f32, y: f32| min + vec2(x, y) * k;
    for (word, center, left, right, fill, text) in [
        ("PIRATE", 1129.0, 487.0, 1771.0, INK, PAPER),
        ("SIGNAL", 2415.0, 1749.0, 3081.1, ACID, INK),
    ] {
        let spin = turn(at(center, 250.0), -3.0);
        let slab = |l: f32, t: f32, r: f32, b: f32, color: Color32| {
            painter.add(Shape::convex_polygon(
                [(l, t), (r, t), (r, b), (l, b)]
                    .map(|(x, y)| spin(at(x, y)))
                    .to_vec(),
                color,
                Stroke::NONE,
            ));
        };
        slab(left + 43.0, 119.0, right + 25.0, 449.0, PAPER);
        slab(left, 76.0, right, 424.0, INK);
        slab(left + 9.0, 85.0, right - 9.0, 415.0, PAPER);
        slab(left + 27.0, 103.0, right - 27.0, 397.0, fill);
        // The artwork's capitals are 196 units high; ours give way when the
        // bundled face would crowd the sticker's border.
        let set = |size: f32| {
            let mut job = text::LayoutJob::default();
            job.append(
                word,
                0.0,
                TextFormat {
                    font_id: display_font(size),
                    color: text,
                    ..Default::default()
                },
            );
            painter.ctx().fonts_mut(|f| f.layout_job(job))
        };
        let mut size = 196.0 / CAP_HEIGHT * k;
        let mut galley = set(size);
        let room = (right - left - 174.0) * k;
        if galley.size().x > room {
            size *= room / galley.size().x;
            galley = set(size);
        }
        let origin = at(center, 250.0) - vec2(galley.size().x / 2.0, cap_center(&galley, size));
        painter.add(
            epaint::TextShape::new(spin(origin), galley, text).with_angle((-3.0_f32).to_radians()),
        );
    }
    sticker_tile(painter, Rect::from_min_size(min, Vec2::splat(height)));
    3124.1 * k
}

/// The square sticker on its own, for narrow headers.
pub(crate) fn sticker_tile(painter: &Painter, r: Rect) {
    let k = r.width() / 512.0;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * k;
    let spin = turn(at(256.0, 256.0), -5.0);
    let slab = |min: f32, max: f32, color: Color32| {
        painter.add(Shape::convex_polygon(
            [(min, min), (max, min), (max, max), (min, max)]
                .map(|(x, y)| spin(at(x, y)))
                .to_vec(),
            color,
            Stroke::NONE,
        ));
    };
    slab(67.0, 487.0, PAPER);
    slab(24.0, 462.0, INK);
    slab(33.0, 453.0, PAPER);
    emblem(painter, |x, y| spin(at(x, y)), k);
}

/// The acid tile, magenta wedge, and ink magnet, on the logo's 512 unit canvas.
/// `assets/brand.svg` and `scripts/make-icon.swift` draw the same artwork.
fn emblem(painter: &Painter, place: impl Fn(f32, f32) -> Pos2, k: f32) {
    let fill = |points: &[(f32, f32)], color: Color32| {
        painter.add(Shape::convex_polygon(
            points.iter().map(|&(x, y)| place(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    fill(
        &[(51.0, 51.0), (435.0, 51.0), (435.0, 435.0), (51.0, 435.0)],
        ACID,
    );
    fill(&[(435.0, 51.0), (435.0, 435.0), (227.6, 435.0)], MAGENTA);
    // magnet.svg coordinates, centered on the tile.
    const SCALE: f32 = 0.58;
    let trace = |x: f32, y: f32| place(243.0 + SCALE * (x - 317.0), 243.0 + SCALE * (y - 353.0));
    // The magnet's own frame: opening upward around (0, 0), tilted 35°.
    let (sin, cos) = 35.0_f32.to_radians().sin_cos();
    let magnet = |x: f32, y: f32| trace(252.0 + x * cos - y * sin, 425.0 + x * sin + y * cos);
    let units = k * SCALE;
    // Body: the U's centerline (radius 128) stroked 84 wide with flat ends.
    let mut body = vec![magnet(-128.0, -95.0)];
    for step in 0..=32 {
        let angle = std::f32::consts::PI * (1.0 - step as f32 / 32.0);
        body.push(magnet(128.0 * angle.cos(), 128.0 * angle.sin()));
    }
    body.push(magnet(128.0, -95.0));
    painter.add(Shape::line(body, Stroke::new(84.0 * units, INK)));
    // Pole tips.
    for x in [-170.0, 86.0] {
        painter.add(Shape::convex_polygon(
            vec![
                magnet(x, -161.0),
                magnet(x + 84.0, -161.0),
                magnet(x + 84.0, -112.0),
                magnet(x, -112.0),
            ],
            INK,
            Stroke::NONE,
        ));
    }
    // Attraction sparks.
    for (a, b) in [
        ((247.0, 121.0), (250.0, 152.0)),
        ((300.0, 142.0), (286.0, 166.0)),
        ((333.0, 181.0), (307.0, 194.0)),
        ((461.0, 278.0), (464.0, 309.0)),
        ((514.0, 299.0), (500.0, 323.0)),
        ((547.0, 338.0), (521.0, 351.0)),
    ] {
        painter.line_segment(
            [trace(a.0, a.1), trace(b.0, b.1)],
            Stroke::new((20.0 * units).max(1.0), INK),
        );
    }
}

/// Outlined display type, the site's `text-stroke`. `min` is the top left of
/// the capitals. egui only fills text, so this strokes the font's own contours.
pub(crate) fn outlined(painter: &Painter, min: Pos2, text: &str, size: f32, color: Color32) {
    let Ok(face) = ttf_parser::Face::parse(super::ARCHIVO, 0) else {
        return;
    };
    let k = size / f32::from(face.units_per_em());
    let baseline = min.y + size * CAP_HEIGHT;
    let mut x = min.x;
    for c in text.to_uppercase().chars() {
        let Some(glyph) = face.glyph_index(c) else {
            continue;
        };
        let mut pen = Pen {
            origin: pos2(x, baseline),
            k,
            contours: Vec::new(),
        };
        face.outline_glyph(glyph, &mut pen);
        for contour in pen.contours {
            painter.add(Shape::closed_line(contour, Stroke::new(2.0_f32, color)));
        }
        x += f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * k - size * 0.01;
    }
}

/// Flattens font curves into polylines.
struct Pen {
    origin: Pos2,
    k: f32,
    contours: Vec<Vec<Pos2>>,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, -y) * self.k
    }
    fn push(&mut self, point: Pos2) {
        if let Some(contour) = self.contours.last_mut()
            && contour.last().is_none_or(|q| q.distance(point) > 0.05)
        {
            contour.push(point);
        }
    }
    fn curve(&mut self, at: impl Fn(Pos2, f32) -> Pos2) {
        let Some(from) = self.contours.last().and_then(|c| c.last()).copied() else {
            return;
        };
        for step in 1..=8 {
            self.push(at(from, step as f32 / 8.0));
        }
    }
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let start = self.at(x, y);
        self.contours.push(vec![start]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.push(to);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b) = (self.at(x1, y1), self.at(x, y));
        self.curve(|from, t| from.lerp(a, t).lerp(a.lerp(b, t), t));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.curve(|from, t| {
            let (q, r, s) = (from.lerp(a, t), a.lerp(b, t), b.lerp(c, t));
            q.lerp(r, t).lerp(r.lerp(s, t), t)
        });
    }
    fn close(&mut self) {
        // A repeated end point would leave a zero-length edge with no direction.
        if let Some(contour) = self.contours.last_mut()
            && contour.len() > 2
            && contour[0].distance(contour[contour.len() - 1]) < 0.05
        {
            contour.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reception_climbs_with_the_swarm_and_only_silence_is_dead_air() {
        assert_eq!(reception(0), 0);
        assert_eq!(reception(1), 1);
        assert_eq!(reception(u64::MAX), 5);
        let lit: Vec<_> = (0..=600).map(reception).collect();
        assert!(lit.is_sorted());
        lit.iter().for_each(|bars| assert!(*bars <= 5));
    }
}
