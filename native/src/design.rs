//! Pirate Signal's design system for this client: its tokens, type, and controls.
//! The reference is `DESIGN.md` in the Pirate Signal repository. Corners are
//! square, borders are 2px, shadows are hard, and only display type is uppercase.

mod icons;
mod receiver;

use eframe::egui::*;
use std::path::PathBuf;

pub(crate) use icons::{Glyph, icon};
pub(crate) use receiver::*;

pub(crate) fn command_shortcut(ctx: &Context, key: Key) -> String {
    if ctx.os().is_mac() && key == Key::Enter {
        format!("{}↵", ctx.format_modifiers(Modifiers::COMMAND))
    } else {
        ctx.format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, key))
    }
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub(crate) const INK: Color32 = rgb(5, 5, 5);
pub(crate) const PAPER: Color32 = rgb(242, 242, 236);
/// Primary accent: main actions, downloading, and strong signals.
pub(crate) const ACID: Color32 = rgb(198, 255, 0);
/// Discovery, seeding, and the shadow behind dialogs.
pub(crate) const MAGENTA: Color32 = rgb(255, 46, 166);
/// Focus, waiting, and warnings.
pub(crate) const VOLT: Color32 = rgb(255, 229, 0);
/// Fills only: too dark for text on ink.
pub(crate) const COBALT: Color32 = rgb(51, 80, 255);
/// On air, errors, and destructive actions.
pub(crate) const ALARM: Color32 = rgb(255, 49, 49);

const ARCHIVO: &[u8] = include_bytes!("../assets/fonts/ArchivoBlack-Latin.ttf");
/// Height of Archivo Black's capitals as a fraction of its size.
pub(crate) const CAP_HEIGHT: f32 = 0.688;

/// Archivo Black, for headings and headline numbers. [`fonts`] registers this
/// family and the two bold ones with fallbacks, because egui panics on a family
/// that does not exist.
pub(crate) const DISPLAY: &str = "Display";
const BOLD: &str = "Bold";
const MONO_BOLD: &str = "Mono Bold";

/// The suite's bundled fonts, then system and egui fonts for missing glyphs.
pub(crate) fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows_fonts = std::env::var_os("WINDIR")
        .map(|dir| PathBuf::from(dir).join("Fonts"))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"));
    let system = [
        (
            "SF",
            PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
            FontFamily::Proportional,
        ),
        (
            "SF Mono",
            PathBuf::from("/System/Library/Fonts/SFNSMono.ttf"),
            FontFamily::Monospace,
        ),
        (
            "Segoe UI",
            windows_fonts.join("segoeui.ttf"),
            FontFamily::Proportional,
        ),
        (
            "Consolas",
            windows_fonts.join("consola.ttf"),
            FontFamily::Monospace,
        ),
    ];
    for (name, path, family) in system {
        if let Ok(data) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(data).into());
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
        }
    }
    let bundled: [(&str, &'static [u8]); 8] = [
        ("Archivo Black", ARCHIVO),
        (
            "Archivo Black Ext",
            include_bytes!("../assets/fonts/ArchivoBlack-LatinExt.ttf"),
        ),
        (
            "Space Grotesk",
            include_bytes!("../assets/fonts/SpaceGrotesk-Regular-Latin.ttf"),
        ),
        (
            "Space Grotesk Ext",
            include_bytes!("../assets/fonts/SpaceGrotesk-Regular-LatinExt.ttf"),
        ),
        (
            "Space Grotesk Bold",
            include_bytes!("../assets/fonts/SpaceGrotesk-Bold-Latin.ttf"),
        ),
        (
            "Space Grotesk Bold Ext",
            include_bytes!("../assets/fonts/SpaceGrotesk-Bold-LatinExt.ttf"),
        ),
        (
            "Space Mono",
            include_bytes!("../assets/fonts/SpaceMono-Regular.ttf"),
        ),
        (
            "Space Mono Bold",
            include_bytes!("../assets/fonts/SpaceMono-Bold.ttf"),
        ),
    ];
    for (name, data) in bundled {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
    }
    let sans = fonts.families[&FontFamily::Proportional].clone();
    let mono = fonts.families[&FontFamily::Monospace].clone();
    let chain = |first: &[&str], rest: &[String]| -> Vec<String> {
        first
            .iter()
            .map(|name| (*name).to_owned())
            .chain(rest.iter().cloned())
            .collect()
    };
    let sans = chain(&["Space Grotesk", "Space Grotesk Ext"], &sans);
    let bold = chain(&["Space Grotesk Bold", "Space Grotesk Bold Ext"], &sans);
    fonts.families.insert(
        FontFamily::Name(DISPLAY.into()),
        chain(&["Archivo Black", "Archivo Black Ext"], &bold),
    );
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    fonts.families.insert(FontFamily::Proportional, sans);
    fonts.families.insert(
        FontFamily::Name(MONO_BOLD.into()),
        chain(&["Space Mono Bold"], &mono),
    );
    fonts
        .families
        .insert(FontFamily::Monospace, chain(&["Space Mono"], &mono));
    fonts
}
pub(crate) fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}
pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}
pub(crate) fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_BOLD.into()))
}
/// Uppercase display type.
pub(crate) fn display(text: impl AsRef<str>, size: f32) -> RichText {
    RichText::new(text.as_ref().to_uppercase())
        .font(display_font(size))
        .line_height(Some(size * 1.05))
}
pub(crate) fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::monospace(size))
        .color(color)
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub light: bool,
    /// The page, and dialogs on top of it.
    pub bg: Color32,
    /// Cards and fields.
    pub panel: Color32,
    pub panel2: Color32,
    pub raised: Color32,
    /// Structural 2px borders and solid slabs.
    pub line: Color32,
    /// Borders of fields and pills.
    pub edge: Color32,
    /// Card outlines, dividers, and empty tracks.
    pub rule: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub focus: Color32,
}
impl Palette {
    /// Dark is the suite's own look. Light prints the same system in ink on paper.
    pub fn new(light: bool) -> Self {
        let (bg, line) = if light { (PAPER, INK) } else { (INK, PAPER) };
        let (panel, panel2, raised) = if light {
            (rgb(250, 250, 246), rgb(232, 232, 225), rgb(214, 214, 206))
        } else {
            (rgb(11, 11, 13), rgb(20, 20, 22), rgb(30, 30, 34))
        };
        Self {
            light,
            bg,
            panel,
            panel2,
            raised,
            line,
            edge: mix(bg, line, 0.5),
            rule: mix(bg, line, 0.25),
            text: line,
            muted: mix(bg, line, 0.75),
            // The lightest supporting text that stays above 4.5:1.
            faint: mix(bg, line, 0.62),
            focus: if light { COBALT } else { VOLT },
        }
    }
    pub fn of(ui: &Ui) -> Self {
        Self::new(!ui.visuals().dark_mode)
    }
    /// An accent as text on this theme's surfaces.
    pub fn tone(&self, color: Color32) -> Color32 {
        if self.light {
            if color == PAPER {
                INK
            } else {
                mix(color, INK, 0.6)
            }
        } else if color == COBALT {
            PAPER
        } else {
            color
        }
    }
}
/// The readable text colour on a solid fill.
pub(crate) fn on(fill: Color32) -> Color32 {
    let luma =
        0.299 * f32::from(fill.r()) + 0.587 * f32::from(fill.g()) + 0.114 * f32::from(fill.b());
    if luma > 100.0 { INK } else { PAPER }
}
pub(crate) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
        blend(a.a(), b.a()),
    )
}

/// Applies the theme to egui's own widgets.
pub(crate) fn style(p: Palette) -> Style {
    let mut style = Style {
        visuals: if p.light {
            Visuals::light()
        } else {
            Visuals::dark()
        },
        ..Default::default()
    };
    let v = &mut style.visuals;
    v.panel_fill = p.bg;
    v.window_fill = p.bg;
    v.override_text_color = Some(p.text);
    v.extreme_bg_color = p.panel;
    v.text_edit_bg_color = Some(p.panel);
    v.faint_bg_color = p.panel2;
    v.window_stroke = Stroke::new(2.0_f32, p.line);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.popup_shadow = hard_shadow(4, p.line);
    v.window_shadow = Shadow::NONE;
    v.selection.bg_fill = ACID;
    v.selection.stroke = Stroke::new(2.0_f32, INK);
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.focus);
    v.hyperlink_color = p.tone(ACID);
    v.handle_shape = style::HandleShape::Rect { aspect_ratio: 0.5 };
    v.slider_trailing_fill = true;
    for (widget, fill, border) in [
        (&mut v.widgets.noninteractive, p.panel, p.rule),
        (&mut v.widgets.inactive, p.raised, p.edge),
        (&mut v.widgets.hovered, p.raised, p.line),
        (&mut v.widgets.active, p.raised, p.focus),
        (&mut v.widgets.open, p.raised, p.edge),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(2.0_f32, border);
        widget.fg_stroke = Stroke::new(2.0_f32, p.text);
        widget.corner_radius = CornerRadius::ZERO;
        widget.expansion = 0.0;
    }
    let s = &mut style.spacing;
    s.item_spacing = vec2(12.0, 8.0);
    s.button_padding = vec2(12.0, 8.0);
    s.interact_size = vec2(32.0, 20.0);
    s.window_margin = Margin::same(20);
    s.icon_width = 18.0;
    s.icon_width_inner = 10.0;
    s.scroll = style::ScrollStyle::thin();
    s.scroll.bar_width = 8.0;
    style.animation_time = 0.09;
    for (name, font) in [
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, mono_bold(12.0)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ] {
        style.text_styles.insert(name, font);
    }
    style
}

/// Side padding that lines content up with the suite's 1280px page column.
pub(crate) fn gutter_width(width: f32) -> f32 {
    let gutter: f32 = if width >= 1024.0 { 40.0 } else { 24.0 };
    gutter.max((width - 1280.0) / 2.0 + gutter)
}
pub(crate) fn gutter<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let full = ui.available_rect_before_wrap();
    let side = gutter_width(full.width());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(full.shrink2(vec2(side, 0.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    let inner = add(&mut child);
    let bottom = child.min_rect().bottom();
    ui.allocate_rect(
        Rect::from_min_max(full.min, pos2(full.right(), bottom)),
        Sense::hover(),
    );
    inner
}

/// Secondary metadata text.
pub(crate) fn small(ui: &mut Ui, text: impl Into<String>, p: Palette) {
    ui.label(mono(text, 11.5, p.muted));
}
pub(crate) fn muted(ui: &mut Ui, text: impl Into<String>, p: Palette) {
    ui.label(RichText::new(text).size(13.0).color(p.muted));
}
/// A section title closed off by a rule that runs to the edge.
pub(crate) fn section(ui: &mut Ui, text: &str, size: f32, p: Palette) {
    ui.horizontal(|ui| {
        ui.label(display(text, size).color(p.text));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size), Sense::hover());
        ui.painter()
            .hline(r.x_range(), r.center().y, Stroke::new(2.0_f32, p.rule));
    });
}
/// A solid numbered block and a title, heading a channel of cards.
pub(crate) fn channel(
    ui: &mut Ui,
    number: &str,
    title: &str,
    note: &str,
    accent: Color32,
    p: Palette,
) {
    let font = display_font(21.0);
    let digits = ui
        .painter()
        .layout_no_wrap(number.to_owned(), font, on(accent));
    let (block, _) = ui.allocate_exact_size(
        vec2((digits.size().x + 18.0).max(50.0), 50.0),
        Sense::hover(),
    );
    ui.painter().rect_filled(block, 0, accent);
    let at = block.center() - digits.size() / 2.0;
    ui.painter().galley(at, digits, on(accent));
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(display(title, 24.0).color(p.text));
        ui.label(RichText::new(note).size(13.0).color(p.faint));
    });
}
pub(crate) fn hard_shadow(offset: i8, color: Color32) -> Shadow {
    Shadow {
        offset: [offset, offset],
        blur: 0,
        spread: 0,
        color,
    }
}
pub(crate) fn card(p: Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(2.0_f32, p.rule))
        .inner_margin(14)
}
pub(crate) fn modal_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(2.0_f32, p.line))
        .shadow(hard_shadow(10, MAGENTA))
        .inner_margin(MODAL_MARGIN)
}
const MODAL_MARGIN: i8 = 22;
/// What dims the page behind a dialog.
pub(crate) fn veil(p: Palette) -> Color32 {
    p.bg.gamma_multiply(0.88)
}
pub(crate) fn divider(ui: &mut Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(2.0_f32, p.rule));
}

/// A grid of bordered cells, each a label above a value.
pub(crate) fn facts(
    ui: &mut Ui,
    count: usize,
    columns: usize,
    height: f32,
    p: Palette,
    mut cell: impl FnMut(&mut Ui, usize),
) {
    let columns = columns.clamp(1, count.max(1));
    let rows = count.div_ceil(columns);
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), height * rows as f32),
        Sense::hover(),
    );
    ui.painter().rect_filled(r, 0, p.panel);
    let stroke = Stroke::new(2.0_f32, p.edge);
    let width = r.width() / columns as f32;
    for i in 0..count {
        let min = r.min + vec2((i % columns) as f32 * width, (i / columns) as f32 * height);
        let rect = Rect::from_min_size(min, vec2(width, height));
        if i % columns > 0 {
            ui.painter().vline(rect.left(), rect.y_range(), stroke);
        }
        if i >= columns {
            ui.painter().hline(rect.x_range(), rect.top(), stroke);
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("fact", i))
                .max_rect(rect.shrink2(vec2(14.0, 11.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        child.shrink_clip_rect(rect);
        cell(&mut child, i);
    }
    ui.painter().rect_stroke(r, 0, stroke, StrokeKind::Inside);
}
/// The usual content of a [`facts`] cell.
pub(crate) fn fact(ui: &mut Ui, label: &str, value: &str, p: Palette) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(RichText::new(label).size(12.5).color(p.muted));
    ui.add(Label::new(RichText::new(value).font(bold(17.0)).color(p.text)).truncate())
        .on_hover_text(value);
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ButtonKind {
    /// The loudest control: acid, display type, hard shadow.
    Primary,
    Secondary,
    Danger,
    /// Small mono switch used inside cards.
    Compact,
    /// Underlined mono link.
    Ghost,
}
impl ButtonKind {
    fn font(self) -> FontId {
        match self {
            Self::Primary | Self::Secondary | Self::Danger => display_font(13.5),
            Self::Compact | Self::Ghost => mono_bold(12.0),
        }
    }
    /// Padding on both sides together, and the depth of the hard shadow.
    fn metrics(self) -> (f32, f32) {
        match self {
            Self::Primary | Self::Secondary | Self::Danger => (34.0, 4.0),
            Self::Compact => (22.0, 3.0),
            Self::Ghost => (4.0, 0.0),
        }
    }
    fn label(self, text: &str) -> String {
        match self {
            Self::Compact | Self::Ghost => text.to_owned(),
            _ => text.to_uppercase(),
        }
    }
}
const BUTTON_ICON: f32 = 14.0;
const BUTTON_ICON_GAP: f32 = 8.0;
/// The space a button takes, for centering or reserving room.
pub(crate) fn button_width(ui: &Ui, text: &str, glyph: Option<Glyph>, kind: ButtonKind) -> f32 {
    let (padding, depth) = kind.metrics();
    let text = ui
        .painter()
        .layout_no_wrap(kind.label(text), kind.font(), INK)
        .size()
        .x;
    let icon = glyph.map_or(0.0, |_| BUTTON_ICON + BUTTON_ICON_GAP);
    text + icon + padding + depth
}
pub(crate) fn action(
    ui: &mut Ui,
    text: &str,
    glyph: Option<Glyph>,
    kind: ButtonKind,
    p: Palette,
) -> Response {
    let height = match kind {
        ButtonKind::Primary | ButtonKind::Secondary | ButtonKind::Danger => 42.0,
        ButtonKind::Compact => 35.0,
        ButtonKind::Ghost => 28.0,
    };
    action_sized(ui, text, glyph, kind, p, None, height)
}
/// `width` and `height` include the hard shadow.
pub(crate) fn action_sized(
    ui: &mut Ui,
    text: &str,
    glyph: Option<Glyph>,
    kind: ButtonKind,
    p: Palette,
    width: Option<f32>,
    height: f32,
) -> Response {
    let width = width.unwrap_or_else(|| button_width(ui, text, glyph, kind));
    let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    let hot = enabled && response.hovered();
    let (face, color) = match kind {
        ButtonKind::Ghost => {
            let color = if !enabled {
                mix(p.bg, p.text, 0.4)
            } else if hot {
                p.bg
            } else {
                p.text
            };
            if hot {
                ui.painter().rect_filled(r, 0, p.line);
            }
            ui.painter().hline(
                r.x_range(),
                r.bottom() - 1.0,
                Stroke::new(2.0_f32, if enabled { p.edge } else { p.rule }),
            );
            (r, color)
        }
        _ => {
            let (fill, border, brut) = match kind {
                ButtonKind::Primary => (ACID, INK, p.line),
                ButtonKind::Danger => (ALARM, INK, p.line),
                ButtonKind::Secondary if hot => (p.line, p.line, MAGENTA),
                ButtonKind::Secondary => (p.bg, p.line, MAGENTA),
                _ if hot => (ACID, if p.light { INK } else { ACID }, p.line),
                _ => (p.panel, p.line, if p.light { INK } else { ACID }),
            };
            let depth = kind.metrics().1;
            let face = stamp(ui, &response, r, depth, fill, border, brut, p);
            let color = if enabled {
                on(fill)
            } else {
                mix(p.bg, p.text, 0.5)
            };
            (face, color)
        }
    };
    let galley = ui
        .painter()
        .layout_no_wrap(kind.label(text), kind.font(), color);
    let icon_width = glyph.map_or(0.0, |_| BUTTON_ICON + BUTTON_ICON_GAP);
    let x = face.center().x - (galley.size().x + icon_width) / 2.0;
    if let Some(g) = glyph {
        icon(
            ui.painter(),
            Rect::from_min_size(
                pos2(x, face.center().y - BUTTON_ICON / 2.0),
                Vec2::splat(BUTTON_ICON),
            ),
            g,
            color,
        );
    }
    let y = face.center().y
        - match kind {
            ButtonKind::Compact | ButtonKind::Ghost => galley.size().y / 2.0,
            _ => cap_center(&galley, kind.font().size),
        };
    ui.painter().galley(pos2(x + icon_width, y), galley, color);
    focus_ring(ui, &response, face, p);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
/// Distance from the top of a one-line display galley to the middle of its capitals.
fn cap_center(galley: &Galley, size: f32) -> f32 {
    galley.rows.first().map_or(galley.size().y / 2.0, |row| {
        let baseline = row.glyphs.first().map_or(size, |g| g.pos.y);
        row.pos.y + baseline - size * CAP_HEIGHT / 2.0
    })
}
/// Paints a control like a stamp: it lifts off its hard shadow on hover and slams
/// flat when pressed. Returns where the face is now.
#[allow(clippy::too_many_arguments)]
fn stamp(
    ui: &Ui,
    response: &Response,
    r: Rect,
    depth: f32,
    fill: Color32,
    border: Color32,
    brut: Color32,
    p: Palette,
) -> Rect {
    let rest = Rect::from_min_size(r.min, r.size() - Vec2::splat(depth));
    if !ui.is_enabled() {
        ui.painter().rect(
            rest,
            0,
            p.raised,
            Stroke::new(2.0_f32, p.rule),
            StrokeKind::Inside,
        );
        return rest;
    }
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("lift"), response.hovered(), 0.09);
    let still = crate::platform::reduce_motion();
    let face = if response.is_pointer_button_down_on() {
        rest.translate(Vec2::splat(depth))
    } else {
        ui.painter()
            .rect_filled(rest.translate(Vec2::splat(depth)), 0, brut);
        rest.translate(Vec2::splat(if still { 0.0 } else { -hover * depth / 2.0 }))
    };
    ui.painter().rect(
        face,
        0,
        fill,
        Stroke::new(2.0_f32, border),
        StrokeKind::Inside,
    );
    face
}
fn focus_ring(ui: &Ui, response: &Response, r: Rect, p: Palette) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.0),
            0,
            Stroke::new(3.0_f32, p.focus),
            StrokeKind::Outside,
        );
    }
}
pub(crate) fn primary(ui: &mut Ui, text: &str, g: Option<Glyph>) -> Response {
    let p = Palette::of(ui);
    action(ui, text, g, ButtonKind::Primary, p)
}
pub(crate) fn secondary(ui: &mut Ui, text: &str, g: Option<Glyph>, p: Palette) -> Response {
    action(ui, text, g, ButtonKind::Secondary, p)
}
pub(crate) fn compact(ui: &mut Ui, text: &str, g: Option<Glyph>, p: Palette) -> Response {
    action(ui, text, g, ButtonKind::Compact, p)
}
pub(crate) fn ghost(ui: &mut Ui, text: &str, g: Option<Glyph>, p: Palette) -> Response {
    action(ui, text, g, ButtonKind::Ghost, p)
}
/// Side length of an [`icon_button`], including its hard shadow.
pub(crate) const ICON_BUTTON: f32 = 37.0;
pub(crate) fn icon_button(ui: &mut Ui, g: Glyph, tip: &str, p: Palette) -> Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, tip));
    let danger = matches!(g, Glyph::Trash | Glyph::Close);
    let hot = enabled && response.hovered();
    let (fill, border, brut) = match (danger, hot) {
        (true, true) => (ALARM, ALARM, p.line),
        (true, false) => (p.panel, p.line, ALARM),
        (false, true) => (p.line, p.line, VOLT),
        (false, false) => (p.panel, p.line, VOLT),
    };
    let face = stamp(ui, &response, r, 3.0, fill, border, brut, p);
    icon(
        ui.painter(),
        Rect::from_center_size(
            face.center(),
            Vec2::splat(if g.solid() { 18.0 } else { 15.0 }),
        ),
        g,
        if enabled {
            on(fill)
        } else {
            mix(p.bg, p.text, 0.4)
        },
    );
    focus_ring(ui, &response, face, p);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}
/// A solid label, such as a source name.
pub(crate) fn badge(ui: &mut Ui, label: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), mono_bold(11.0), on(color));
    let (r, response) = ui.allocate_exact_size(vec2(galley.size().x + 14.0, 21.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, label));
    ui.painter().rect_filled(r, 0, color);
    ui.painter()
        .galley(r.center() - galley.size() / 2.0, galley, on(color));
}
/// A bordered beacon, like the station's "On air" light.
pub(crate) fn status_pill(ui: &mut Ui, label: &str, color: Color32, p: Palette) -> Response {
    let mut chars = label.chars();
    let label: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    let color = p.tone(color);
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), mono_bold(12.0), color);
    let (r, response) = ui.allocate_exact_size(vec2(galley.size().x + 34.0, 28.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    ui.painter()
        .rect_stroke(r, 0, Stroke::new(2.0_f32, color), StrokeKind::Inside);
    beacon(ui.painter(), pos2(r.left() + 14.0, r.center().y), color);
    ui.painter().galley(
        pos2(r.left() + 25.0, r.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response
}
/// The square light in front of a status.
pub(crate) fn beacon(painter: &Painter, center: Pos2, color: Color32) {
    painter.rect_filled(Rect::from_center_size(center, Vec2::splat(8.0)), 0, color);
}
pub(crate) fn progress(ui: &mut Ui, fraction: f32, color: Color32, height: f32, p: Palette) {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    response.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::ProgressIndicator,
            true,
            format!("{:.0}% complete", fraction * 100.0),
        )
    });
    ui.painter().rect_filled(r, 0, p.rule);
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let width = (r.width() * fraction).max(2.0);
        ui.painter()
            .rect_filled(Rect::from_min_size(r.min, vec2(width, height)), 0, color);
    }
}
/// Recent values as solid bars, scaled to the largest one.
pub(crate) fn sparkline(
    painter: &Painter,
    r: Rect,
    values: &[f64],
    capacity: usize,
    color: Color32,
) {
    let max = values.iter().copied().fold(0.0_f64, f64::max);
    if max <= 0.0 || capacity == 0 {
        return;
    }
    let step = r.width() / capacity as f32;
    let start = r.right() - values.len() as f32 * step;
    for (i, value) in values.iter().enumerate() {
        let height = (value / max) as f32 * r.height();
        let x = start + i as f32 * step;
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x, r.bottom() - height),
                pos2(x + (step - 1.0).max(1.0), r.bottom()),
            ),
            0,
            color,
        );
    }
}
/// A full-height header tab.
pub(crate) fn nav(ui: &mut Ui, label: &str, active: bool, accent: Color32, p: Palette) -> bool {
    let height = ui.available_height();
    tab(ui, label, active, accent, mono_bold(14.0), height, p)
}
/// One option in a rail between two rules, like the site's genre rail.
pub(crate) fn rail_tab(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
    p: Palette,
) -> bool {
    tab(ui, label, active, accent, mono_bold(13.0), 44.0, p)
}
/// One of a row of joined, bordered switches.
pub(crate) fn segment(
    ui: &mut Ui,
    label: &str,
    active: bool,
    glyph: Option<Glyph>,
    p: Palette,
    width: f32,
) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(width, 42.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), active, label)
    });
    let hot = ui.is_enabled() && response.hovered();
    let (fill, border) = if active {
        (ACID, if p.light { INK } else { ACID })
    } else if hot {
        (p.line, p.line)
    } else {
        (p.bg, p.edge)
    };
    ui.painter()
        .rect(r, 0, fill, Stroke::new(2.0_f32, border), StrokeKind::Inside);
    let color = if ui.is_enabled() {
        on(fill)
    } else {
        mix(fill, on(fill), 0.5)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), mono_bold(13.0), color);
    let icon_width = glyph.map_or(0.0, |_| BUTTON_ICON + BUTTON_ICON_GAP);
    let x = r.center().x - (galley.size().x + icon_width) / 2.0;
    if let Some(g) = glyph {
        icon(
            ui.painter(),
            Rect::from_min_size(
                pos2(x, r.center().y - BUTTON_ICON / 2.0),
                Vec2::splat(BUTTON_ICON),
            ),
            g,
            color,
        );
    }
    let at = pos2(x + icon_width, r.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    inner_focus(ui, &response, r, fill, p);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn tab(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
    font: FontId,
    height: f32,
    p: Palette,
) -> bool {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text);
    let (r, response) = ui.allocate_exact_size(vec2(text.size().x + 28.0, height), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), active, label)
    });
    let color = if active {
        ui.painter().rect_filled(r, 0, accent);
        on(accent)
    } else if response.hovered() {
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), r.max),
            0,
            accent,
        );
        p.tone(accent)
    } else {
        p.text
    };
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, font, color);
    inner_focus(ui, &response, r, if active { accent } else { p.bg }, p);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
/// The focus ring of controls that touch their neighbours. It turns to ink on
/// loud fills, where the usual colour would vanish.
fn inner_focus(ui: &Ui, response: &Response, r: Rect, fill: Color32, p: Palette) {
    if response.has_focus() {
        let color = if fill == p.bg { p.focus } else { on(fill) };
        ui.painter().rect_stroke(
            r.shrink(4.0),
            0,
            Stroke::new(3.0_f32, color),
            StrokeKind::Inside,
        );
    }
}
/// A square block with a glyph in it.
pub(crate) fn icon_badge(ui: &mut Ui, g: Glyph, color: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter().rect_filled(r, 0, color);
    icon(ui.painter(), r.shrink(size * 0.27), g, on(color));
}
/// A bordered text field that lights up and casts a shadow while focused.
pub(crate) fn field(
    ui: &mut Ui,
    edit: TextEdit<'_>,
    glyph: Option<Glyph>,
    size: Vec2,
    p: Palette,
) -> Response {
    let back = ui.painter().add(Shape::Noop);
    let multiline = size.y > 60.0;
    let response = ui.add_sized(
        size,
        edit.frame(false)
            .text_color(p.text)
            .min_size(size)
            .vertical_align(if multiline { Align::Min } else { Align::Center })
            .margin(Margin {
                left: if glyph.is_some() { 38 } else { 12 },
                right: if glyph.is_some() { 38 } else { 12 },
                top: if multiline { 10 } else { 0 },
                bottom: if multiline { 10 } else { 0 },
            }),
    );
    let focused = response.has_focus();
    let border = if focused {
        p.focus
    } else if response.hovered() {
        p.line
    } else {
        p.edge
    };
    let r = Rect::from_min_size(response.rect.min, size.max(response.rect.size()));
    let mut shapes = Vec::with_capacity(2);
    if focused {
        shapes.push(Shape::rect_filled(
            r.translate(Vec2::splat(4.0)),
            0,
            p.focus,
        ));
    }
    shapes.push(
        epaint::RectShape::new(
            r,
            0,
            p.panel,
            Stroke::new(2.0_f32, border),
            StrokeKind::Inside,
        )
        .into(),
    );
    ui.painter().set(back, Shape::Vec(shapes));
    if let Some(g) = glyph {
        icon(
            ui.painter(),
            Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), Vec2::splat(16.0)),
            g,
            if focused { p.tone(p.focus) } else { p.muted },
        );
    }
    response
}
/// The control at the right end of a [`field`]: its shortcut while empty, else a
/// clear button. Returns whether it was pressed.
pub(crate) fn field_end(
    ui: &mut Ui,
    r: Rect,
    shortcut: &str,
    empty: bool,
    name: &str,
    p: Palette,
) -> bool {
    if empty {
        let galley =
            ui.painter()
                .layout_no_wrap(shortcut.to_owned(), FontId::monospace(11.0), p.muted);
        let key = Rect::from_center_size(
            pos2(r.right() - 14.0 - galley.size().x / 2.0, r.center().y),
            galley.size() + vec2(8.0, 3.0),
        );
        ui.painter()
            .rect_stroke(key, 0, Stroke::new(1.0_f32, p.edge), StrokeKind::Inside);
        ui.painter()
            .galley(key.center() - galley.size() / 2.0, galley, p.muted);
        return false;
    }
    let hit = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(30.0, 30.0));
    let clear = ui
        .interact(hit, Id::new(name), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    clear.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    let lit = clear.hovered() || clear.has_focus();
    icon(
        ui.painter(),
        hit.shrink(8.0),
        Glyph::Close,
        if lit { p.tone(p.focus) } else { p.muted },
    );
    clear.clicked()
}
/// Text in a fixed box: `rows` lines at most, the full text on hover.
pub(crate) fn clipped_text(
    ui: &mut Ui,
    text: &str,
    font: FontId,
    color: Color32,
    rows: usize,
    height: f32,
) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let upper = font.family == FontFamily::Name(DISPLAY.into());
    let shown = if upper {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut job = text::LayoutJob::simple(shown, font, color, r.width());
    job.wrap.max_rows = rows;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(r.min, galley, color);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, ui.is_enabled(), text));
    response.on_hover_text(text)
}
pub(crate) fn value_row(ui: &mut Ui, label: &str, value: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        ui.label(RichText::new(label).size(13.0).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(value).font(mono_bold(12.0)).color(p.text)).truncate())
                .on_hover_text(value);
        });
    });
}
/// A bordered message in an accent colour.
pub(crate) fn alert(ui: &mut Ui, text: &str, glyph: Glyph, color: Color32, p: Palette) {
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(2.0_f32, color))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icon(ui.painter(), r, glyph, p.tone(color));
                ui.add(Label::new(RichText::new(text).size(13.0).color(p.text)).wrap());
            });
        });
}
/// A dashed outline, for drop zones.
pub(crate) fn dashed_outline(painter: &Painter, r: Rect, stroke: Stroke) {
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    painter.extend(Shape::dashed_line(&corners, stroke, 10.0, 7.0));
}

pub(crate) fn status_color(t: &crate::model::Torrent) -> Color32 {
    match t.status() {
        "downloading" => ACID,
        "seeding" => MAGENTA,
        "metadata" | "checking" => VOLT,
        "error" => ALARM,
        _ => PAPER,
    }
}

/// The title bar of a dialog, closed off by a rule. Returns whether to close.
pub(crate) fn dialog_header(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    glyph: Glyph,
    color: Color32,
    p: Palette,
    close_enabled: bool,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let bar = r.translate(vec2(0.0, -8.0));
    let tile = Rect::from_min_size(bar.min + vec2(0.0, 1.0), vec2(36.0, 36.0));
    ui.painter().rect_filled(tile, 0, color);
    icon(ui.painter(), tile.shrink(10.0), glyph, on(color));
    let mut text = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                bar.min + vec2(50.0, 0.0),
                bar.max - vec2(50.0, 0.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    text.add(Label::new(display(title, 20.0).color(p.text)).truncate());
    let close_rect = Rect::from_min_size(
        pos2(bar.right() - ICON_BUTTON, bar.top() + 1.0),
        Vec2::splat(ICON_BUTTON),
    );
    let mut close = ui.new_child(
        UiBuilder::new()
            .max_rect(close_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    let closed = close
        .add_enabled_ui(close_enabled, |ui| {
            icon_button(ui, Glyph::Close, "Close dialog", p).clicked()
        })
        .inner;
    ui.painter().hline(
        r.x_range().expand(f32::from(MODAL_MARGIN)),
        bar.bottom() + 6.0,
        Stroke::new(2.0_f32, p.line),
    );
    ui.add_space(4.0);
    ui.label(RichText::new(subtitle).size(13.5).color(p.muted));
    closed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_labels_match_mac_and_windows_keyboard_input() {
        use eframe::egui::os::OperatingSystem;

        for os in [OperatingSystem::Mac, OperatingSystem::Windows] {
            let ctx = Context::default();
            ctx.set_os(os);
            let modifiers = Modifiers {
                command: true,
                ctrl: os == OperatingSystem::Windows,
                mac_cmd: os == OperatingSystem::Mac,
                ..Default::default()
            };
            let _ = ctx.run(
                RawInput {
                    modifiers,
                    events: vec![Event::Key {
                        key: Key::K,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    let label = command_shortcut(ctx, Key::K);
                    if os == OperatingSystem::Windows {
                        assert_eq!(label, "Ctrl+K");
                        assert_eq!(command_shortcut(ctx, Key::Enter), "Ctrl+Enter");
                    } else {
                        assert!(label.contains('⌘') || label.contains("Cmd"));
                        assert!(!label.contains("Ctrl"));
                        assert!(command_shortcut(ctx, Key::Enter).ends_with('↵'));
                    }
                    assert!(ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)));
                },
            );
        }
    }

    #[test]
    fn modal_header_and_controls_fit_small_windows() {
        for size in [vec2(820.0, 548.0), vec2(1280.0, 788.0)] {
            let ctx = Context::default();
            ctx.set_fonts(fonts());
            let p = Palette::new(false);
            let mut bounds = Rect::NOTHING;
            for _ in 0..3 {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| {
                        let response = Modal::new(Id::new("layout-regression"))
                            .frame(modal_frame(p))
                            .show(ctx, |ui| {
                                ui.set_width(480.0);
                                dialog_header(
                                    ui,
                                    "Add a torrent",
                                    "Start with a magnet link or a torrent file.",
                                    Glyph::Magnet,
                                    ACID,
                                    p,
                                    true,
                                );
                                ui.add_space(12.0);
                                let mut text = String::new();
                                ui.add_sized(
                                    [ui.available_width(), 104.0],
                                    TextEdit::multiline(&mut text),
                                );
                                ui.horizontal(|ui| {
                                    secondary(ui, "Cancel", None, p);
                                    primary(ui, "Add torrent", Some(Glyph::Plus));
                                });
                                ui.min_rect()
                            });
                        bounds = response.inner;
                    },
                );
            }
            assert!(
                bounds.height() < 300.0,
                "Header expanded the dialog: {bounds:?}"
            );
            assert!(
                bounds.top() >= 0.0 && bounds.bottom() <= size.y,
                "Dialog controls exceed the viewport: {bounds:?}"
            );
        }
    }

    #[test]
    fn display_family_always_has_fallback_fonts() {
        // Rendering a missing font family panics, so the display family must
        // exist and resolve even when no system face could be loaded.
        let fonts = fonts();
        let display = fonts
            .families
            .get(&FontFamily::Name(DISPLAY.into()))
            .expect("fonts() registers the display family");
        let proportional = &fonts.families[&FontFamily::Proportional];
        assert!(proportional.iter().all(|name| display.contains(name)));
        assert!(
            display
                .iter()
                .all(|name| fonts.font_data.contains_key(name))
        );
    }

    #[test]
    fn custom_button_clicks_and_disabled_state() {
        for enabled in [true, false] {
            let ctx = Context::default();
            ctx.set_fonts(fonts());
            let p = Palette::new(false);
            let mut rect = Rect::NOTHING;
            let mut clicked = false;
            let draw = |ctx: &Context, rect: &mut Rect, clicked: &mut bool| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        let response =
                            action(ui, "Add torrent", Some(Glyph::Plus), ButtonKind::Primary, p);
                        *rect = response.rect;
                        *clicked = response.clicked();
                    });
                });
            };
            let raw = || RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(820.0, 548.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw(), |ctx| draw(ctx, &mut rect, &mut clicked));
            let center = rect.center();
            for pressed in [true, false] {
                let mut input = raw();
                input.events = vec![
                    Event::PointerMoved(center),
                    Event::PointerButton {
                        pos: center,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ];
                let _ = ctx.run(input, |ctx| draw(ctx, &mut rect, &mut clicked));
            }
            assert_eq!(clicked, enabled, "Disabled controls must not submit");
            assert!(rect.height() >= 32.0);
        }
    }
}
