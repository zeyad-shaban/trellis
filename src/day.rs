//! Selected-day checklist: overdue, due, planned tasks, inline task editor and the add form.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{DatePick, PickTarget, TrellisApp, clamp_popup, now_time, short_date};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2,
    RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

/// Dropdown for a task's repeat rule. Returns true when the rule changed.
fn repeat_combo(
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
fn weekday_toggles(ui: &mut Ui, days: &mut [bool; 7], color: Color32) -> bool {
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
                pos2(rect.center().x - g.size().x / 2.0, rect.center().y - g.size().y / 2.0),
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

impl TrellisApp {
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

        // Header
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(day.format("%A, %B %-d").to_string())
                    .size(18.0)
                    .strong()
                    .color(TEXT),
            );
            if day == today {
                tag(ui, "Today", ACCENT, false);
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
        ui.add_space(2.0);

        // Reserve room at the bottom for the edit form (when open) or the add form.
        let editing_weekly = self
            .editing
            .as_ref()
            .and_then(|id| self.db.task_index(id))
            .map(|i| matches!(self.db.tasks[i].repeat, Repeat::Weekly(_)));
        let add_h = match editing_weekly {
            Some(true) => 250.0,
            Some(false) => 220.0,
            None if matches!(self.new_repeat, Repeat::Weekly(_)) => 112.0,
            None => 86.0,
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
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            if check_box(ui, row.done, row.color, 18.0).clicked() {
                                toggle = true;
                            }
                            let title_w = (ui.available_width() - 250.0).max(90.0);
                            ui.allocate_ui_with_layout(
                                vec2(title_w, 22.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    text_trunc(ui, &row.title, 14.0, TEXT, title_w - 4.0, false);
                                },
                            );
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
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            if check_box(ui, row.done, row.color, 18.0).clicked() {
                                toggle = true;
                            }
                            let title_w = (ui.available_width() - 260.0).max(90.0);
                            ui.allocate_ui_with_layout(
                                vec2(title_w, 22.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    text_trunc(ui, &row.title, 14.0, TEXT, title_w - 4.0, false);
                                },
                            );
                            let (d, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(d.center(), 3.0, row.color);
                            text_trunc(ui, &row.project_name, 11.5, FAINT, 80.0, false);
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
                            "Add a task below, or drag a task onto this day in the calendar.",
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
                    let mut open_edit = false;
                    let mut pick: Option<(Pos2, NaiveDate)> = None;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        if check_box(ui, row.done, row.color, 18.0).clicked() {
                            toggle = true;
                        }
                        let title_w = (ui.available_width() - 300.0).max(120.0);
                        ui.allocate_ui_with_layout(
                            vec2(title_w, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                text_trunc(
                                    ui,
                                    &row.title,
                                    14.0,
                                    if row.done { FAINT } else { TEXT },
                                    title_w - 4.0,
                                    row.done,
                                );
                            },
                        );
                        let (d, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 3.0, row.color);
                        text_trunc(ui, &row.project_name, 11.5, FAINT, 86.0, false);
                        if row.repeating {
                            tag(ui, &row.repeat_label, PURPLE, false);
                        }
                        if !row.repeating {
                            if let Some(d) = row.deadline {
                                let color = if row.done {
                                    FAINT
                                } else if d < today {
                                    RED
                                } else if d <= today + Duration::days(2) {
                                    AMBER
                                } else {
                                    MUTED
                                };
                                let r = tag(ui, &format!("due {}", short_date(d)), color, true);
                                let r_rect = r.rect;
                                if r.on_hover_text("Click to change deadline").clicked() {
                                    pick = Some((r_rect.left_bottom() + vec2(0.0, 6.0), d));
                                }
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if text_button(ui, "Edit", FAINT, 12.0).clicked() {
                                open_edit = true;
                            }
                        });
                    });
                    if toggle {
                        self.toggle_task(&row.id, day);
                    }
                    if open_edit {
                        self.editing = Some(row.id.clone());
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
                    if self.editing.as_deref() == Some(id.as_str()) {
                        self.editing = None;
                    }
                    self.mark_dirty();
                }
            });

        ui.add_space(4.0);
        // The editor takes the place of the add form so it is never clipped by the list.
        if let Some(id) = self.editing.clone() {
            if self.db.task_index(&id).is_some() {
                self.edit_task_form(ui, &id);
            } else {
                self.editing = None;
                self.add_task_form(ui);
            }
        } else {
            self.add_task_form(ui);
        }
    }

    /// Expanded editor shown at the bottom of the day panel when "Edit" is clicked.
    fn edit_task_form(&mut self, ui: &mut Ui, id: &str) {
        let Some(idx) = self.db.task_index(id) else {
            return;
        };
        let today = today();
        let ctx = ui.ctx().clone();
        let mut close = false;
        let mut delete = false;
        let fallback_wd = self.db.tasks[idx]
            .start
            .unwrap_or(today)
            .weekday()
            .num_days_from_monday() as usize;

        Frame::NONE
            .fill(CARD)
            .corner_radius(10)
            .inner_margin(10)
            .stroke(Stroke::new(1.0, BORDER_HI))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.db.tasks[idx].title)
                            .hint_text("Task title")
                            .desired_width(f32::INFINITY)
                            .frame(Frame::NONE.fill(INPUT).corner_radius(7).inner_margin(7)),
                    )
                    .changed()
                {
                    self.mark_dirty();
                }
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut self.db.tasks[idx].notes)
                            .hint_text("Details (optional)")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .frame(Frame::NONE.fill(INPUT).corner_radius(7).inner_margin(7)),
                    )
                    .changed()
                {
                    self.mark_dirty();
                }
                ui.add_space(4.0);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 5.0);

                    // Project
                    let cur_name = self
                        .db
                        .project(&self.db.tasks[idx].project)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    let mut new_proj: Option<Id> = None;
                    egui::ComboBox::from_id_salt(("edit_proj", id))
                        .selected_text(RichText::new(cur_name).size(12.0))
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for p in &self.db.projects {
                                if ui
                                    .selectable_label(self.db.tasks[idx].project == p.id, &p.name)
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
                            &ctx,
                            sr_rect.left_bottom() + vec2(0.0, 6.0),
                            vec2(262.0, 312.0),
                        );
                        let month = month_start(self.db.tasks[idx].start.unwrap_or(today));
                        self.date_pick = Some(DatePick {
                            target: PickTarget::TaskStart(id.to_string()),
                            month,
                            pos,
                            opened: now_time(&ctx),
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
                            &ctx,
                            dr_rect.left_bottom() + vec2(0.0, 6.0),
                            vec2(262.0, 312.0),
                        );
                        self.date_pick = Some(DatePick {
                            target: PickTarget::TaskDeadline(id.to_string()),
                            month: month_start(dl.unwrap_or(today)),
                            pos,
                            opened: now_time(&ctx),
                        });
                    }

                    // Repeat
                    let mut rep = self.db.tasks[idx].repeat;
                    if repeat_combo(ui, egui::Id::unique(("edit_rep", id)), &mut rep, today) {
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

                ui.add_space(6.0);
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

        if delete {
            self.db.delete_task(id);
            self.editing = None;
            self.mark_dirty();
        } else if close {
            self.editing = None;
        }
    }

    /// Text field + options to add a task to the selected day.
    fn add_task_form(&mut self, ui: &mut Ui) {
        let day = self.anchor;
        let ctx = ui.ctx().clone();
        let mut proj_id = self.default_project();

        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.new_title)
                .id(egui::Id::unique("new_task_title"))
                .hint_text(RichText::new(format!("Add a task for {}…", short_date(day))).size(13.5).color(FAINT))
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
                proj_id = Some(c);
            }

            // Repeat
            repeat_combo(ui, egui::Id::unique("new_task_repeat"), &mut self.new_repeat, day);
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
            if r.on_hover_text("Hard deadline (separate from the planned day)").clicked() {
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
