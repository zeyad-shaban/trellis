//! Selected-day checklist: overdue, due, planned tasks, add form, and the
//! floating task details popup opened by clicking a task.

use crate::day_view::DAY_START_MIN;
use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{DatePick, PickTarget, RowData, TaskPopup, TrellisApp, clamp_popup, now_time, short_date};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2,
    Response, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

/// Dropdown for a task's repeat rule. Returns true when the rule changed.
pub fn repeat_combo(
    ui: &mut Ui,
    id_salt: egui::Id,
    repeat: &mut Repeat,
    anchor: NaiveDate,
) -> bool {
    let mut changed = false;
    let wd = anchor.weekday().num_days_from_monday() as usize;
    let current_label = match *repeat {
        Repeat::None => "Once",
        Repeat::Daily => "Daily",
        Repeat::Weekdays => "Weekdays",
        Repeat::Weekly(_) => "Weekly",
    };
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(RichText::new(current_label).size(12.5))
        .width(92.0)
        .show_ui(ui, |ui| {
            let options: [(&str, Repeat); 4] = [
                ("Once (one-off)", Repeat::None),
                ("Daily", Repeat::Daily),
                ("Weekdays (Mon–Fri)", Repeat::Weekdays),
                ("Weekly on chosen days", Repeat::Weekly([true; 7])),
            ];
            for (label, opt) in options {
                let sel = matches!(
                    (*repeat, opt),
                    (Repeat::None, Repeat::None)
                        | (Repeat::Daily, Repeat::Daily)
                        | (Repeat::Weekdays, Repeat::Weekdays)
                        | (Repeat::Weekly(_), Repeat::Weekly(_))
                );
                if ui.selectable_label(sel, label).clicked() && !sel {
                    *repeat = match opt {
                        Repeat::Weekly(_) => weekly_on(wd),
                        other => other,
                    };
                    changed = true;
                }
            }
        });
    changed
}

/// Seven tiny Mon–Sun toggles. Returns true when something changed.
pub fn weekday_toggles(ui: &mut Ui, days: &mut [bool; 7], color: Color32) -> bool {
    let mut changed = false;
    const NAMES: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for i in 0..7 {
            let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), Sense::click());
            let hover = ui
                .ctx()
                .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
            let fill = if days[i] {
                color
            } else {
                mix(CARD, CARD_HI, hover)
            };
            ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
            let tc = if days[i] {
                Color32::from_rgb(0x10, 0x14, 0x1c)
            } else {
                MUTED
            };
            let g = galley_single(
                ui,
                NAMES[i],
                FontId::new(11.0, FontFamily::Proportional),
                tc,
                20.0,
            );
            ui.painter().galley(
                pos2(
                    rect.center().x - g.size().x / 2.0,
                    rect.center().y - g.size().y / 2.0,
                ),
                g,
                tc,
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                days[i] = !days[i];
                changed = true;
            }
        }
    });
    changed
}

fn duration_label(minutes: u16) -> String {
    format_duration(minutes)
}

fn task_title_resp(
    ui: &mut Ui,
    row: &RowData,
    title_w: f32,
    color: Color32,
    strike: bool,
) -> Response {
    ui.allocate_ui_with_layout(
        vec2(title_w, 22.0),
        Layout::left_to_right(Align::Center),
        |ui| text_trunc_drag(ui, &row.title, 14.0, color, title_w - 4.0, strike),
    )
    .inner
    .on_hover_text("Click for task info · Ctrl+click to select · Drag to reschedule")
}

impl TrellisApp {
    pub fn open_task_popup(&mut self, id: &str, anchor: Pos2, ctx: &egui::Context) {
        let pos = clamp_popup(ctx, anchor, vec2(320.0, 460.0));
        self.task_popup = Some(TaskPopup {
            task: id.to_string(),
            pos,
            opened: now_time(ctx),
        });
    }

    /// Floating task details popup. Closes on X, Esc, or clicking away.
    pub fn task_popup_ui(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.task_popup.clone() else {
            return;
        };
        let Some(idx) = self.db.task_index(&popup.task) else {
            self.task_popup = None;
            return;
        };
        let today = today();
        let opened = popup.opened;
        let mut close = false;
        let mut delete = false;
        let fallback_wd = self.db.tasks[idx]
            .start
            .unwrap_or(today)
            .weekday()
            .num_days_from_monday() as usize;

        let area = egui::Area::new(egui::Id::unique("task_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup.pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(CARD)
                    .corner_radius(12)
                    .inner_margin(12)
                    .stroke(Stroke::new(1.0, BORDER_HI))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.set_width(292.0);

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("TASK")
                                    .size(10.5)
                                    .strong()
                                    .color(MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if text_button(ui, "×", MUTED, 16.0)
                                    .on_hover_text("Close (Esc)")
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                        });

                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.db.tasks[idx].title)
                                    .id(egui::Id::unique(("popup_title", &popup.task)))
                                    .hint_text("Task title")
                                    .desired_width(f32::INFINITY)
                                    .frame(
                                        Frame::NONE
                                            .fill(INPUT)
                                            .corner_radius(7)
                                            .inner_margin(7),
                                    ),
                            )
                            .changed()
                        {
                            self.mark_dirty();
                        }
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut self.db.tasks[idx].notes)
                                    .id(egui::Id::unique(("popup_notes", &popup.task)))
                                    .hint_text("Description / details…")
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .frame(
                                        Frame::NONE
                                            .fill(INPUT)
                                            .corner_radius(7)
                                            .inner_margin(7),
                                    ),
                            )
                            .changed()
                        {
                            self.mark_dirty();
                        }
                        ui.add_space(5.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);

                            // Project
                            let cur_name = self
                                .db
                                .project(&self.db.tasks[idx].project)
                                .map(|p| p.name.clone())
                                .unwrap_or_default();
                            let mut new_proj: Option<Id> = None;
                            egui::ComboBox::from_id_salt(("popup_proj", &popup.task))
                                .selected_text(RichText::new(cur_name).size(12.0))
                                .width(120.0)
                                .show_ui(ui, |ui| {
                                    for p in &self.db.projects {
                                        if ui
                                            .selectable_label(
                                                self.db.tasks[idx].project == p.id,
                                                &p.name,
                                            )
                                            .clicked()
                                        {
                                            new_proj = Some(p.id.clone());
                                        }
                                    }
                                });
                            if let Some(p) = new_proj {
                                self.db.tasks[idx].project = p;
                                self.mark_dirty();
                            }

                            // Planned day
                            let start_label = self.db.tasks[idx]
                                .start
                                .map(|d| format!("on {}", short_date(d)))
                                .unwrap_or_else(|| "set day".into());
                            let sr = tag(ui, &start_label, MUTED, true);
                            let sr_rect = sr.rect;
                            if sr.on_hover_text("Planned day").clicked() {
                                let pos = clamp_popup(
                                    ctx,
                                    sr_rect.left_bottom() + vec2(0.0, 6.0),
                                    vec2(262.0, 312.0),
                                );
                                let month =
                                    month_start(self.db.tasks[idx].start.unwrap_or(today));
                                self.date_pick = Some(DatePick {
                                    target: PickTarget::TaskStart(popup.task.clone()),
                                    month,
                                    pos,
                                    opened: now_time(ctx),
                                });
                            }

                            // Deadline
                            let dl = self.db.tasks[idx].deadline;
                            let is_done = self.db.tasks[idx].is_done_on(today);
                            let (dl_label, dl_color) = match dl {
                                Some(d) if d < today && !is_done => {
                                    (format!("due {}", short_date(d)), RED)
                                }
                                Some(d) => (format!("due {}", short_date(d)), AMBER),
                                None => ("add deadline".into(), FAINT),
                            };
                            let dr = tag(ui, &dl_label, dl_color, true);
                            let dr_rect = dr.rect;
                            if dr.on_hover_text("Deadline").clicked() {
                                let pos = clamp_popup(
                                    ctx,
                                    dr_rect.left_bottom() + vec2(0.0, 6.0),
                                    vec2(262.0, 312.0),
                                );
                                self.date_pick = Some(DatePick {
                                    target: PickTarget::TaskDeadline(popup.task.clone()),
                                    month: month_start(dl.unwrap_or(today)),
                                    pos,
                                    opened: now_time(ctx),
                                });
                            }

                            // Repeat
                            let mut rep = self.db.tasks[idx].repeat;
                            if repeat_combo(
                                ui,
                                egui::Id::unique(("popup_rep", &popup.task)),
                                &mut rep,
                                today,
                            ) {
                                self.db.tasks[idx].repeat = rep;
                                self.mark_dirty();
                            }
                        });

                        // Weekday picker when weekly
                        if let Repeat::Weekly(days) = self.db.tasks[idx].repeat {
                            ui.add_space(4.0);
                            let mut d = days;
                            if weekday_toggles(ui, &mut d, ACCENT) {
                                if d.iter().any(|x| *x) {
                                    self.db.tasks[idx].repeat = Repeat::Weekly(d);
                                } else {
                                    let mut a = [false; 7];
                                    a[fallback_wd] = true;
                                    self.db.tasks[idx].repeat = Repeat::Weekly(a);
                                }
                                self.mark_dirty();
                            }
                        }

                        // Time slot + duration
                        ui.add_space(4.0);
                        let cur_time = self.db.tasks[idx].time;
                        let cur_dur = self.db.tasks[idx].duration_min.max(15);
                        let mut new_time = cur_time;
                        let mut new_dur = cur_dur;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                            ui.label(RichText::new("Time").size(11.5).color(MUTED));
                            egui::ComboBox::from_id_salt(("popup_time", &popup.task))
                                .selected_text(
                                    RichText::new(match cur_time {
                                        Some(t) => format_time(t),
                                        None => "No time".into(),
                                    })
                                    .size(12.0),
                                )
                                .width(84.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(cur_time.is_none(), "No time")
                                        .clicked()
                                    {
                                        new_time = None;
                                    }
                                    let mut opts: Vec<u16> = (DAY_START_MIN..=23 * 60 + 30)
                                        .step_by(30)
                                        .collect();
                                    if let Some(ct) = cur_time {
                                        if !opts.contains(&ct) {
                                            opts.push(ct);
                                            opts.sort_unstable();
                                        }
                                    }
                                    for t in opts {
                                        if ui
                                            .selectable_label(
                                                cur_time == Some(t),
                                                format_time(t),
                                            )
                                            .clicked()
                                        {
                                            new_time = Some(t);
                                        }
                                    }
                                });
                            if new_time.is_some() {
                                egui::ComboBox::from_id_salt(("popup_dur", &popup.task))
                                    .selected_text(
                                        RichText::new(duration_label(cur_dur)).size(12.0),
                                    )
                                    .width(74.0)
                                    .show_ui(ui, |ui| {
                                        let mut opts: Vec<u16> = vec![
                                            15, 30, 45, 60, 75, 90, 105, 120, 150, 180, 240,
                                        ];
                                        if !opts.contains(&cur_dur) {
                                            opts.push(cur_dur);
                                            opts.sort_unstable();
                                        }
                                        for d in opts {
                                            if ui
                                                .selectable_label(
                                                    cur_dur == d,
                                                    duration_label(d),
                                                )
                                                .clicked()
                                            {
                                                new_dur = d;
                                            }
                                        }
                                    });
                                if soft_button(ui, "Clear time", MUTED).clicked() {
                                    new_time = None;
                                }
                            } else {
                                ui.label(RichText::new("No time slot").size(11.5).color(FAINT));
                            }
                        });
                        if new_time != cur_time || (new_time.is_some() && new_dur != cur_dur) {
                            self.db.tasks[idx].time = new_time;
                            if new_time.is_some() {
                                self.db.tasks[idx].duration_min = new_dur.max(15);
                            }
                            self.mark_dirty();
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if soft_button(ui, "Done", TEXT).clicked() {
                                close = true;
                            }
                            if !self.db.tasks[idx].is_repeating() {
                                if soft_button(ui, "Today", MUTED).clicked() {
                                    self.db.tasks[idx].start = Some(today);
                                    self.mark_dirty();
                                }
                                if soft_button(ui, "Tomorrow", MUTED).clicked() {
                                    self.db.tasks[idx].start = Some(today + Duration::days(1));
                                    self.mark_dirty();
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if soft_button(ui, "Delete task", RED).clicked() {
                                    delete = true;
                                }
                            });
                        });
                    });
            });

        if delete {
            self.db.delete_task(&popup.task);
            self.selected_tasks.remove(&popup.task);
            self.task_popup = None;
            self.mark_dirty();
            return;
        }
        if close {
            self.task_popup = None;
            return;
        }

        // Dismiss when clicking elsewhere; keep open while a nested picker/combo is active.
        // Check nested state after the popup body was laid out, because egui populates
        // `any_popup_open` during the pass rather than at its start.
        let popup_rect = area.response.rect;
        let nested_popup_open = ctx.any_popup_open() || self.date_pick.is_some();
        let now = now_time(ctx);
        let mut dismiss = false;
        if now > opened + 0.08 {
            if !nested_popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                dismiss = true;
            }
            if !nested_popup_open && ctx.input(|i| i.pointer.any_pressed()) {
                if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !popup_rect.contains(p) {
                        dismiss = true;
                    }
                }
            }
        }
        if dismiss {
            self.task_popup = None;
        } else {
            self.task_popup = Some(popup);
        }
    }

    /// The checklist for `self.anchor`: overdue, due, planned tasks + add form.
    pub fn day_panel(&mut self, ui: &mut Ui) {
        let today = today();
        let day = self.anchor;
        let rows = self.rows_for_day(day);
        let due_rows = self.due_rows_for_day(day);
        let overdue_rows = if day == today {
            self.overdue_rows(today)
        } else {
            Vec::new()
        };
        let ctx = ui.ctx().clone();

        // Collapsed: a single clickable title bar; pressing it expands the full checklist.
        if self.day_panel_collapsed {
            let width = ui.available_width().max(120.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
            let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
            if hover > 0.01 {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(7),
                    mix(Color32::TRANSPARENT, CARD_HI, hover),
                );
            }
            // Right-pointing chevron (click to expand).
            let c = pos2(rect.left() + 12.0, rect.center().y);
            let arrow_col = mix(MUTED, TEXT, hover);
            let st = Stroke::new(1.6, arrow_col);
            ui.painter()
                .line_segment([pos2(c.x - 2.2, c.y - 4.0), pos2(c.x + 1.6, c.y)], st);
            ui.painter()
                .line_segment([pos2(c.x - 2.2, c.y + 4.0), pos2(c.x + 1.6, c.y)], st);

            let mut title = day.format("%A, %B %-d").to_string();
            if day == today {
                title.push_str(" \u{00b7} Today");
            } else if day == today + Duration::days(1) {
                title.push_str(" \u{00b7} Tomorrow");
            } else if day == today - Duration::days(1) {
                title.push_str(" \u{00b7} Yesterday");
            }
            let title_color = if day == today {
                mix(TEXT, RED, 0.32)
            } else {
                TEXT
            };
            let total = rows.len();
            let done = rows.iter().filter(|r| r.done).count();
            let right_w = if total > 0 { 90.0 } else { 0.0 };
            let title_max = (rect.width() - 34.0 - right_w).max(40.0);
            let g = galley_single(
                ui,
                &title,
                FontId::new(14.5, FontFamily::Proportional),
                title_color,
                title_max,
            );
            ui.painter().galley(
                pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0),
                g,
                title_color,
            );
            if total > 0 {
                let all_done = done == total;
                let txt = format!("{done} / {total} done");
                let col = if all_done { GREEN } else { MUTED };
                let font = FontId::new(12.0, FontFamily::Proportional);
                let tw = text_width(ui, &txt, font.clone()) + 1.0;
                let tg = galley_single(ui, &txt, font, col, tw);
                ui.painter().galley(
                    pos2(
                        rect.right() - 12.0 - tg.size().x,
                        rect.center().y - tg.size().y / 2.0,
                    ),
                    tg,
                    col,
                );
            }
            let resp = resp.on_hover_text("Show day tasks");
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.day_panel_collapsed = false;
            }
            return;
        }

        let mut pending_drag: Option<(Id, Option<NaiveDate>)> = None;
        let mut pending_popup: Option<(Id, Pos2)> = None;
        let mut pending_select_task: Option<Id> = None;
        let select_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);

        // Header
        let mut collapse_now = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if disclosure(ui, true, MUTED)
                .on_hover_text("Hide day tasks")
                .clicked()
            {
                collapse_now = true;
            }
            ui.label(
                RichText::new(day.format("%A, %B %-d").to_string())
                    .size(18.0)
                    .strong()
                    .color(if day == today { mix(TEXT, RED, 0.28) } else { TEXT }),
            );
            if day == today {
                tag(ui, "Today", RED, false);
            } else if day == today + Duration::days(1) {
                tag(ui, "Tomorrow", MUTED, false);
            } else if day == today - Duration::days(1) {
                tag(ui, "Yesterday", MUTED, false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let total = rows.len();
                let done = rows.iter().filter(|r| r.done).count();
                if total > 0 {
                    let all_done = done == total;
                    ui.label(
                        RichText::new(format!("{done} / {total} done"))
                            .size(12.5)
                            .color(if all_done { GREEN } else { MUTED }),
                    );
                    progress_bar(
                        ui,
                        80.0,
                        6.0,
                        done as f32 / total as f32,
                        if all_done { GREEN } else { ACCENT },
                    );
                }
            });
        });
        if collapse_now {
            self.day_panel_collapsed = true;
            return;
        }
        ui.add_space(2.0);

        let add_h = if matches!(self.new_repeat, Repeat::Weekly(_)) {
            112.0
        } else {
            86.0
        };
        let list_h = (ui.available_height() - add_h).max(50.0);

        ScrollArea::vertical()
            .id_salt("day_scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut pending_delete: Option<Id> = None;

                // ---------- Overdue ----------
                if !overdue_rows.is_empty() {
                    ui.label(RichText::new("OVERDUE").size(10.5).strong().color(AMBER));
                    for row in &overdue_rows {
                        let mut toggle = false;
                        let mut move_to: Option<NaiveDate> = None;
                        let mut del = false;
                        let row_resp = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            if check_box(ui, row.done, row.color, 18.0).clicked() {
                                toggle = true;
                            }
                            let title_w = (ui.available_width() - 270.0).max(90.0);
                            let title_resp =
                                task_title_resp(ui, row, title_w, TEXT, false);
                            if title_resp.drag_started() {
                                pending_drag = Some((
                                    row.id.clone(),
                                    Some(row.start.unwrap_or(today)),
                                ));
                            }
                            if title_resp.clicked() {
                                if select_mod {
                                    pending_select_task = Some(row.id.clone());
                                } else {
                                    pending_popup = Some((
                                        row.id.clone(),
                                        title_resp.rect.left_bottom() + vec2(0.0, 6.0),
                                    ));
                                }
                            }
                            if row.time.is_some() {
                                tag(ui, &format_duration(row.duration_min), MUTED, false)
                                    .on_hover_text("Allocated time");
                            }
                            if let Some(s) = row.start {
                                tag(ui, &format!("was {}", short_date(s)), FAINT, false);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if text_button(ui, "×", FAINT, 13.0)
                                    .on_hover_text("Delete task")
                                    .clicked()
                                {
                                    del = true;
                                }
                                if text_button(ui, "Tomorrow", MUTED, 12.0).clicked() {
                                    move_to = Some(today + Duration::days(1));
                                }
                                if text_button(ui, "Today", ACCENT, 12.0).clicked() {
                                    move_to = Some(today);
                                }
                            });
                        });
                        if self.selected_tasks.contains(&row.id) {
                            selection_outline(ui, row_resp.response.rect);
                        }
                        if toggle {
                            self.toggle_task(&row.id, today);
                        }
                        if let Some(d) = move_to {
                            if let Some(i) = self.db.task_index(&row.id) {
                                self.db.tasks[i].start = Some(d);
                                self.mark_dirty();
                            }
                        }
                        if del {
                            pending_delete = Some(row.id.clone());
                        }
                    }
                    ui.add_space(4.0);
                }

                // ---------- Deadline today (not planned today) ----------
                if !due_rows.is_empty() {
                    ui.label(RichText::new("DUE").size(10.5).strong().color(AMBER));
                    for row in &due_rows {
                        let mut toggle = false;
                        let row_resp = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            if check_box(ui, row.done, row.color, 18.0).clicked() {
                                toggle = true;
                            }
                            let title_w = (ui.available_width() - 270.0).max(90.0);
                            let title_resp =
                                task_title_resp(ui, row, title_w, TEXT, false);
                            if title_resp.drag_started() {
                                pending_drag = Some((
                                    row.id.clone(),
                                    Some(row.start.unwrap_or(day)),
                                ));
                            }
                            if title_resp.clicked() {
                                if select_mod {
                                    pending_select_task = Some(row.id.clone());
                                } else {
                                    pending_popup = Some((
                                        row.id.clone(),
                                        title_resp.rect.left_bottom() + vec2(0.0, 6.0),
                                    ));
                                }
                            }
                            let (d, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(d.center(), 3.0, row.color);
                            text_trunc(ui, &row.project_name, 11.5, FAINT, 80.0, false);
                            if row.time.is_some() {
                                tag(ui, &format_duration(row.duration_min), MUTED, false)
                                    .on_hover_text("Allocated time");
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(s) = row.start {
                                    ui.label(
                                        RichText::new(format!("planned {}", short_date(s)))
                                            .size(11.5)
                                            .color(FAINT),
                                    );
                                }
                            });
                        });
                        if self.selected_tasks.contains(&row.id) {
                            selection_outline(ui, row_resp.response.rect);
                        }
                        if toggle {
                            self.toggle_task(&row.id, day);
                        }
                    }
                    ui.add_space(4.0);
                }

                // ---------- Planned tasks ----------
                if rows.is_empty() && due_rows.is_empty() && overdue_rows.is_empty() {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Nothing planned for this day yet.")
                            .size(13.5)
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new(
                            "Add a task below, drag a task onto this day, or drag a note here to make a task.",
                        )
                        .size(12.0)
                        .color(FAINT),
                    );
                }

                if !rows.is_empty() && (!overdue_rows.is_empty() || !due_rows.is_empty()) {
                    ui.label(
                        RichText::new("PLANNED")
                            .size(10.5)
                            .strong()
                            .color(MUTED),
                    );
                }
                for row in &rows {
                    let mut toggle = false;
                    let mut pick: Option<(Pos2, NaiveDate)> = None;
                    let row_resp = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        ui.set_width(ui.available_width());
                        if check_box(ui, row.done, row.color, 18.0).clicked() {
                            toggle = true;
                        }
                        let title_w = (ui.available_width() - 270.0).max(120.0);
                        let title_resp = task_title_resp(
                            ui,
                            row,
                            title_w,
                            if row.done { FAINT } else { TEXT },
                            row.done,
                        );
                        if title_resp.drag_started() {
                            pending_drag = Some((
                                row.id.clone(),
                                Some(if row.repeating {
                                    day
                                } else {
                                    row.start.unwrap_or(day)
                                }),
                            ));
                        }
                        if title_resp.clicked() {
                            if select_mod {
                                pending_select_task = Some(row.id.clone());
                            } else {
                                pending_popup = Some((
                                    row.id.clone(),
                                    title_resp.rect.left_bottom() + vec2(0.0, 6.0),
                                ));
                            }
                        }
                        let (d, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 3.0, row.color);
                        text_trunc(ui, &row.project_name, 11.5, FAINT, 86.0, false);
                        if row.time.is_some() {
                            tag(ui, &format_duration(row.duration_min), MUTED, false)
                                .on_hover_text("Allocated time");
                        }
                        if row.repeating {
                            tag(ui, &row.repeat_label, PURPLE, false);
                        }
                        if !row.repeating {
                            if let Some(deadline) = row.deadline {
                                let color = if row.done {
                                    FAINT
                                } else if deadline < today {
                                    RED
                                } else if deadline <= today + Duration::days(2) {
                                    AMBER
                                } else {
                                    MUTED
                                };
                                let r = tag(
                                    ui,
                                    &format!("due {}", short_date(deadline)),
                                    color,
                                    true,
                                );
                                let r_rect = r.rect;
                                if r.on_hover_text("Click to change deadline").clicked() {
                                    pick =
                                        Some((r_rect.left_bottom() + vec2(0.0, 6.0), deadline));
                                }
                            }
                        }
                    });
                    self.day_task_rects
                        .push((row.id.clone(), row_resp.response.rect));
                    if self.selected_tasks.contains(&row.id) {
                        selection_outline(ui, row_resp.response.rect);
                    }
                    if toggle {
                        self.toggle_task(&row.id, day);
                    }
                    if let Some((pos, d)) = pick {
                        let pos = clamp_popup(&ctx, pos, vec2(262.0, 312.0));
                        self.date_pick = Some(DatePick {
                            target: PickTarget::TaskDeadline(row.id.clone()),
                            month: month_start(d),
                            pos,
                            opened: now_time(&ctx),
                        });
                    }
                }

                if let Some(id) = pending_delete {
                    self.db.delete_task(&id);
                    self.selected_tasks.remove(&id);
                    if let Some(p) = &self.task_popup {
                        if p.task == id {
                            self.task_popup = None;
                        }
                    }
                    self.mark_dirty();
                }
            });

        if let Some(id) = pending_select_task {
            self.toggle_task_selection(&id);
        }
        if let Some((id, from)) = pending_drag {
            self.start_drag(&id, from);
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }

        ui.add_space(4.0);
        self.add_task_form(ui);
    }

    /// Text field + options to add a task to the selected day.
    fn add_task_form(&mut self, ui: &mut Ui) {
        let day = self.anchor;
        let ctx = ui.ctx().clone();
        let mut proj_id = self
            .new_project
            .clone()
            .filter(|id| self.db.project(id).is_some())
            .or_else(|| self.default_project());

        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.new_title)
                .id(egui::Id::unique("new_task_title"))
                .hint_text(
                    RichText::new(format!("Add a task for {}…", short_date(day)))
                        .size(13.5)
                        .color(FAINT),
                )
                .desired_width(f32::INFINITY)
                .frame(Frame::NONE.fill(INPUT).corner_radius(8).inner_margin(8)),
        );
        if self.focus_new_title {
            resp.request_focus();
            self.focus_new_title = false;
        }
        let mut submit = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            ui.set_width(ui.available_width());

            // Project chooser
            let cur_name = proj_id
                .as_ref()
                .and_then(|id| self.db.project(id))
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "No project".into());
            let mut chosen: Option<Id> = None;
            egui::ComboBox::from_id_salt("new_task_proj")
                .selected_text(RichText::new(cur_name).size(12.0))
                .width(122.0)
                .show_ui(ui, |ui| {
                    for p in &self.db.projects {
                        if ui
                            .selectable_label(proj_id.as_ref() == Some(&p.id), &p.name)
                            .clicked()
                        {
                            chosen = Some(p.id.clone());
                        }
                    }
                });
            if let Some(c) = chosen {
                self.new_project = Some(c.clone());
                proj_id = Some(c);
            }

            // Repeat
            repeat_combo(
                ui,
                egui::Id::unique("new_task_repeat"),
                &mut self.new_repeat,
                day,
            );
            if let Repeat::Weekly(days) = &mut self.new_repeat {
                let mut d = *days;
                if weekday_toggles(ui, &mut d, ACCENT) {
                    if d.iter().any(|x| *x) {
                        *days = d;
                    } else {
                        *days = [false; 7];
                        days[day.weekday().num_days_from_monday() as usize % 7] = true;
                    }
                }
            }

            // Deadline
            let (dl_label, dl_color) = match self.new_deadline {
                Some(d) => (format!("due {}", short_date(d)), AMBER),
                None => ("deadline…".into(), MUTED),
            };
            let r = tag(ui, &dl_label, dl_color, true);
            let r_rect = r.rect;
            if r.on_hover_text("Hard deadline (separate from the planned day)")
                .clicked()
            {
                let pos = clamp_popup(
                    &ctx,
                    r_rect.left_bottom() + vec2(0.0, 6.0),
                    vec2(262.0, 312.0),
                );
                self.date_pick = Some(DatePick {
                    target: PickTarget::NewTaskDeadline,
                    month: month_start(self.new_deadline.unwrap_or(day)),
                    pos,
                    opened: now_time(&ctx),
                });
            }
            if self.new_deadline.is_some() && text_button(ui, "×", FAINT, 12.0).clicked() {
                self.new_deadline = None;
            }

            // Add button (right aligned)
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can = !self.new_title.trim().is_empty() && proj_id.is_some();
                let b = ui.add_enabled(
                    can,
                    egui::Button::new(
                        RichText::new("Add")
                            .size(12.5)
                            .strong()
                            .color(Color32::from_rgb(0x10, 0x14, 0x1c)),
                    )
                    .fill(ACCENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(7),
                );
                if b.clicked() {
                    submit = true;
                }
            });
        });

        if submit && !self.new_title.trim().is_empty() {
            self.submit_new_task(day, proj_id);
        }
    }
}
