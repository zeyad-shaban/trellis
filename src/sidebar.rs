//! Left sidebar: quick capture + project list grouped by category.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{
    CategoryDrag, DatePick, PickTarget, TrellisApp, clamp_popup, now_time, short_date,
};
use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

impl TrellisApp {
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let today = today();

        // Keep the capture target valid.
        if self
            .capture_project
            .as_ref()
            .map_or(true, |id| self.db.project(id).is_none())
        {
            self.capture_project = self.default_project();
        }

        self.capture_card(ui, today);
        ui.add_space(8.0);
        self.projects_list(ui, today);
    }

    fn capture_card(&mut self, ui: &mut Ui, today: NaiveDate) {
        let mut save = false;
        Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Header: CAPTURE + target project dropdown
                let mut chosen_target: Option<Id> = None;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CAPTURE").size(10.5).strong().color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cur = self
                            .capture_project
                            .as_ref()
                            .and_then(|id| self.db.project(id));
                        let cur_name = cur
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "No project".into());
                        let cur_color = cur.map(|p| project_color(p.color)).unwrap_or(FAINT);
                        egui::ComboBox::from_id_salt("capture_proj")
                            .selected_text(RichText::new(cur_name).size(11.5).color(cur_color))
                            .width(116.0)
                            .show_ui(ui, |ui| {
                                for p in &self.db.projects {
                                    if ui
                                        .selectable_label(
                                            self.capture_project.as_ref() == Some(&p.id),
                                            &p.name,
                                        )
                                        .clicked()
                                    {
                                        chosen_target = Some(p.id.clone());
                                    }
                                }
                            });
                    });
                });
                if let Some(c) = chosen_target {
                    self.capture_project = Some(c);
                }

                ui.add_space(2.0);
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut self.capture_text)
                        .hint_text(
                            RichText::new("Dump a thought, idea, anything…")
                                .size(12.5)
                                .color(FAINT),
                        )
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .frame(Frame::NONE.fill(INPUT).corner_radius(8).inner_margin(7)),
                );
                if resp.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command)
                {
                    save = true;
                }

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let label = match self.capture_date {
                        Some(d) => format!("Work on {}", short_date(d)),
                        None => "Revisit…".into(),
                    };
                    let color = if self.capture_date.is_some() {
                        ACCENT
                    } else {
                        MUTED
                    };
                    let r = tag(ui, &label, color, true);
                    let r_rect = r.rect;
                    if r.on_hover_text("Optional: also plan a task for that day")
                        .clicked()
                    {
                        let pos = clamp_popup(
                            ui.ctx(),
                            r_rect.left_bottom() + vec2(0.0, 6.0),
                            vec2(262.0, 312.0),
                        );
                        self.date_pick = Some(DatePick {
                            target: PickTarget::CaptureDate,
                            month: month_start(self.capture_date.unwrap_or(today)),
                            pos,
                            opened: now_time(ui.ctx()),
                        });
                    }
                    if self.capture_date.is_some() && text_button(ui, "×", FAINT, 12.0).clicked() {
                        self.capture_date = None;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can =
                            !self.capture_text.trim().is_empty() && self.capture_project.is_some();
                        let btn = ui.add_enabled(
                            can,
                            egui::Button::new(
                                RichText::new("Save")
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::from_rgb(0x10, 0x14, 0x1c)),
                            )
                            .fill(ACCENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(7),
                        );
                        if btn.clicked() {
                            save = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Goes into the project's notes · Ctrl+Enter")
                        .size(10.5)
                        .color(FAINT),
                );
            });

        if save {
            let ctx = ui.ctx().clone();
            self.save_capture(&ctx);
        }
    }

    fn save_capture(&mut self, ctx: &egui::Context) {
        let Some(pid) = self.capture_project.clone() else {
            return;
        };
        let text = self.capture_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(proj) = self.db.project(&pid) else {
            return;
        };
        let pname = proj.name.clone();
        let revisit = self.capture_date;
        let _ = self.db.capture(&pid, &text, revisit);
        self.capture_text.clear();
        self.capture_date = None;
        let msg = match revisit {
            Some(d) => format!("Saved to {pname} · task on {}", short_date(d)),
            None => format!("Saved to {pname}"),
        };
        self.toast = Some((msg, now_time(ctx) + 2.6));
        self.last_project = Some(pid);
        self.mark_dirty();
    }

    fn projects_list(&mut self, ui: &mut Ui, today: NaiveDate) {
        let mut select: Option<Id> = None;
        let mut add_cat: Option<Id> = None;
        let mut add_commit: Option<(Id, String)> = None;
        let mut cancel_add = false;
        let mut drag_start: Option<Id> = None;
        let mut cat_drag_start: Option<Id> = None;
        let mut start_rename: Option<(Id, String)> = None;
        let mut rename_commit: Option<(Id, String)> = None;
        let mut cancel_rename = false;
        let mut delete_cat_click: Option<Id> = None;
        let mut start_add_category = false;
        let mut add_category_commit: Option<String> = None;
        let mut cancel_add_category = false;
        self.category_rects.clear();
        self.project_rects.clear();

        let cats = self.db.categories.clone();
        const TRASH_H: f32 = 46.0;
        let scroll_h = (ui.available_height() - TRASH_H - 6.0).max(80.0);

        egui::ScrollArea::vertical()
            .id_salt("sidebar_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                for cat in &cats {
                    ui.add_space(8.0);
                    let section_top = ui.cursor().top();
                    let cat_color = category_color(cat);
                    let is_renaming = self.renaming_category.as_deref() == Some(cat.id.as_str());
                    let mut plus_clicked = false;
                    let mut delete_clicked = false;
                    let mut label_double_clicked = false;

                    if is_renaming {
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, cat_color);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.rename_category_name)
                                    .hint_text("Category name…")
                                    .desired_width((ui.available_width() - 4.0).max(60.0))
                                    .frame(
                                        Frame::NONE
                                            .fill(INPUT)
                                            .corner_radius(8)
                                            .inner_margin(6),
                                    ),
                            );
                            if self.focus_rename_category {
                                resp.request_focus();
                                self.focus_rename_category = false;
                            }
                            if resp.lost_focus() {
                                let name = self.rename_category_name.trim().to_string();
                                if name.is_empty() {
                                    cancel_rename = true;
                                } else {
                                    rename_commit = Some((cat.id.clone(), name));
                                }
                            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel_rename = true;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            if drag_grip(ui)
                                .on_hover_text("Drag to reorder this category")
                                .drag_started()
                            {
                                cat_drag_start = Some(cat.id.clone());
                            }
                            let (dot, _) =
                                ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, cat_color);
                            let label = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(cat.label().to_uppercase())
                                            .size(10.5)
                                            .strong()
                                            .color(MUTED),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text("Double-click to rename");
                            if label.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if label.double_clicked() {
                                label_double_clicked = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if text_button(ui, "+", MUTED, 17.0)
                                    .on_hover_text(format!(
                                        "New project in {}",
                                        cat.label().to_lowercase()
                                    ))
                                    .clicked()
                                {
                                    plus_clicked = true;
                                }
                                let confirming =
                                    self.confirm_delete_category.as_deref() == Some(cat.id.as_str());
                                if text_button(
                                    ui,
                                    "×",
                                    if confirming { RED } else { FAINT },
                                    14.0,
                                )
                                .on_hover_text(if confirming {
                                    "Click again to delete category (its projects move to the first remaining category)"
                                } else if cats.len() <= 1 {
                                    "Keep at least one category"
                                } else {
                                    "Delete category"
                                })
                                .clicked()
                                {
                                    delete_clicked = true;
                                }
                            });
                        });
                    }
                    if label_double_clicked {
                        start_rename = Some((cat.id.clone(), cat.name.clone()));
                    }
                    if plus_clicked {
                        add_cat = Some(cat.id.clone());
                    }
                    if delete_clicked {
                        delete_cat_click = Some(cat.id.clone());
                    }

                    let projects: Vec<(Id, String, u8)> = self
                        .db
                        .projects
                        .iter()
                        .filter(|p| p.category == cat.id)
                        .map(|p| (p.id.clone(), p.name.clone(), p.color))
                        .collect();

                    for (id, name, color) in &projects {
                        let selected = self.selected_project.as_deref() == Some(id.as_str());
                        let c = project_color(*color);
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 30.0),
                            Sense::click_and_drag(),
                        );
                        self.project_rects
                            .push((id.clone(), cat.id.clone(), rect));
                        let hover = ui
                            .ctx()
                            .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
                        let fill = if selected {
                            mix(CARD, c, 0.16)
                        } else {
                            mix(Color32::TRANSPARENT, CARD, hover)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
                        if selected {
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(8),
                                Stroke::new(1.0, alpha(c, 130)),
                                StrokeKind::Inside,
                            );
                        }
                        ui.painter()
                            .circle_filled(pos2(rect.left() + 14.0, rect.center().y), 4.0, c);
                        let text_color = if selected {
                            TEXT
                        } else {
                            mix(MUTED, TEXT, 0.35 + 0.55 * hover)
                        };
                        let g = galley_single(
                            ui,
                            name,
                            FontId::new(13.5, FontFamily::Proportional),
                            text_color,
                            (rect.width() - 46.0).max(20.0),
                        );
                        ui.painter().galley(
                            pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0),
                            g,
                            text_color,
                        );
                        // Small dot on the right when something was done for this project today.
                        if self.db.any_completion_on(id, today) {
                            ui.painter().circle_filled(
                                pos2(rect.right() - 13.0, rect.center().y),
                                2.5,
                                alpha(c, 220),
                            );
                        }
                        if resp.dragged() {
                            ui.ctx().set_cursor_icon(CursorIcon::Default);
                        } else if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.drag_started() {
                            drag_start = Some(id.clone());
                        }
                        if resp.clicked() {
                            select = Some(id.clone());
                        }
                    }

                    if self.adding_project.as_deref() == Some(cat.id.as_str()) {
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.new_project_name)
                                    .hint_text("Project name…")
                                    .desired_width((ui.available_width() - 4.0).max(60.0))
                                    .frame(
                                        Frame::NONE
                                            .fill(INPUT)
                                            .corner_radius(8)
                                            .inner_margin(6),
                                    ),
                            );
                            if self.focus_add_project {
                                resp.request_focus();
                                self.focus_add_project = false;
                            }
                            if resp.lost_focus() {
                                // Commit on Enter or when clicking away, unless nothing was typed.
                                let name = self.new_project_name.trim().to_string();
                                if name.is_empty() {
                                    cancel_add = true;
                                } else {
                                    add_commit = Some((cat.id.clone(), name));
                                }
                            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel_add = true;
                            }
                        });
                    } else if projects.is_empty() {
                        ui.label(
                            RichText::new("No projects yet — press + to add one")
                                .size(11.5)
                                .color(FAINT),
                        );
                    }

                    let section_bottom = ui.cursor().min.y + 2.0;
                    self.category_rects.push((
                        cat.id.clone(),
                        egui::Rect::from_min_max(
                            pos2(ui.max_rect().left(), section_top),
                            pos2(ui.max_rect().right(), section_bottom),
                        ),
                    ));
                }

                ui.add_space(10.0);
                if self.adding_category {
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.new_category_name)
                                .hint_text("New category name…")
                                .desired_width((ui.available_width() - 4.0).max(60.0))
                                .frame(
                                    Frame::NONE
                                        .fill(INPUT)
                                        .corner_radius(8)
                                        .inner_margin(6),
                                ),
                        );
                        if self.focus_add_category {
                            resp.request_focus();
                            self.focus_add_category = false;
                        }
                        if resp.lost_focus() {
                            let name = self.new_category_name.trim().to_string();
                            if name.is_empty() {
                                cancel_add_category = true;
                            } else {
                                add_category_commit = Some(name);
                            }
                        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            cancel_add_category = true;
                        }
                    });
                } else if soft_button(ui, "+ New category", MUTED).clicked() {
                    start_add_category = true;
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new(
                        "Click a project to open its tasks + notes.\nDouble-click a category to rename it.\nDrag category grips or projects to reorder them; drop a project on another category to move it.\nDrag notes onto days to make tasks, or tasks onto notes to turn them into notes.\nHold Alt while dragging tasks or notes to duplicate (Ctrl+Z undoes the copy).",
                    )
                    .size(11.0)
                    .color(FAINT),
                );
            });

        // Fixed drag-to-delete zone at the bottom of the sidebar.
        ui.add_space(6.0);
        let zone_w = ui.available_width().max(80.0);
        let zone_h = TRASH_H.min(ui.available_height().max(34.0));
        let (trash_rect, trash_resp) =
            ui.allocate_exact_size(vec2(zone_w, zone_h), Sense::hover());
        self.trash_rect = Some(trash_rect);
        let dragging = self.drag.is_some()
            || self.note_drag.is_some()
            || self.project_drag.is_some()
            || self.time_drag.is_some();
        let pointer = ui.ctx().input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let hot = dragging && pointer.map_or(false, |p| trash_rect.contains(p));
        let hot_t = ui
            .ctx()
            .animate_bool_with_time(trash_resp.id.with("hot"), hot, 0.1);
        let bg = mix(CARD, RED, 0.22 * hot_t);
        let stroke_col = mix(BORDER, RED, hot_t);
        ui.painter()
            .rect_filled(trash_rect, CornerRadius::same(10), bg);
        ui.painter().rect_stroke(
            trash_rect,
            CornerRadius::same(10),
            Stroke::new(if hot_t > 0.5 { 1.6 } else { 1.0 }, stroke_col),
            StrokeKind::Inside,
        );
        paint_trash_can(
            ui.painter(),
            pos2(trash_rect.left() + 22.0, trash_rect.center().y),
            18.0,
            mix(MUTED, RED, hot_t.max(0.25)),
        );
        let tx = trash_rect.left() + 38.0;
        let max_w = (trash_rect.right() - tx - 8.0).max(40.0);
        let drag_count = self.drag.as_ref().map_or(0, |d| d.group.len());
        let title = if drag_count > 1 {
            format!("Drop to delete {drag_count} tasks")
        } else {
            "Drag here to delete".to_string()
        };
        text_at(
            ui,
            &title,
            pos2(tx, trash_rect.center().y - 15.0),
            11.8,
            mix(MUTED, Color32::from_rgb(0xff, 0xd6, 0xdc), hot_t),
            max_w,
        );
        text_at(
            ui,
            "Ctrl+Z to undo",
            pos2(tx, trash_rect.center().y + 3.0),
            10.5,
            mix(FAINT, alpha(RED, 210), hot_t),
            max_w,
        );
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::Default);
        }
        let _ = trash_resp.on_hover_text(
            "Drop a project, task, or note here to delete it. Ctrl+click tasks to select several, then drag them here together. Press Ctrl+Z to undo.",
        );

        if let Some((id, name)) = start_rename {
            self.renaming_category = Some(id);
            self.rename_category_name = name;
            self.focus_rename_category = true;
            self.confirm_delete_category = None;
        }
        if cancel_rename {
            self.renaming_category = None;
            self.rename_category_name.clear();
        }
        if let Some((id, name)) = rename_commit {
            self.db.rename_category(&id, &name);
            self.renaming_category = None;
            self.rename_category_name.clear();
            self.mark_dirty();
        }
        if let Some(id) = delete_cat_click {
            if self.confirm_delete_category.as_deref() == Some(id.as_str()) {
                if self.db.delete_category(&id) {
                    self.confirm_delete_category = None;
                    if self.renaming_category.as_deref() == Some(id.as_str()) {
                        self.renaming_category = None;
                    }
                    if self.adding_project.as_deref() == Some(id.as_str()) {
                        self.adding_project = None;
                    }
                    self.toast = Some(("Category deleted".into(), -1.0));
                    self.mark_dirty();
                } else {
                    self.confirm_delete_category = None;
                    self.toast = Some(("Keep at least one category".into(), -1.0));
                }
            } else {
                self.confirm_delete_category = Some(id);
            }
        } else if self.confirm_delete_category.is_some()
            && ui.ctx().input(|i| i.pointer.any_click())
        {
            // Clicking somewhere else cancels the pending delete.
            self.confirm_delete_category = None;
        }
        if start_add_category {
            self.adding_category = true;
            self.new_category_name.clear();
            self.focus_add_category = true;
        }
        if cancel_add_category {
            self.adding_category = false;
            self.new_category_name.clear();
        }
        if let Some(name) = add_category_commit {
            let c = self.db.add_category(&name);
            self.adding_category = false;
            self.new_category_name.clear();
            self.toast = Some((format!("Added category {}", c.name), -1.0));
            self.mark_dirty();
        }
        if let Some(id) = cat_drag_start {
            if let Some(c) = self.db.category(&id) {
                self.category_drag = Some(CategoryDrag {
                    category: id,
                    name: c.label().to_string(),
                    color: category_color(c),
                });
            }
        }
        if let Some(id) = drag_start {
            if let Some(p) = self.db.project(&id) {
                self.project_drag = Some(crate::ProjectDrag {
                    project: id,
                    name: p.name.clone(),
                    color: project_color(p.color),
                    from: p.category.clone(),
                });
            }
        }

        if let Some(cat) = add_cat {
            self.adding_project = Some(cat);
            self.new_project_name.clear();
            self.focus_add_project = true;
        }
        if cancel_add {
            self.adding_project = None;
            self.new_project_name.clear();
        }
        if let Some((cat, name)) = add_commit {
            let p = self.db.add_project(&cat, &name);
            self.adding_project = None;
            self.new_project_name.clear();
            select = Some(p.id);
            self.mark_dirty();
        }
        if let Some(id) = select {
            self.toggle_select_project(&id);
        }
    }

    fn toggle_select_project(&mut self, id: &str) {
        if self.selected_project.as_deref() == Some(id) {
            self.selected_project = None;
            self.link_view = None;
            self.task_popup = None;
            self.confirm_delete = None;
            self.project_focus = false;
        } else {
            self.selected_project = Some(id.to_string());
            self.last_project = Some(id.to_string());
            self.capture_project = Some(id.to_string());
            self.link_view = None;
            self.task_popup = None;
            self.confirm_delete = None;
        }
    }
}
