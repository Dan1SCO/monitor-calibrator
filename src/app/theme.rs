//! Palette, type and drawn widgets; every grey is neutral, since the program is drawn on the screen being calibrated.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, emath::GuiRounding as _, pos2, vec2,
};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub struct Palette {
    pub page: Color32,
    pub raised: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_down: Color32,
    pub on_accent: Color32,
    /// A pressed secondary button.
    pub pressed: Color32,
    /// Control edges: 3:1 against the page (WCAG 1.4.11).
    pub edge: Color32,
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
    accent_hover: Color32::from_rgb(0x18, 0x52, 0xa6),
    accent_down: Color32::from_rgb(0x14, 0x46, 0x8e),
    on_accent: g(0xff),
    pressed: g(0xd6),
    edge: g(0x8c),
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
    accent_hover: Color32::from_rgb(0x8a, 0xb9, 0xfe),
    accent_down: Color32::from_rgb(0x5a, 0x94, 0xea),
    on_accent: g(0x0f),
    pressed: g(0x3a),
    edge: g(0x6e),
    good: Color32::from_rgb(0x4c, 0xc3, 0x8a),
    bad: Color32::from_rgb(0xe5, 0x48, 0x4d),
};

#[derive(Clone, Deserialize)]
struct FontFile {
    path: String,
    wght: Option<f32>,
}

#[derive(Clone, Default, Deserialize)]
struct FontSet {
    #[serde(default)]
    regular: Vec<FontFile>,
    #[serde(default)]
    semibold: Vec<FontFile>,
    #[serde(default)]
    mono: Vec<FontFile>,
}

#[derive(Clone, Copy, Deserialize)]
struct Render {
    hinting: bool,
    subpixel_binning: bool,
    full_hinting: bool,
}

/// The type scale in points.
#[derive(Clone, Copy, Deserialize)]
pub struct Type {
    pub title: f32,
    pub section: f32,
    pub body: f32,
    pub small: f32,
    pub button: f32,
    pub mono: f32,
    pub figure: f32,
    pub metric: f32,
}

const DEFAULT_TYPE: Type = Type {
    title: 26.0,
    section: 18.0,
    body: 16.0,
    small: 14.0,
    button: 15.0,
    mono: 14.0,
    figure: 44.0,
    metric: 28.0,
};

#[derive(Clone, Deserialize)]
struct Look {
    #[serde(default)]
    fonts: std::collections::BTreeMap<String, FontSet>,
    render: Render,
    #[serde(rename = "type")]
    ty: Type,
}

fn look() -> Option<&'static Look> {
    static LOOK: OnceLock<Option<Look>> = OnceLock::new();
    LOOK.get_or_init(|| {
        crate::data::read_toml(&crate::paths::data_dir().join("ui").join("look.toml")).ok()
    })
    .as_ref()
}

/// The type scale (the built-in one when look.toml cannot be read).
pub fn ty() -> Type {
    look().map_or(DEFAULT_TYPE, |l| l.ty)
}

/// The semibold family: headings, labels of rows and the primary button. Falls back to the regular face.
pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// `RichText::strong()` in egui only changes the colour; this sets the weight.
pub trait Semibold {
    fn semibold(self) -> Self;
}

impl Semibold for egui::RichText {
    fn semibold(self) -> Self {
        self.family(semibold_family())
    }
}

fn expand(path: &str) -> std::path::PathBuf {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let p = path.replace("{windir}", &windir);
    match p.strip_prefix("~/") {
        Some(rest) => std::path::Path::new(&home).join(rest),
        None => p.into(),
    }
}

/// Load the platform's interface fonts with hinting; returns each role's file for the log (none keeps egui's font).
pub fn install_fonts(ctx: &egui::Context) -> Vec<String> {
    let mut used = vec![];
    let mut defs = egui::FontDefinitions::default();
    let builtin_prop = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else {
        "windows"
    };
    let (set, render) = match look() {
        Some(l) => (l.fonts.get(os).cloned().unwrap_or_default(), Some(l.render)),
        None => (FontSet::default(), None),
    };
    let mut load = |role: &str, files: &[FontFile]| -> Option<String> {
        let (f, path) = files
            .iter()
            .map(|f| (f, expand(&f.path)))
            .find(|(_, path)| path.is_file())?;
        let bytes = std::fs::read(&path).ok()?;
        let mut tweak = egui::FontTweak::default();
        if let Some(r) = render {
            tweak.hinting = Some(r.hinting);
            tweak.subpixel_binning = Some(r.subpixel_binning);
            tweak.hinting_target =
                egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
                    light: false,
                    symmetric_rendering: !r.full_hinting,
                    preserve_linear_metrics: !r.full_hinting,
                });
        }
        if let Some(w) = f.wght {
            tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
        }
        let name = format!("ui-{role}");
        defs.font_data.insert(
            name.clone(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes).tweak(tweak)),
        );
        used.push(format!("{role}: {}", path.display()));
        Some(name)
    };
    let regular = load("regular", &set.regular);
    let semibold = load("semibold", &set.semibold);
    let mono = load("mono", &set.mono);
    let mut prop = builtin_prop.clone();
    if let Some(r) = &regular {
        prop.insert(0, r.clone());
    }
    let mut bold = prop.clone();
    if let Some(s) = &semibold {
        bold.insert(0, s.clone());
    }
    defs.families.insert(FontFamily::Proportional, prop);
    defs.families.insert(semibold_family(), bold);
    if let Some(m) = mono
        && let Some(list) = defs.families.get_mut(&FontFamily::Monospace)
    {
        list.insert(0, m);
    }
    ctx.set_fonts(defs);
    used
}

/// The system's "reduce motion" choice: Windows' "Animation effects" off, or macOS' Reduce motion on.
pub fn reduce_motion() -> bool {
    #[cfg(windows)]
    {
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
                SystemParametersInfoW,
            },
            core::BOOL,
        };
        let mut on = BOOL(1);
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into the buffer given.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut on).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        ok.is_ok() && !on.as_bool()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}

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
    install_fonts(ctx);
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
    // egui shows a focused widget with the `active` look: the accent edge is the focus ring.
    v.widgets.active.bg_stroke = Stroke::new(2.0, p.accent);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.edge);
    v.window_stroke = Stroke::new(1.0, p.hairline);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    if let Some(r) = look().map(|l| l.render) {
        v.text_options.font_hinting = r.hinting;
        v.text_options.subpixel_binning = r.subpixel_binning;
    }
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_visuals_of(theme, v);
}

fn set_type(ctx: &egui::Context) {
    let t = ty();
    ctx.all_styles_mut(|s| {
        use FontFamily::Proportional as P;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(t.title, semibold_family())),
            (TextStyle::Body, FontId::new(t.body, P)),
            (TextStyle::Button, FontId::new(t.button, P)),
            (TextStyle::Small, FontId::new(t.small, P)),
            (
                TextStyle::Monospace,
                FontId::new(t.mono, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(16.0, 9.0);
        s.spacing.interact_size.y = 40.0;
        s.visuals.widgets.inactive.expansion = 0.0;
        if reduce_motion() {
            s.animation_time = 0.0;
        }
    });
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(text).size(ty().title).semibold());
    ui.add_space(8.0);
}

pub fn body(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(ty().body));
}

pub fn quiet(ui: &mut Ui, text: &str) {
    let p = palette_of(ui);
    ui.label(egui::RichText::new(text).size(ty().small).color(p.text2));
}

pub fn meta(ui: &mut Ui, text: &str) {
    let p = palette_of(ui);
    ui.label(egui::RichText::new(text).size(ty().small).color(p.text3));
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(20.0);
    ui.label(egui::RichText::new(text).size(ty().section).semibold());
    ui.add_space(2.0);
}

/// Icons are drawn, not typed: the built-in fonts lack the tick and warning glyphs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Tick,
    Cross,
    Warn,
    ChevronRight,
    ChevronDown,
    /// A ring with an "i": a note, neither good nor bad.
    Info,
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
        Icon::Info => {
            painter.circle_stroke(at(0.5, 0.5), rect.width() * 0.4, Stroke::new(1.6, color));
            line(&[at(0.5, 0.45), at(0.5, 0.72)], false);
            painter.circle_filled(at(0.5, 0.31), 1.3, color);
        }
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
    marked(ui, kind, col, text);
}

/// An icon and a line that wraps under itself; `horizontal_wrapped` would give each wrapped line a 40-point height.
pub fn marked(ui: &mut Ui, kind: Icon, color: Color32, text: &str) {
    ui.horizontal_top(|ui| {
        icon(ui, kind, color);
        ui.add(egui::Label::new(egui::RichText::new(text).size(ty().body)).wrap());
    });
}

/// A semibold lead and the rest of the line in one wrapping paragraph ("Red gain  50 to 47").
pub fn lead_line(ui: &mut Ui, lead: &str, rest: &str, struck: bool) {
    let p = palette_of(ui);
    let mut job = egui::text::LayoutJob::default();
    let fmt = |family: FontFamily| egui::TextFormat {
        font_id: FontId::new(ty().body, family),
        color: p.text,
        strikethrough: if struck {
            Stroke::new(1.0, p.text2)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    };
    job.append(lead, 0.0, fmt(semibold_family()));
    job.append(rest, 8.0, fmt(FontFamily::Proportional));
    job.wrap.max_width = ui.available_width();
    ui.label(job);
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

/// A hairline box with an icon and a bold first line: the only way warnings are shown, with no colour of their own.
pub fn callout(ui: &mut Ui, first: &str, rest: &str) {
    let p = palette_of(ui);
    egui::Frame::new()
        .fill(p.raised)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                icon(ui, Icon::Warn, p.text);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(first).size(ty().body).semibold());
                    if !rest.is_empty() {
                        ui.label(egui::RichText::new(rest).size(ty().small).color(p.text2));
                    }
                });
            });
        });
    ui.add_space(4.0);
}

/// A 1-px line drawn on a pixel centre: at a fractional position a 1-px fill spreads over two pixel rows and looks soft.
pub fn hairline(ui: &mut Ui) {
    let p = palette_of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    crisp_hline(
        ui.painter(),
        rect.left(),
        rect.right(),
        rect.top(),
        p.hairline,
    );
}

pub fn crisp_hline(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let ppp = painter.pixels_per_point();
    let y = painter.round_to_pixel_center(y);
    painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0 / ppp, color));
}

/// The focus ring every drawn row uses (egui's own widgets get theirs from `widgets.active.bg_stroke`).
pub fn focus_ring(ui: &Ui, rect: Rect, resp: &Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, palette_of(ui).accent),
            StrokeKind::Inside,
        );
    }
}

/// The height of a choice or tick row: taller when it has a description, and as tall as that description needs when
/// it wraps onto more lines (a fixed height let a long one run into whatever came next).
fn row_height(ui: &Ui, desc: &str) -> f32 {
    if desc.is_empty() {
        return 52.0;
    }
    let galley = ui.painter().layout(
        desc.to_string(),
        FontId::proportional(ty().small),
        palette_of(ui).text2,
        ui.available_width() - 64.0,
    );
    (35.0 + galley.size().y + 12.0).max(68.0)
}

/// Where the mark of a row sits: the middle of a one or two line row, level with the first lines of a taller one.
fn row_mark_y(rect: Rect) -> f32 {
    if rect.height() > 68.0 {
        rect.top() + 34.0
    } else {
        rect.center().y
    }
}

/// A choice or tick row's label, with its description under it when there is one.
fn row_text(painter: &egui::Painter, p: Palette, rect: Rect, label: &str, desc: &str) {
    let x = rect.left() + 48.0;
    if desc.is_empty() {
        painter.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(ty().body),
            p.text,
        );
        return;
    }
    painter.text(
        pos2(x, rect.top() + 12.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(ty().body),
        p.text,
    );
    let galley = painter.layout(
        desc.to_string(),
        FontId::proportional(ty().small),
        p.text2,
        rect.width() - 64.0,
    );
    painter.galley(pos2(x, rect.top() + 35.0), galley, p.text2);
}

/// A row the whole of which is clickable, with a radio mark, a label and one line of description.
pub fn choice_row(ui: &mut Ui, selected: bool, label: &str, desc: &str) -> Response {
    let p = palette_of(ui);
    let h = row_height(ui, desc);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label));
    if selected || resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    focus_ring(ui, rect, &resp);
    let painter = ui.painter();
    let c = pos2(rect.left() + 24.0, row_mark_y(rect));
    painter.circle_stroke(
        c,
        10.0,
        Stroke::new(1.5, if selected { p.accent } else { p.text3 }),
    );
    if selected {
        painter.circle_filled(c, 5.5, p.accent);
    }
    row_text(painter, p, rect, label, desc);
    resp
}

/// A choice row with a tick box instead of a radio mark.
pub fn tick_row(ui: &mut Ui, ticked: &mut bool, label: &str, desc: &str) -> Response {
    let p = palette_of(ui);
    let h = row_height(ui, desc);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *ticked, label));
    if resp.clicked() {
        *ticked = !*ticked;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    focus_ring(ui, rect, &resp);
    let painter = ui.painter();
    let b = Rect::from_center_size(
        pos2(rect.left() + 24.0, row_mark_y(rect)),
        Vec2::splat(22.0),
    );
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
    row_text(painter, p, rect, label, desc);
    resp
}

/// A clickable row that does something: bold label, wrapped description, chevron; its height follows the text.
pub fn action_row(ui: &mut Ui, label: &str, desc: &str, enabled: bool) -> Response {
    let p = palette_of(ui);
    let w = ui.available_width();
    let galley = (!desc.is_empty()).then(|| {
        ui.painter().layout(
            desc.to_string(),
            FontId::proportional(ty().small),
            p.text2,
            (w - 64.0).max(80.0),
        )
    });
    let ink = if enabled { p.text } else { p.text3 };
    let name = ui.painter().layout(
        label.to_string(),
        FontId::new(ty().body, semibold_family()),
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
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let resp = if enabled {
        resp
    } else {
        resp.on_hover_cursor(egui::CursorIcon::NotAllowed)
    };
    if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.raised);
    }
    focus_ring(ui, rect, &resp);
    let painter = ui.painter();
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
        ui.label(egui::RichText::new(label).size(ty().body));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).size(ty().body).semibold());
        });
    });
    if !desc.is_empty() {
        ui.label(egui::RichText::new(desc).size(ty().small).color(p.text2));
    }
    ui.add_space(4.0);
    hairline(ui);
    ui.add_space(4.0);
}

/// A thin progress bar on whole pixels, smoothed over the style's animation time (none with reduce motion on).
pub fn progress_bar(ui: &mut Ui, id: &str, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    paint_progress(ui, id, fraction, rect, CornerRadius::same(2));
}

/// The step progress under the title area: a flat line the full width of the window, square ends.
pub fn progress_line(ui: &mut Ui, id: &str, fraction: f32) {
    paint_progress(ui, id, fraction, ui.max_rect(), CornerRadius::ZERO);
}

/// The track over `rect` and the done part from its left, both on whole pixels.
fn paint_progress(ui: &Ui, id: &str, fraction: f32, rect: Rect, corner: CornerRadius) {
    let p = palette_of(ui);
    let t = ui.style().animation_time;
    let shown = ui
        .ctx()
        .animate_value_with_time(egui::Id::unique(id), fraction.clamp(0.0, 1.0), t);
    let ppp = ui.ctx().pixels_per_point();
    let rect = rect.round_to_pixels(ppp);
    ui.painter().rect_filled(rect, corner, p.hairline);
    let mut f = rect;
    f.set_width((rect.width() * shown * ppp).round() / ppp);
    ui.painter().rect_filled(f, corner, p.accent);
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
                FontId::proportional(ty().small),
                p.text2,
            );
        }
    });
}

/// Rings around the goal white, a dot for the white now and a faint trail; the edge is 0.02 u'v' from the goal.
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Primary,
    Secondary,
    Ghost,
}

/// One drawn button for all kinds: an egui `Button` with a fill keeps it on hover, leaving no hover state.
fn drawn_button(ui: &mut Ui, text: &str, kind: Kind, enabled: bool) -> Response {
    let p = palette_of(ui);
    let t = ty();
    let family = if kind == Kind::Primary {
        semibold_family()
    } else {
        FontFamily::Proportional
    };
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::new(t.button, family),
        Color32::PLACEHOLDER,
    );
    let pad = if kind == Kind::Ghost { 12.0 } else { 16.0 };
    let w = (galley.size().x + 2.0 * pad).max(if kind == Kind::Primary { 112.0 } else { 64.0 });
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), sense);
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp.on_hover_cursor(egui::CursorIcon::NotAllowed)
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let ppp = ui.ctx().pixels_per_point();
    let rect = rect.round_to_pixels(ppp);
    let down = resp.is_pointer_button_down_on();
    let hover = resp.hovered();
    let r = CornerRadius::same(8);
    let painter = ui.painter();
    let (fill, ink, edge) = match (kind, enabled) {
        (Kind::Primary, true) => {
            let f = if down {
                p.accent_down
            } else if hover {
                p.accent_hover
            } else {
                p.accent
            };
            (f, p.on_accent, None)
        }
        (Kind::Secondary, true) => {
            let f = if down {
                p.pressed
            } else if hover {
                p.hairline
            } else {
                p.raised
            };
            (f, p.text, Some(p.edge))
        }
        (Kind::Ghost, true) => {
            let f = if down {
                p.hairline
            } else if hover {
                p.raised
            } else {
                Color32::TRANSPARENT
            };
            (f, p.text2, None)
        }
        (Kind::Ghost, false) => (Color32::TRANSPARENT, p.text3, None),
        (_, false) => (p.raised, p.text3, Some(p.hairline)),
    };
    painter.rect_filled(rect, r, fill);
    if let Some(e) = edge {
        painter.rect_stroke(rect, r, Stroke::new(1.0 / ppp, e), StrokeKind::Inside);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(10),
            Stroke::new(2.0, p.accent),
            StrokeKind::Inside,
        );
    }
    let pos = (rect.center() - galley.size() / 2.0).round_to_pixels(ppp);
    painter.galley(pos, galley, ink);
    resp
}

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    drawn_button(ui, text, Kind::Primary, enabled)
}

pub fn secondary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    drawn_button(ui, text, Kind::Secondary, enabled)
}

pub fn text_button(ui: &mut Ui, text: &str) -> Response {
    drawn_button(ui, text, Kind::Ghost, true)
}
