//! Palette, type sizes and the small drawn widgets. Every grey has equal red, green and blue: the program is drawn on
//! the very screen being calibrated, so its own colours must not fool the eye. One blue accent. No warning colour.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub page: Color32,
    pub raised: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub bad: Color32,
}

const fn g(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

pub const LIGHT: Palette = Palette {
    page: g(0xfa),
    raised: g(0xf0),
    hairline: g(0xe0),
    text: g(0x17),
    text2: g(0x52),
    text3: g(0x6b),
    accent: Color32::from_rgb(0x1d, 0x5f, 0xbf),
    on_accent: g(0xff),
    good: Color32::from_rgb(0x1a, 0x7f, 0x4b),
    bad: Color32::from_rgb(0xc6, 0x28, 0x28),
};

pub const DARK: Palette = Palette {
    page: g(0x14),
    raised: g(0x22),
    hairline: g(0x2e),
    text: g(0xed),
    text2: g(0xa3),
    text3: g(0x8a),
    accent: Color32::from_rgb(0x6e, 0xa8, 0xfe),
    on_accent: g(0x0f),
    good: Color32::from_rgb(0x4c, 0xc3, 0x8a),
    bad: Color32::from_rgb(0xe5, 0x48, 0x4d),
};

pub fn palette(dark: bool) -> Palette {
    if dark { DARK } else { LIGHT }
}

pub fn palette_of(ui: &Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

/// Set the visuals and type sizes for the chosen palette.
pub fn apply(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        apply_visuals(ctx, theme, dark);
    }
    set_type(ctx);
}

fn apply_visuals(ctx: &egui::Context, theme: egui::Theme, dark: bool) {
    let p = palette(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.page;
    v.window_fill = p.page;
    v.extreme_bg_color = p.raised;
    v.faint_bg_color = p.raised;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);
    let r = CornerRadius::same(8);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
        w.bg_stroke = Stroke::new(1.0, p.hairline);
        w.fg_stroke = Stroke::new(1.0, p.text);
    }
    v.widgets.noninteractive.bg_fill = p.page;
    v.widgets.inactive.bg_fill = p.raised;
    v.widgets.inactive.weak_bg_fill = p.raised;
    v.widgets.hovered.bg_fill = p.hairline;
    v.widgets.hovered.weak_bg_fill = p.hairline;
    v.widgets.active.bg_fill = p.hairline;
    v.widgets.active.weak_bg_fill = p.hairline;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_visuals_of(theme, v);
}

fn set_type(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        use FontFamily::Proportional as P;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(32.0, P)),
            (TextStyle::Body, FontId::new(18.0, P)),
            (TextStyle::Button, FontId::new(17.0, P)),
            (TextStyle::Small, FontId::new(15.0, P)),
            (
                TextStyle::Monospace,
                FontId::new(16.0, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(20.0, 11.0);
        s.spacing.interact_size.y = 44.0;
        s.visuals.widgets.inactive.expansion = 0.0;
    });
}

// ---- text helpers ---------------------------------------------------------------------------------------------

pub fn title(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(text).size(32.0).strong());
    ui.add_space(8.0);
}

pub fn body(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(18.0));
}

pub fn quiet(ui: &mut Ui, text: &str) {
    let p = palette_of(ui);
    ui.label(egui::RichText::new(text).size(15.0).color(p.text2));
}

pub fn meta(ui: &mut Ui, text: &str) {
    let p = palette_of(ui);
    ui.label(egui::RichText::new(text).size(15.0).color(p.text3));
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(text).size(20.0).strong());
}

/// Icons are drawn, not typed: the built-in fonts lack the tick and warning glyphs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Tick,
    Cross,
    Warn,
    ChevronRight,
    ChevronDown,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: Icon, color: Color32) {
    let at = |x: f32, y: f32| {
        pos2(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    let s = Stroke::new(2.2, color);
    let line = |pts: &[egui::Pos2], closed: bool| {
        painter.add(if closed {
            egui::Shape::closed_line(pts.to_vec(), Stroke::new(1.8, color))
        } else {
            egui::Shape::line(pts.to_vec(), s)
        });
    };
    match kind {
        Icon::Tick => line(&[at(0.18, 0.55), at(0.42, 0.78), at(0.84, 0.26)], false),
        Icon::Cross => {
            line(&[at(0.22, 0.22), at(0.78, 0.78)], false);
            line(&[at(0.78, 0.22), at(0.22, 0.78)], false);
        }
        Icon::Warn => {
            line(&[at(0.5, 0.1), at(0.94, 0.88), at(0.06, 0.88)], true);
            line(&[at(0.5, 0.38), at(0.5, 0.62)], false);
            painter.circle_filled(at(0.5, 0.76), 1.4, color);
        }
        Icon::ChevronRight => line(&[at(0.35, 0.2), at(0.68, 0.5), at(0.35, 0.8)], false),
        Icon::ChevronDown => line(&[at(0.2, 0.35), at(0.5, 0.68), at(0.8, 0.35)], false),
    }
}

/// A 20-point icon in the flow of a row.
pub fn icon(ui: &mut Ui, kind: Icon, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    paint_icon(ui.painter(), rect, kind, color);
}

/// A tick or cross in green or red, with the words beside it (never colour alone).
pub fn status(ui: &mut Ui, ok: bool, text: &str) {
    let p = palette_of(ui);
    let (kind, col) = if ok {
        (Icon::Tick, p.good)
    } else {
        (Icon::Cross, p.bad)
    };
    ui.horizontal_wrapped(|ui| {
        icon(ui, kind, col);
        ui.label(egui::RichText::new(text).size(18.0));
    });
}

/// A quiet button that opens and closes a part of the screen.
pub fn disclosure(ui: &mut Ui, open: bool, text: &str) -> Response {
    let p = palette_of(ui);
    ui.horizontal(|ui| {
        icon(
            ui,
            if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            p.text2,
        );
        text_button(ui, text)
    })
    .inner
}

/// A hairline box with an icon and a bold first line. The only way warnings are shown; they have no colour of their own.
pub fn callout(ui: &mut Ui, first: &str, rest: &str) {
    let p = palette_of(ui);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, p.text3))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                icon(ui, Icon::Warn, p.text);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(first).size(18.0).strong());
                    if !rest.is_empty() {
                        ui.label(egui::RichText::new(rest).size(16.0).color(p.text2));
                    }
                });
            });
        });
    ui.add_space(4.0);
}

// ---- widgets --------------------------------------------------------------------------------------------------

pub fn hairline(ui: &mut Ui) {
    let p = palette_of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.hairline);
}

/// A 64-high row the whole of which is clickable, with a radio mark, a label and one line of description.
pub fn choice_row(ui: &mut Ui, selected: bool, label: &str, desc: &str) -> Response {
    let p = palette_of(ui);
    let h = if desc.is_empty() { 52.0 } else { 68.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let painter = ui.painter();
    if selected || resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, p.accent),
            StrokeKind::Inside,
        );
    }
    let c = pos2(rect.left() + 24.0, rect.center().y);
    painter.circle_stroke(
        c,
        10.0,
        Stroke::new(1.5, if selected { p.accent } else { p.text3 }),
    );
    if selected {
        painter.circle_filled(c, 5.5, p.accent);
    }
    let x = rect.left() + 48.0;
    if desc.is_empty() {
        painter.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(18.0),
            p.text,
        );
    } else {
        painter.text(
            pos2(x, rect.top() + 10.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(18.0),
            p.text,
        );
        let galley = painter.layout(
            desc.to_string(),
            FontId::proportional(15.0),
            p.text2,
            rect.width() - 64.0,
        );
        painter.galley(pos2(x, rect.top() + 36.0), galley, p.text2);
    }
    resp
}

/// A choice row with a tick box instead of a radio mark.
pub fn tick_row(ui: &mut Ui, ticked: &mut bool, label: &str, desc: &str) -> Response {
    let p = palette_of(ui);
    let h = if desc.is_empty() { 52.0 } else { 68.0 };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if resp.clicked() {
        *ticked = !*ticked;
        resp.mark_changed();
    }
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    let b = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(22.0));
    painter.rect_stroke(
        b,
        CornerRadius::same(4),
        Stroke::new(1.5, if *ticked { p.accent } else { p.text3 }),
        StrokeKind::Inside,
    );
    if *ticked {
        painter.rect_filled(b, CornerRadius::same(4), p.accent);
        paint_icon(painter, b, Icon::Tick, p.on_accent);
    }
    let x = rect.left() + 48.0;
    if desc.is_empty() {
        painter.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(18.0),
            p.text,
        );
    } else {
        painter.text(
            pos2(x, rect.top() + 10.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(18.0),
            p.text,
        );
        let galley = painter.layout(
            desc.to_string(),
            FontId::proportional(15.0),
            p.text2,
            rect.width() - 64.0,
        );
        painter.galley(pos2(x, rect.top() + 36.0), galley, p.text2);
    }
    resp
}

/// A row the whole of which is clickable that does something (not a choice): a bold label, a description that wraps, a
/// chevron at the right. The height follows the wrapped text, so a long line on a phone is not cut off.
pub fn action_row(ui: &mut Ui, label: &str, desc: &str, enabled: bool) -> Response {
    let p = palette_of(ui);
    let w = ui.available_width();
    let galley = (!desc.is_empty()).then(|| {
        ui.painter().layout(
            desc.to_string(),
            FontId::proportional(15.0),
            p.text2,
            (w - 64.0).max(80.0),
        )
    });
    let ink = if enabled { p.text } else { p.text3 };
    let name = ui.painter().layout(
        label.to_string(),
        FontId::proportional(18.0),
        ink,
        (w - 64.0).max(80.0),
    );
    let name_h = name.size().y;
    let h = 14.0 + name_h + galley.as_ref().map_or(0.0, |g| g.size().y + 4.0) + 12.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h.max(52.0)), sense);
    let painter = ui.painter();
    if enabled && resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, p.accent),
            StrokeKind::Inside,
        );
    }
    painter.galley(pos2(rect.left() + 16.0, rect.top() + 14.0), name, ink);
    if let Some(g) = galley {
        painter.galley(
            pos2(rect.left() + 16.0, rect.top() + 14.0 + name_h + 4.0),
            g,
            p.text2,
        );
    }
    let chev = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(16.0, 16.0));
    paint_icon(painter, chev, Icon::ChevronRight, p.text2);
    resp
}

/// Label on the left, value at the right edge, one quiet line under it.
pub fn value_row(ui: &mut Ui, label: &str, value: &str, desc: &str) {
    let p = palette_of(ui);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(18.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .size(16.0)
                    .family(FontFamily::Monospace),
            );
        });
    });
    if !desc.is_empty() {
        ui.label(egui::RichText::new(desc).size(15.0).color(p.text2));
    }
    ui.add_space(4.0);
    hairline(ui);
    ui.add_space(4.0);
}

/// A thin progress bar. `fraction` is smoothed over 200 ms (not at all when `calm` is on).
pub fn progress_bar(ui: &mut Ui, id: &str, fraction: f32) {
    let p = palette_of(ui);
    let shown =
        ui.ctx()
            .animate_value_with_time(egui::Id::unique(id), fraction.clamp(0.0, 1.0), 0.2);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.hairline);
    let mut f = rect;
    f.set_width(rect.width() * shown);
    ui.painter().rect_filled(f, CornerRadius::same(3), p.accent);
}

/// A horizontal gauge: the goal band, a marker for the reading, three words beneath.
pub fn gauge(ui: &mut Ui, id: &str, reading: f64, goal: f64, band_pct: f64, words: [&str; 3]) {
    let p = palette_of(ui);
    let (lo, hi) = (goal * 0.5, goal * 1.5);
    let at = |v: f64| ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 8.0));
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(4), p.hairline);
    let band = Rect::from_min_max(
        pos2(
            track.left() + track.width() * at(goal * (1.0 - band_pct / 100.0)),
            track.top(),
        ),
        pos2(
            track.left() + track.width() * at(goal * (1.0 + band_pct / 100.0)),
            track.bottom(),
        ),
    );
    painter.rect_filled(band, CornerRadius::same(4), p.accent.gamma_multiply(0.35));
    let m = ui
        .ctx()
        .animate_value_with_time(egui::Id::unique(id), at(reading), 0.15);
    let x = track.left() + track.width() * m;
    ui.painter().line_segment(
        [pos2(x, rect.top()), pos2(x, rect.bottom())],
        Stroke::new(3.0, p.text),
    );
    ui.horizontal(|ui| {
        let w = ui.available_width() / 3.0;
        for (i, t) in words.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(w - 4.0, 20.0), Sense::hover());
            let (al, px) = match i {
                0 => (Align2::LEFT_CENTER, r.left()),
                1 => (Align2::CENTER_CENTER, r.center().x),
                _ => (Align2::RIGHT_CENTER, r.right()),
            };
            ui.painter().text(
                pos2(px, r.center().y),
                al,
                *t,
                FontId::proportional(15.0),
                p.text2,
            );
        }
    });
}

/// The white target: rings around the goal (D65 or a reference white) and a dot where the screen's white sits now,
/// with a faint trail of earlier readings. Positions are u'v' distances; the edge of the picture is 0.02.
pub fn white_target(
    ui: &mut Ui,
    size: f32,
    goal_uv: [f64; 2],
    now: Option<[f64; 2]>,
    trail: &[[f64; 2]],
    ring: f64,
) {
    let p = palette_of(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    let r = size / 2.0 - 2.0;
    let scale = f64::from(r) / 0.02;
    let painter = ui.painter();
    painter.circle_stroke(c, r, Stroke::new(1.0, p.hairline));
    painter.circle_stroke(c, (ring * 2.0 * scale) as f32, Stroke::new(1.0, p.hairline));
    painter.line_segment(
        [pos2(rect.left(), c.y), pos2(rect.right(), c.y)],
        Stroke::new(1.0, p.hairline),
    );
    painter.line_segment(
        [pos2(c.x, rect.top()), pos2(c.x, rect.bottom())],
        Stroke::new(1.0, p.hairline),
    );
    painter.circle_stroke(c, (ring * scale) as f32, Stroke::new(2.0, p.accent));
    let at = |uv: [f64; 2]| {
        let dx = ((uv[0] - goal_uv[0]) * scale).clamp(-f64::from(r), f64::from(r)) as f32;
        let dy = (-(uv[1] - goal_uv[1]) * scale).clamp(-f64::from(r), f64::from(r)) as f32;
        pos2(c.x + dx, c.y + dy)
    };
    for (i, t) in trail.iter().enumerate() {
        let a = (i + 1) as f32 / (trail.len() + 1) as f32;
        painter.circle_filled(at(*t), 3.0, p.text3.gamma_multiply(a * 0.6));
    }
    painter.circle_filled(c, 2.5, p.accent);
    if let Some(n) = now {
        painter.circle_filled(at(n), 7.0, p.text);
    }
}

// ---- buttons --------------------------------------------------------------------------------------------------

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let p = palette_of(ui);
    let b = egui::Button::new(
        egui::RichText::new(text)
            .size(17.0)
            .strong()
            .color(p.on_accent),
    )
    .fill(if enabled { p.accent } else { p.text3 })
    .min_size(vec2(120.0, 44.0));
    ui.add_enabled(enabled, b)
}

pub fn secondary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).size(17.0)).min_size(vec2(100.0, 44.0)),
    )
}

pub fn text_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette_of(ui);
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(17.0).color(p.text2))
            .frame(false)
            .min_size(vec2(60.0, 44.0)),
    )
}
