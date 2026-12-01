//! The screens of the safe-change engine: the Changes card (shown before anything is changed), the undo sheet (what
//! exactly goes back, confirmed by holding a button) and "Something looks wrong?" (the latest changes, newest first,
//! each with a before/after look, its own "Put back", and "Redo" for one that was put back).
//! The words are in `data/ui/en.toml`; the numbers (how long the button is held, how many changes are listed) are in
//! `data/safe-change.toml`.

use super::{
    App,
    theme::{self, body, callout, hairline, meta, quiet, section, status, title},
};
use crate::{
    changes::{Card, CardShown, ChangeLog, Rules, Side},
    jobs::{CardAsk, Request, UndoWhat},
    undo::{self, RecentRow, Scope, UndoSheet},
};
use eframe::egui::{self, RichText, Ui};
use std::{collections::BTreeMap, time::Instant};

/// Where the answer of a shown card goes.
pub enum CardFor {
    /// A job waits for it.
    Job(std::sync::mpsc::Sender<Option<CardShown>>),
    /// "Redo" of one row of a screen's log.
    Redo { idx: usize, id: u64 },
}

/// A Changes card on screen.
pub struct CardView {
    pub card: Card,
    pub action: String,
    pub who: CardFor,
}

/// An undo sheet on screen.
pub struct SheetView {
    /// The screen it is for (an index of `App::displays`), or the recovery item's number when `recover` is set.
    pub idx: usize,
    pub scope: Scope,
    pub sheet: UndoSheet,
    /// Start-up recovery: the item of `App::recover` this sheet puts back.
    pub recover: Option<usize>,
    /// When the confirm button went down, while it is held.
    pub hold_since: Option<Instant>,
}

/// "Something looks wrong?" on screen.
pub struct WrongView {
    pub idx: usize,
    pub rows: Vec<RecentRow>,
    /// The side of each row the screen shows right now (a row not in the list shows "how it is now").
    pub looking: BTreeMap<u64, Side>,
}

impl App {
    /// Whether a card, a sheet or the list of changes is open: nothing behind it takes a key press.
    pub(super) fn changes_ui_open(&self) -> bool {
        self.card_view.is_some() || self.sheet.is_some() || self.wrong.is_some()
    }

    /// A job ended (finished, stopped or failed): a card it was still waiting on is closed, since nobody listens.
    pub(super) fn drop_job_card(&mut self) {
        // (A screenshot run's made-up card has no job behind it and stays.)
        if self.shot.is_none()
            && matches!(
                self.card_view,
                Some(CardView {
                    who: CardFor::Job(_),
                    ..
                })
            )
        {
            self.card_view = None;
        }
    }

    /// A job's card arrived: show it. In automatic mode (the tick on the screens step) the person has said to
    /// carry on without asking, so the card is confirmed at once; every change on it is still saved first, read
    /// back and logged by the engine, and Undo puts it back.
    pub(super) fn on_card(&mut self, ask: CardAsk) {
        if self.is_batch() {
            let _ = ask.reply.send(Some(ask.card.confirmed()));
            return;
        }
        self.card_view = Some(CardView {
            card: ask.card,
            action: ask.action,
            who: CardFor::Job(ask.reply),
        });
    }

    /// The log this screen's changes are kept in.
    fn log_of(&self, idx: usize) -> Option<ChangeLog> {
        self.displays
            .get(idx)?
            .dirs
            .as_ref()
            .map(ChangeLog::for_display)
    }

    /// Open the sheet that lists exactly what an undo of `scope` puts back.
    pub fn open_sheet(&mut self, idx: usize, scope: Scope) {
        let Some(log) = self.log_of(idx) else {
            self.note = Some(self.t("undo_nothing"));
            return;
        };
        let sheet = UndoSheet::build(&log, &scope, &self.texts);
        if sheet.is_empty() {
            self.displays[idx].undone = vec![self.t("undo_nothing")];
            return;
        }
        self.sheet = Some(SheetView {
            idx,
            scope,
            sheet,
            recover: None,
            hold_since: None,
        });
    }

    /// The finish screen's two buttons.
    pub fn open_undo_what(&mut self, idx: usize, what: UndoWhat) {
        let scope = what.scope(&self.unit(idx));
        self.open_sheet(idx, scope);
    }

    /// Open "Something looks wrong?" for a screen.
    pub fn open_wrong(&mut self, idx: usize) {
        self.wrong = Some(WrongView {
            idx,
            rows: vec![],
            looking: BTreeMap::new(),
        });
        self.refresh_wrong();
    }

    /// Read the list again (after a put-back, a redo or a preview).
    pub(super) fn refresh_wrong(&mut self) {
        let Some(idx) = self.wrong.as_ref().map(|w| w.idx) else {
            return;
        };
        let rows = self
            .log_of(idx)
            .map(|l| undo::recent(&l, &Rules::load(), &self.texts))
            .unwrap_or_default();
        let looking = self
            .log_of(idx)
            .and_then(|l| l.previewing())
            .map(|id| BTreeMap::from([(id, Side::Before)]))
            .unwrap_or_default();
        if let Some(w) = &mut self.wrong {
            w.rows = rows;
            w.looking = looking;
        }
    }

    /// Everything of this kind that is open, drawn over the screen.
    pub(super) fn changes_windows(&mut self, ctx: &egui::Context) {
        self.card_window(ctx);
        self.sheet_window(ctx);
        self.wrong_window(ctx);
    }

    // The Changes card.

    fn card_window(&mut self, ctx: &egui::Context) {
        let Some(view) = &self.card_view else { return };
        let mut answer: Option<bool> = None;
        let card = view.card.clone();
        let head = self.t("changes_title");
        let maxh = scroll_height(ctx, 0.0);
        let escaped = modal(ctx, "changes_card", |ui| {
            title(ui, &head);
            egui::ScrollArea::vertical()
                .max_height(maxh)
                .show(ui, |ui| {
                    body(ui, &self.t("changes_intro"));
                    ui.add_space(8.0);
                    self.card_rows(ui, &card);
                });
            ui.add_space(8.0);
            let any = !card.is_empty();
            ui.horizontal_wrapped(|ui| {
                if theme::primary_button(ui, &self.t("changes_confirm"), any).clicked() {
                    answer = Some(true);
                }
                if theme::secondary_button(ui, &self.t("changes_not_now"), true).clicked() {
                    answer = Some(false);
                }
            });
        });
        if escaped && answer.is_none() {
            answer = Some(false);
        }
        let Some(yes) = answer else { return };
        let Some(view) = self.card_view.take() else {
            return;
        };
        match view.who {
            CardFor::Job(reply) => {
                // The card's own confirm makes the proof; a "not now" sends none.
                let _ = reply.send(yes.then(|| view.card.confirmed()));
            }
            CardFor::Redo { idx, id } => {
                if yes {
                    let unit = self.unit(idx);
                    self.spawn(Request::Redo {
                        unit,
                        id,
                        shown: view.card.confirmed(),
                    });
                }
            }
        }
    }

    /// The rows of a card: for each screen and kind of change, "setting: before -> after".
    fn card_rows(&self, ui: &mut Ui, card: &Card) {
        for d in &card.devices {
            section(ui, &d.name);
            for k in &d.kinds {
                quiet(ui, &k.title);
                for r in &k.rows {
                    match &r.refused {
                        Some(why) => callout(
                            ui,
                            &format!("{}: {}", r.setting, self.t("changes_not_allowed")),
                            why,
                        ),
                        None => {
                            theme::lead_line(
                                ui,
                                &r.setting,
                                &self.tf(
                                    "changes_row",
                                    &[("before", r.before.clone()), ("after", r.after.clone())],
                                ),
                                false,
                            );
                            if let Some(n) = &r.note {
                                meta(ui, n);
                            }
                        }
                    }
                }
            }
            ui.add_space(4.0);
        }
    }

    // The undo sheet.

    fn sheet_window(&mut self, ctx: &egui::Context) {
        let Some(view) = &self.sheet else { return };
        let rows = view.sheet.rows.clone();
        let linked = view.sheet.linked_note;
        let keeps = view.sheet.keeps_note;
        let hold_ms = Rules::load().undo().confirm_hold_ms;
        let mut held_since = view.hold_since;
        let mut confirm: Option<u32> = None;
        let mut cancel = false;
        let head = self.t("undo_sheet_title");
        let maxh = scroll_height(ctx, 40.0);
        let escaped = modal(ctx, "undo_sheet", |ui| {
            title(ui, &head);
            egui::ScrollArea::vertical()
                .max_height(maxh)
                .show(ui, |ui| {
                    body(ui, &self.t("undo_sheet_intro"));
                    if linked {
                        meta(ui, &self.t("undo_sheet_linked"));
                    }
                    if keeps {
                        meta(ui, &self.t("stick_undo_keeps"));
                    }
                    ui.add_space(8.0);
                    for r in &rows {
                        theme::lead_line(
                            ui,
                            &format!("{}: {}", r.device, r.label),
                            &self.tf(
                                "undo_row",
                                &[("now", r.now.clone()), ("back", r.back_to.clone())],
                            ),
                            false,
                        );
                        if r.pulled_in {
                            meta(ui, &self.t("changes_linked_note"));
                        }
                    }
                });
            ui.add_space(8.0);
            hairline(ui);
            // The confirm button must be held: the time is measured here, from the press to now.
            let resp = theme::primary_button(ui, &self.t("undo_sheet_confirm"), true);
            let key_down = resp.has_focus()
                && ui.input(|i| i.key_down(egui::Key::Space) || i.key_down(egui::Key::Enter));
            if resp.is_pointer_button_down_on() || key_down {
                let since = *held_since.get_or_insert_with(Instant::now);
                let ms = since.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
                theme::progress_bar(ui, "undo_hold", ms as f32 / hold_ms.max(1) as f32);
                if ms >= hold_ms {
                    confirm = Some(ms);
                }
                ui.ctx().request_repaint();
            } else {
                held_since = None;
            }
            meta(ui, &self.t("undo_hold_hint"));
            if theme::secondary_button(ui, &self.t("undo_cancel"), true).clicked() {
                cancel = true;
            }
        });
        if let Some(v) = &mut self.sheet {
            v.hold_since = held_since;
        }
        if cancel || (escaped && confirm.is_none()) {
            self.sheet = None;
        } else if let Some(ms) = confirm {
            self.confirm_sheet(ms);
        }
    }

    /// The sheet's confirm was held for `held_ms`: put the rows back.
    fn confirm_sheet(&mut self, held_ms: u32) {
        let Some(view) = self.sheet.take() else {
            return;
        };
        match view.recover {
            Some(item) => self.recover_item(item, held_ms),
            None => {
                let unit = self.unit(view.idx);
                self.spawn(Request::Undo {
                    unit,
                    scope: view.scope,
                    held_ms,
                });
            }
        }
    }

    // The "Something looks wrong?" section.

    fn wrong_window(&mut self, ctx: &egui::Context) {
        let Some(view) = &self.wrong else { return };
        let (idx, rows, looking) = (view.idx, view.rows.clone(), view.looking.clone());
        let busy = self.is_busy();
        let mut close = false;
        let mut put_back: Option<u64> = None;
        let mut redo: Option<u64> = None;
        let mut look: Option<(u64, Side)> = None;
        let mut undo_all = false;
        let head = self.t("wrong_title");
        let maxh = scroll_height(ctx, 0.0);
        let escaped = modal(ctx, "wrong_list", |ui| {
            title(ui, &head);
            egui::ScrollArea::vertical()
                .max_height(maxh)
                .show(ui, |ui| {
                    body(ui, &self.t("wrong_intro"));
                    ui.add_space(8.0);
                    if rows.is_empty() {
                        quiet(ui, &self.t("wrong_none"));
                    }
                    for r in &rows {
                        ui.vertical(|ui| {
                            meta(ui, &r.at);
                            let line = format!(
                                "{}: {}. {}",
                                r.device,
                                r.label,
                                self.tf(
                                    "changes_row",
                                    &[("before", r.before.clone()), ("after", r.after.clone())],
                                )
                            );
                            let mut t = RichText::new(line).size(theme::ty().body);
                            if r.reverted {
                                // A row that was put back stays, struck through.
                                t = t.strikethrough();
                            }
                            ui.label(t);
                            if let Some(n) = &r.note {
                                meta(ui, n);
                            }
                            ui.horizontal_wrapped(|ui| {
                                if r.reverted {
                                    if small_button(ui, &self.t("undo_row_redo"), !busy).clicked() {
                                        redo = Some(r.id);
                                    }
                                } else if !r.failed {
                                    let before = looking.get(&r.id) == Some(&Side::Before);
                                    if small_button(ui, &self.t("wrong_before"), !busy && !before)
                                        .clicked()
                                    {
                                        look = Some((r.id, Side::Before));
                                    }
                                    if small_button(ui, &self.t("wrong_after"), !busy && before)
                                        .clicked()
                                    {
                                        look = Some((r.id, Side::After));
                                    }
                                    if small_button(ui, &self.t("wrong_put_back"), !busy).clicked()
                                    {
                                        put_back = Some(r.id);
                                    }
                                }
                            });
                            hairline(ui);
                        });
                    }
                });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, &self.t("btn_close"), true).clicked() {
                    close = true;
                }
                // Not a primary button: it only opens the sheet that lists what goes back.
                if theme::text_button(ui, &self.t("undo_all")).clicked() {
                    undo_all = true;
                }
            });
        });
        if close || escaped {
            self.wrong = None;
        } else if let Some(id) = put_back {
            self.open_sheet(idx, Scope::Rows(vec![id]));
        } else if undo_all {
            let u = self.unit(idx);
            let scope = Scope::Visit {
                visit: u.ctx.session.clone(),
                device: u.device().key,
                class: None,
            };
            self.open_sheet(idx, scope);
        } else if let Some(id) = redo {
            self.ask_redo(idx, id);
        } else if let Some((id, side)) = look {
            let unit = self.unit(idx);
            self.spawn(Request::Preview { unit, id, side });
        }
    }

    /// Show the card for putting one row back on, and wait for it to be confirmed.
    fn ask_redo(&mut self, idx: usize, id: u64) {
        let Some(log) = self.log_of(idx) else { return };
        let Some(e) = log.get(id) else { return };
        let card = Card::of_entry(e, &self.texts, &Rules::load());
        self.card_view = Some(CardView {
            card,
            action: e.action.clone(),
            who: CardFor::Redo { idx, id },
        });
    }

    // Start-up recovery.

    /// A screenshot run only: the card, the sheet or the list of changes, filled with made-up rows. Nothing is read
    /// from or written to any device or log. Returns whether the step was one of these.
    pub(super) fn changes_shot_fill(&mut self, step: &str) -> bool {
        use crate::changes::{Device, Plan, PlanRow, Proposal, Value};
        if self.shot.is_none() {
            return false;
        }
        let rules = Rules::load();
        let dev = Device {
            key: "example".into(),
            name: "MSI X50".into(),
        };
        let row = |p: Proposal, before: Value| PlanRow {
            proposal: p,
            before,
            max: None,
            refused: None,
        };
        match step {
            "changes_card" => {
                let plan = Plan {
                    action: "white balance".into(),
                    device: dev,
                    rows: vec![
                        row(
                            Proposal::ddc(&rules, 0x16, 50)
                                .linked("white")
                                .adjusted(0, 100),
                            Value::Num(50),
                        ),
                        row(
                            Proposal::ddc(&rules, 0x18, 50)
                                .linked("white")
                                .adjusted(0, 100),
                            Value::Num(50),
                        ),
                        row(
                            Proposal::set(
                                crate::changes::Class::OsProfile,
                                "profile",
                                "Colour profile",
                                Value::Text(
                                    "MSI X50 \u{b7} Dark room \u{b7} 2026-12-01.icm".into(),
                                ),
                            ),
                            Value::Text("sRGB IEC61966-2.1.icm".into()),
                        ),
                        PlanRow {
                            proposal: Proposal::ddc(&rules, 0x60, 15),
                            before: Value::None,
                            max: None,
                            refused: Some(
                                "The kit never changes this, to keep the screen safe".into(),
                            ),
                        },
                    ],
                };
                let card = Card::of(&[&plan], &rules, &self.texts);
                let (reply, _) = std::sync::mpsc::channel();
                self.card_view = Some(CardView {
                    card,
                    action: plan.action.clone(),
                    who: CardFor::Job(reply),
                });
            }
            "undo_sheet" => {
                let r = |id, label: &str, now: &str, back: &str, linked, pulled| undo::SheetRow {
                    id,
                    device: "MSI X50".into(),
                    label: label.into(),
                    now: now.into(),
                    back_to: back.into(),
                    linked,
                    pulled_in: pulled,
                };
                self.sheet = Some(SheetView {
                    idx: 0,
                    scope: Scope::Rows(vec![]),
                    sheet: UndoSheet {
                        rows: vec![
                            r(
                                4,
                                "Colour profile",
                                "MSI X50 \u{b7} Dark room \u{b7} 2026-12-01",
                                "sRGB IEC61966-2.1",
                                false,
                                false,
                            ),
                            r(3, "Blue gain", "47", "50", true, false),
                            r(2, "Green gain", "52", "50", true, true),
                        ],
                        linked_note: true,
                        keeps_note: true,
                    },
                    recover: None,
                    hold_since: Some(Instant::now() - std::time::Duration::from_millis(500)),
                });
            }
            "wrong_list" => {
                let r =
                    |id, at: &str, label: &str, before: &str, after: &str, reverted| RecentRow {
                        id,
                        at: at.into(),
                        device: "MSI X50".into(),
                        label: label.into(),
                        before: before.into(),
                        after: after.into(),
                        reverted,
                        failed: false,
                        note: None,
                    };
                self.wrong = Some(WrongView {
                    idx: 0,
                    rows: vec![
                        r(
                            4,
                            "2026-12-01 07:31:02",
                            "Colour profile",
                            "sRGB IEC61966-2.1",
                            "MSI X50 \u{b7} Dark room",
                            false,
                        ),
                        r(3, "2026-12-01 07:20:41", "Blue gain", "50", "47", false),
                        r(2, "2026-12-01 07:20:40", "Brightness", "80", "42", true),
                    ],
                    looking: BTreeMap::from([(3, Side::Before)]),
                });
            }
            _ => return false,
        }
        true
    }

    /// Open the sheet of one recovery item.
    pub fn open_recover_sheet(&mut self, item: usize) {
        let Some(it) = self.recover.as_ref().and_then(|r| r.get(item)) else {
            return;
        };
        self.sheet = Some(SheetView {
            idx: item,
            scope: Scope::Rows(it.pending.ids.clone()),
            sheet: it.sheet.clone(),
            recover: Some(item),
            hold_since: None,
        });
    }
}

/// Height for a window's scrolling part, so the title and the buttons always stay on screen: the modal's own
/// margins, the title, and the button row (two rows when a narrow screen wraps it), plus `extra` for anything else
/// the window keeps outside the scroll.
fn scroll_height(ctx: &egui::Context, extra: f32) -> f32 {
    let r = ctx.content_rect();
    let buttons = if r.width() < 480.0 { 104.0 } else { 56.0 };
    // The modal's own margins (24 each side) and the title's top space come off as well.
    (r.height() - 48.0 - 52.0 - buttons - 24.0 - 64.0 - extra).max(120.0)
}

/// A real modal: what is behind it takes no clicks and no key presses while it is open. True when Escape was pressed,
/// which every caller treats as its safe answer (no, cancel, close).
fn modal(ctx: &egui::Context, id: &str, content: impl FnOnce(&mut Ui)) -> bool {
    let w = (ctx.content_rect().width() - 96.0).clamp(240.0, 540.0);
    let p = theme::palette(ctx.global_style().visuals.dark_mode);
    let frame = egui::Frame::new()
        .fill(p.page)
        .stroke(egui::Stroke::new(1.0, p.edge))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(24));
    let backdrop = egui::Color32::from_black_alpha(140);
    egui::Modal::new(egui::Id::unique(("changes_ui", id)))
        .frame(frame)
        .backdrop_color(backdrop)
        .show(ctx, |ui| {
            ui.set_width(w);
            content(ui);
        });
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

fn small_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    theme::secondary_button(ui, text, enabled)
}

/// Used by the recovery screen: the rows of a sheet, one line each.
pub fn sheet_lines(ui: &mut Ui, sheet: &UndoSheet, row_text: &dyn Fn(&str, &str) -> String) {
    for r in &sheet.rows {
        status(
            ui,
            true,
            &format!(
                "{}: {}. {}",
                r.device,
                r.label,
                row_text(&r.now, &r.back_to)
            ),
        );
    }
}
