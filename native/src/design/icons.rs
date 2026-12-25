use eframe::egui::*;

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Plus,
    Down,
    Up,
    Search,
    Library,
    Compass,
    Play,
    Pause,
    Folder,
    Trash,
    Close,
    Moon,
    Sun,
    Magnet,
    Settings,
    Copy,
    File,
    Check,
    Refresh,
    Warning,
    External,
    Clipboard,
}
impl Glyph {
    /// Whether the glyph is a filled silhouette, like the logo's magnet.
    pub(crate) fn solid(self) -> bool {
        matches!(self, Self::Moon | Self::Sun | Self::Settings | Self::Trash)
    }
}

pub(crate) fn icon(p: &Painter, r: Rect, g: Glyph, color: Color32) {
    // Heavy square strokes, matching Pirate Signal's switchgear icons.
    let stroke = Stroke::new((r.width() * 0.13).max(1.5), color);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    match g {
        Glyph::Moon | Glyph::Sun | Glyph::Settings | Glyph::Trash => silhouette(p, r, g, color),
        Glyph::Plus => {
            line(&[(0.5, 0.18), (0.5, 0.82)]);
            line(&[(0.18, 0.5), (0.82, 0.5)]);
        }
        Glyph::Down | Glyph::Up => {
            let up = matches!(g, Glyph::Up);
            let a = if up { 0.76 } else { 0.15 };
            let b = if up { 0.15 } else { 0.76 };
            let c = if up { 0.4 } else { 0.5 };
            line(&[(0.5, a), (0.5, b)]);
            line(&[(0.24, c), (0.5, b), (0.76, c)]);
            line(&[(0.13, 0.72), (0.13, 0.92), (0.87, 0.92), (0.87, 0.72)]);
        }
        Glyph::Search => {
            p.circle_stroke(at(0.43, 0.43), r.width() * 0.29, stroke);
            line(&[(0.65, 0.65), (0.9, 0.9)]);
        }
        Glyph::Close => {
            line(&[(0.25, 0.25), (0.75, 0.75)]);
            line(&[(0.25, 0.75), (0.75, 0.25)]);
        }
        Glyph::Play => {
            p.add(Shape::convex_polygon(
                vec![at(0.22, 0.1), at(0.92, 0.5), at(0.22, 0.9)],
                color,
                Stroke::NONE,
            ));
        }
        Glyph::Pause => {
            for x in [0.18, 0.58] {
                p.rect_filled(
                    Rect::from_min_max(at(x, 0.12), at(x + 0.24, 0.88)),
                    0,
                    color,
                );
            }
        }
        Glyph::Folder => {
            p.add(Shape::closed_line(
                vec![
                    at(0.1, 0.28),
                    at(0.4, 0.28),
                    at(0.5, 0.4),
                    at(0.9, 0.4),
                    at(0.9, 0.84),
                    at(0.1, 0.84),
                ],
                stroke,
            ));
        }
        Glyph::Library => {
            for x in [0.17, 0.42, 0.71] {
                p.rect_stroke(
                    Rect::from_min_max(at(x, 0.2), at(x + 0.12, 0.8)),
                    1,
                    stroke,
                    StrokeKind::Inside,
                );
            }
        }
        Glyph::Compass => {
            p.circle_stroke(r.center(), r.width() * 0.41, stroke);
            p.add(Shape::closed_line(
                vec![at(0.68, 0.29), at(0.57, 0.58), at(0.3, 0.7), at(0.42, 0.42)],
                stroke,
            ));
        }
        Glyph::Magnet => {
            line(&[
                (0.2, 0.72),
                (0.2, 0.4),
                (0.28, 0.22),
                (0.5, 0.15),
                (0.72, 0.22),
                (0.8, 0.4),
                (0.8, 0.72),
            ]);
            line(&[
                (0.2, 0.56),
                (0.34, 0.56),
                (0.34, 0.4),
                (0.5, 0.31),
                (0.66, 0.4),
                (0.66, 0.72),
            ]);
            line(&[(0.2, 0.72), (0.34, 0.72)]);
            line(&[(0.66, 0.56), (0.8, 0.56)]);
        }
        Glyph::Copy => {
            p.rect_stroke(
                Rect::from_min_max(at(0.32, 0.32), at(0.84, 0.86)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            line(&[
                (0.2, 0.65),
                (0.16, 0.65),
                (0.16, 0.15),
                (0.65, 0.15),
                (0.65, 0.2),
            ]);
        }
        Glyph::File => {
            line(&[
                (0.62, 0.13),
                (0.21, 0.13),
                (0.21, 0.87),
                (0.79, 0.87),
                (0.79, 0.32),
                (0.62, 0.13),
                (0.62, 0.34),
                (0.79, 0.34),
            ]);
            line(&[(0.35, 0.55), (0.65, 0.55)]);
            line(&[(0.35, 0.7), (0.58, 0.7)]);
        }
        Glyph::Check => line(&[(0.18, 0.5), (0.4, 0.72), (0.83, 0.27)]),
        Glyph::Refresh => {
            line(&[
                (0.82, 0.42),
                (0.73, 0.22),
                (0.51, 0.14),
                (0.28, 0.22),
                (0.16, 0.44),
                (0.19, 0.68),
                (0.39, 0.83),
                (0.64, 0.83),
                (0.82, 0.66),
            ]);
            line(&[(0.82, 0.15), (0.82, 0.43), (0.55, 0.43)]);
        }
        Glyph::Warning => {
            p.add(Shape::closed_line(
                vec![at(0.5, 0.13), at(0.92, 0.85), at(0.08, 0.85)],
                stroke,
            ));
            line(&[(0.5, 0.36), (0.5, 0.58)]);
            p.circle_filled(at(0.5, 0.72), r.width() * 0.035, color);
        }
        Glyph::External => {
            line(&[
                (0.48, 0.2),
                (0.2, 0.2),
                (0.2, 0.82),
                (0.82, 0.82),
                (0.82, 0.55),
            ]);
            line(&[(0.47, 0.53), (0.87, 0.13)]);
            line(&[(0.58, 0.13), (0.87, 0.13), (0.87, 0.42)]);
        }
        Glyph::Clipboard => {
            p.rect_stroke(
                Rect::from_min_max(at(0.24, 0.21), at(0.8, 0.88)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            p.rect(
                Rect::from_min_max(at(0.38, 0.12), at(0.66, 0.3)),
                2,
                color,
                Stroke::NONE,
                StrokeKind::Inside,
            );
        }
    }
}

/// Draws a filled glyph from a mask made for the exact pixel size. egui's own
/// fills only cover convex shapes, so crescents and cut-outs need a mask.
fn silhouette(p: &Painter, r: Rect, g: Glyph, color: Color32) {
    raster(p, r, ("glyph-mask", g as u8), color, |at| {
        if covers(g, at) {
            Color32::WHITE
        } else {
            Color32::TRANSPARENT
        }
    });
}

/// Paints square artwork from `sample`, which gives the colour at a point on a
/// unit square with y pointing down. Each size is rasterized once and kept.
pub(super) fn raster(
    p: &Painter,
    r: Rect,
    name: impl std::hash::Hash,
    tint: Color32,
    sample: impl Fn(Vec2) -> Color32,
) {
    let ctx = p.ctx();
    let scale = ctx.pixels_per_point();
    let side = (r.width() * scale).round().clamp(1.0, 256.0);
    let id = Id::new((name, side as u32));
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let image = rasterize(side as usize, sample);
            let texture = ctx.load_texture("artwork", image, Default::default());
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    // Whole pixels keep straight edges crisp.
    let min = ((r.center().to_vec2() * scale - Vec2::splat(side / 2.0)).round() / scale).to_pos2();
    p.image(
        texture.id(),
        Rect::from_min_size(min, Vec2::splat(side / scale)),
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        tint,
    );
}

/// Averages an 8 by 8 grid of samples in each pixel.
fn rasterize(side: usize, sample: impl Fn(Vec2) -> Color32) -> ColorImage {
    const GRID: usize = 8;
    let step = 1.0 / (side * GRID) as f32;
    let pixels = (0..side * side)
        .map(|i| {
            let (left, top) = (i % side * GRID, i / side * GRID);
            let mut sum = [0_usize; 4];
            for s in 0..GRID * GRID {
                let x = (left + s % GRID) as f32 + 0.5;
                let y = (top + s / GRID) as f32 + 0.5;
                let color = sample(vec2(x, y) * step).to_array();
                for (total, channel) in sum.iter_mut().zip(color) {
                    *total += usize::from(channel);
                }
            }
            let [r, g, b, a] = sum.map(|total| (total / (GRID * GRID)) as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new([side, side], pixels)
}

/// The silhouettes themselves, on a unit square with y pointing down.
fn covers(g: Glyph, at: Vec2) -> bool {
    let within =
        |x: [f32; 2], y: [f32; 2]| (x[0]..x[1]).contains(&at.x) && (y[0]..y[1]).contains(&at.y);
    let from = |x: f32, y: f32| (at - vec2(x, y)).length();
    let radius = from(0.5, 0.5);
    // Distance along and across the nearest of eight evenly spaced spokes.
    let spoke = || {
        let d = at - Vec2::splat(0.5);
        let eighth = std::f32::consts::TAU / 8.0;
        let off = d.angle() - (d.angle() / eighth).round() * eighth;
        (radius * off.cos(), (radius * off.sin()).abs())
    };
    match g {
        Glyph::Moon => from(0.46, 0.54) < 0.42 && from(0.66, 0.35) > 0.345,
        Glyph::Sun => {
            let (along, across) = spoke();
            radius < 0.215 || ((0.31..0.47).contains(&along) && across < 0.052)
        }
        Glyph::Settings => {
            let (along, across) = spoke();
            // Teeth narrow towards the tip.
            let tooth = along < 0.475 && across < 0.1 - (along - 0.33) * 0.22;
            radius > 0.15 && (radius < 0.35 || tooth)
        }
        Glyph::Trash => {
            let handle = within([0.33, 0.67], [0.05, 0.2]) && !within([0.42, 0.58], [0.135, 0.2]);
            let lid = within([0.1, 0.9], [0.19, 0.3]);
            let half = 0.32 - (at.y - 0.37) * 0.1;
            let can = (0.37..0.95).contains(&at.y) && (at.x - 0.5).abs() < half;
            let slots = within([0.36, 0.44], [0.47, 0.84]) || within([0.56, 0.64], [0.47, 0.84]);
            handle || lid || (can && !slots)
        }
        _ => false,
    }
}
