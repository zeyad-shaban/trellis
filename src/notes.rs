//! Right-hand project panel: progress, nested notes, links + pasted screenshots,
//! plus a full-width focus mode for writing.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{
    RowData, TrellisApp, domain_of, friendly_date, now_time, short_date, short_link, texture_for,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Margin,
    Pos2, RichText, ScrollArea, Sense, Stroke, Ui, vec2,
};
use std::collections::HashSet;
use std::path::Path;

#[derive(Default)]
struct NoteAction {
    changed: bool,
    delete: Option<Id>,
    toggle_collapse: Option<Id>,
    add_subnote: Option<Id>,
    open_link: Option<String>,
    preview_image: Option<String>,
    start_drag: Option<Id>,
    rect: Option<egui::Rect>,
}

impl TrellisApp {
    /// Full-window focus mode: the project panel centered at a comfortable writing width.
    pub fn project_focus_ui(&mut self, ui: &mut Ui) {
        let avail = ui.available_size();
        let w = avail.x.min(920.0);
        let pad = ((avail.x - w) * 0.5).max(0.0);
        ui.horizontal(|ui| {
            if pad > 0.0 {
                ui.add_space(pad);
            }
            ui.allocate_ui_with_layout(
                vec2(w, avail.y),
                Layout::top_down(Align::Min),
                |ui| {
                    Frame::NONE
                        .fill(PANEL)
                        .corner_radius(16)
                        .inner_margin(18)
                        .stroke(Stroke::new(1.0, BORDER))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let h = ui.available_height();
                            ui.set_min_height(h);
                            self.right_panel(ui);
                        });
                },
            );
        });
    }

    pub fn right_panel(&mut self, ui: &mut Ui) {
        let Some(pid) = self.selected_project.clone() else {
            return;
        };
        let Some(pidx) = self.db.projects.iter().position(|p| p.id == pid) else {
            self.selected_project = None;
            return;
        };

        if let Some(url) = self.link_view.clone() {
            self.link_view_ui(ui, &url);
            return;
        }

        let today = today();
        let color = project_color(self.db.projects[pidx].color);

        // ----- header -----
        let mut close_project = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("PROJECT").size(10.5).strong().color(MUTED));
            if self.project_focus {
                tag(ui, "Focus", ACCENT, false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if text_button(ui, "×", MUTED, 16.0)
                    .on_hover_text("Close notes")
                    .clicked()
                {
                    close_project = true;
                }
                let tip = if self.project_focus {
                    "Back to planner"
                } else {
                    "Focus on this project"
                };
                if focus_button(ui, self.project_focus)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.project_focus = !self.project_focus;
                }
            });
        });
        if close_project {
            self.selected_project = None;
            self.task_popup = None;
            self.confirm_delete = None;
            self.project_focus = false;
            return;
        }

        let name_resp = ui.add(
            egui::TextEdit::singleline(&mut self.db.projects[pidx].name)
                .hint_text("Project name")
                .font(FontId::proportional(22.0))
                .text_color(TEXT)
                .frame(Frame::NONE)
                .margin(Margin::symmetric(0, 2))
                .desired_width(f32::INFINITY),
        );
        if name_resp.changed() {
            self.mark_dirty();
        }

        let mut delete_now = false;
        let mut cat_changed = false;
        ui.horizontal(|ui| {
            let cur = self.db.projects[pidx].category.clone();
            let cur_cat = self.db.category(&cur).cloned();
            let cur_name = cur_cat
                .as_ref()
                .map(|c| c.label().to_string())
                .unwrap_or_else(|| "Uncategorized".into());
            let cur_color = cur_cat
                .as_ref()
                .map(category_color)
                .unwrap_or(FAINT);
            let cats = self.db.categories.clone();
            let mut new_cat: Option<Id> = None;
            egui::ComboBox::from_id_salt("proj_cat")
                .selected_text(RichText::new(cur_name).size(12.0).color(cur_color))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for c in &cats {
                        if ui
                            .selectable_label(self.db.projects[pidx].category == c.id, &c.name)
                            .clicked()
                        {
                            new_cat = Some(c.id.clone());
                        }
                    }
                });
            if let Some(id) = new_cat {
                if self.db.projects[pidx].category != id {
                    self.db.projects[pidx].category = id;
                    cat_changed = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirming = self.confirm_delete.as_deref() == Some(pid.as_str());
                let label = if confirming {
                    "Click again to delete"
                } else {
                    "Delete project"
                };
                let btn = ui.add(
                    egui::Button::new(
                        RichText::new(label)
                            .size(12.0)
                            .color(if confirming { Color32::WHITE } else { RED }),
                    )
                    .fill(if confirming { RED } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(7),
                );
                if btn.clicked() {
                    if confirming {
                        delete_now = true;
                    } else {
                        self.confirm_delete = Some(pid.clone());
                    }
                }
            });
        });
        if cat_changed {
            self.mark_dirty();
        }
        if delete_now {
            self.db.delete_project(&pid);
            let _ = std::fs::remove_dir_all(project_images_dir(&self.data_dir, &pid));
            self.textures.retain(|k, _| !k.contains(&pid));
            self.selected_project = None;
            self.confirm_delete = None;
            self.task_popup = None;
            self.link_view = None;
            self.preview_image = None;
            self.project_focus = false;
            self.mark_dirty();
            return;
        }

        // ----- progress card -----
        ui.add_space(6.0);
        let (done, planned) = self.db.week_progress(&pid, week_start(today));
        let streak = self.db.streak(&pid, today);
        let activity = self.db.activity(&pid, today, 14);
        Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("This week").size(12.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let txt = if planned >= done {
                            format!("{done} of {planned} done")
                        } else {
                            format!("{done} done")
                        };
                        let all_done = planned > 0 && done >= planned;
                        ui.label(
                            RichText::new(txt)
                                .size(12.5)
                                .strong()
                                .color(if all_done { GREEN } else { TEXT }),
                        );
                    });
                });
                ui.add_space(3.0);
                let ratio = if planned == 0 {
                    0.0
                } else {
                    done as f32 / planned.max(done) as f32
                };
                progress_bar(ui, ui.available_width(), 7.0, ratio, color);
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let streak_txt = if streak > 0 {
                        format!("{streak}-day streak")
                    } else {
                        "No streak yet".into()
                    };
                    ui.label(
                        RichText::new(streak_txt)
                            .size(12.0)
                            .color(if streak >= 2 { AMBER } else { MUTED }),
                    );
                    ui.label(
                        RichText::new(format!("· {done} done"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // 14-day activity bars
                        let max = activity.iter().copied().max().unwrap_or(0).max(1) as f32;
                        let bw = 5.0;
                        let gap = 2.5;
                        let h_max = 20.0;
                        let total_w = 14.0 * bw + 13.0 * gap;
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(total_w, h_max), Sense::hover());
                        for (i, count) in activity.iter().enumerate() {
                            let x = rect.left() + i as f32 * (bw + gap);
                            let h = if *count == 0 {
                                2.0
                            } else {
                                (3.0 + (*count as f32 / max) * (h_max - 3.0)).min(h_max)
                            };
                            let r = egui::Rect::from_min_size(
                                egui::pos2(x, rect.bottom() - h),
                                vec2(bw, h),
                            );
                            let c = if i + 1 == activity.len() {
                                if *count > 0 {
                                    color
                                } else {
                                    mix(CARD, Color32::WHITE, 0.10)
                                }
                            } else if *count > 0 {
                                alpha(color, 190)
                            } else {
                                mix(CARD, Color32::WHITE, 0.05)
                            };
                            ui.painter().rect_filled(r, CornerRadius::same(1), c);
                        }
                    });
                });
            });

        // ----- project tasks (add here, drag to schedule/reorder) -----
        self.project_tasks_section(ui, &pid, color);

        // ----- notes -----
        ui.add_space(10.0);
        let mut add_note_clicked = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("NOTES").size(10.5).strong().color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if soft_button(ui, "+ New note", TEXT).clicked() {
                    add_note_clicked = true;
                }
            });
        });
        if add_note_clicked {
            let n = self.db.add_note(&pid, "", "");
            self.focus_note = Some((n.id, true));
            self.mark_dirty();
        }

        let img_dir = project_images_dir(&self.data_dir, &pid);

        ScrollArea::vertical()
            .id_salt("notes_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.notes_drop_rect = Some((pid.clone(), ui.clip_rect()));
                if self.db.root_notes_for(&pid).is_empty() {
                    Frame::NONE
                        .fill(CARD)
                        .corner_radius(12)
                        .inner_margin(12)
                        .stroke(Stroke::new(1.0, BORDER))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("No notes yet.").size(13.0).color(MUTED));
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(
                                    "Write one above, or use Capture in the sidebar for quick thoughts. Click into a note and press Ctrl+V to attach a screenshot — it is copied into this project's folder. Use + Subnote to nest sections, or drag a task here to turn it into a note.",
                                )
                                .size(12.0)
                                .color(FAINT),
                            );
                        });
                }

                let mut visited: HashSet<Id> = HashSet::new();
                let mut pending_delete: Option<Id> = None;
                let mut pending_changed = false;
                self.render_notes_tree(
                    ui,
                    &pid,
                    None,
                    0,
                    &img_dir,
                    &mut visited,
                    &mut pending_delete,
                    &mut pending_changed,
                );
                if pending_changed {
                    self.mark_dirty();
                }
                if let Some(id) = pending_delete {
                    self.delete_note_ui(&img_dir, &id);
                }
            });
    }

    /// Project tasks list + add form. New tasks start unscheduled so they can
    /// be dragged onto a calendar day or the Day timeline to get a time slot.
    fn project_tasks_section(&mut self, ui: &mut Ui, pid: &Id, color: Color32) {
        let today = today();
        let ctx = ui.ctx().clone();
        let tasks: Vec<RowData> = self
            .db
            .tasks
            .iter()
            .filter(|t| &t.project == pid)
            .map(|t| {
                let done = if t.is_repeating() {
                    t.is_done_on(today)
                } else {
                    t.done
                };
                self.row_from_task(t, done)
            })
            .collect();

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("TASKS").size(10.5).strong().color(MUTED));
            ui.label(RichText::new(tasks.len().to_string()).size(10.5).color(FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("drag a task to the calendar or timeline")
                        .size(10.5)
                        .color(FAINT),
                );
            });
        });
        ui.add_space(3.0);

        let mut pending_toggle: Option<Id> = None;
        let mut pending_popup: Option<(Id, Pos2)> = None;
        let mut pending_drag: Option<Id> = None;
        let mut pending_select_task: Option<Id> = None;
        let select_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);

        if tasks.is_empty() {
            Frame::NONE
                .fill(CARD)
                .corner_radius(10)
                .inner_margin(8)
                .stroke(Stroke::new(1.0, BORDER))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(
                            "No tasks yet - add one below and drag it onto the calendar/timeline.",
                        )
                        .size(11.5)
                        .color(FAINT),
                    );
                });
        } else {
            let list_max_h = (tasks.len() as f32 * 27.0 + 8.0).clamp(36.0, 176.0);
            ScrollArea::vertical()
                .id_salt(("project_tasks_scroll", pid))
                .max_height(list_max_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    for row in &tasks {
                        let row_resp = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.set_width(ui.available_width());
                            let grip = drag_grip(ui).on_hover_text(
                                "Drag to reorder, schedule on the calendar, or drop on trash",
                            );
                            if grip.drag_started() {
                                pending_drag = Some(row.id.clone());
                            }
                            if check_box(ui, row.done, row.color, 16.0).clicked() {
                                pending_toggle = Some(row.id.clone());
                            }
                            let when = match (row.start, row.time) {
                                (Some(d), Some(t)) => {
                                    format!("{} {}", short_date(d), format_time(t))
                                }
                                (Some(d), None) => short_date(d),
                                (None, _) => "Unscheduled".into(),
                            };
                            let status = if row.time.is_some() {
                                format!("{when} \u{00b7} {}", format_duration(row.duration_min))
                            } else {
                                when
                            };
                            let status_color = if row.start.is_none() {
                                ACCENT
                            } else if let Some(dl) = row.deadline {
                                if dl < today && !row.done {
                                    AMBER
                                } else {
                                    MUTED
                                }
                            } else {
                                MUTED
                            };
                            let status_w = (text_width(
                                ui,
                                &status,
                                FontId::new(11.0, FontFamily::Proportional),
                            ) + 4.0)
                                .clamp(44.0, 156.0);
                            let title_w = (ui.available_width() - status_w - 10.0).max(40.0);
                            let title_resp = text_trunc_drag(
                                ui,
                                &row.title,
                                12.8,
                                if row.done { FAINT } else { TEXT },
                                title_w,
                                row.done,
                            );
                            if title_resp.drag_started() {
                                pending_drag = Some(row.id.clone());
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
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                text_trunc(ui, &status, 11.0, status_color, status_w, false);
                            });
                        });
                        if self.selected_tasks.contains(&row.id) {
                            selection_outline(ui, row_resp.response.rect);
                        }
                        self.project_task_rects
                            .push((row.id.clone(), row_resp.response.rect));
                    }
                });
        }

        if let Some(id) = pending_toggle {
            self.toggle_task(&id, today);
        }
        if let Some(id) = pending_select_task {
            self.toggle_task_selection(&id);
        }
        if let Some(id) = pending_drag {
            let from = self
                .db
                .tasks
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.start);
            self.start_drag(&id, from);
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }

        // Add task form
        ui.add_space(4.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let avail = ui.available_width();
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.new_project_task_title)
                    .id(egui::Id::unique("project_new_task"))
                    .hint_text(
                        RichText::new("Add a task to this project...")
                            .size(12.0)
                            .color(FAINT),
                    )
                    .desired_width((avail - 58.0).max(80.0))
                    .frame(
                        Frame::NONE
                            .fill(INPUT)
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(8, 7)),
                    ),
            );
            if self.focus_project_task_input {
                resp.request_focus();
                self.focus_project_task_input = false;
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if soft_button(ui, "Add", TEXT).clicked() {
                submit = true;
            }
        });
        if submit {
            self.submit_project_task(pid);
        }
        ui.label(
            RichText::new(
                "New tasks are unscheduled - drag one onto a day or the Day timeline to give it a time slot.",
            )
            .size(10.5)
            .color(FAINT),
        );
        let _ = color;
    }

    #[allow(clippy::too_many_arguments)]
    fn render_notes_tree(
        &mut self,
        ui: &mut Ui,
        project: &str,
        parent: Option<&str>,
        depth: usize,
        img_dir: &Path,
        visited: &mut HashSet<Id>,
        pending_delete: &mut Option<Id>,
        pending_changed: &mut bool,
    ) {
        let idxs = match parent {
            None => self.db.root_notes_for(project),
            Some(p) => self.db.child_notes_for(project, p),
        };
        for idx in idxs {
            if idx >= self.db.notes.len() {
                continue;
            }
            let note_id = self.db.notes[idx].id.clone();
            if !visited.insert(note_id.clone()) {
                continue;
            }
            let action = self.note_card(ui, idx, depth, img_dir, &note_id);
            if let Some(rect) = action.rect {
                self.note_rects.push((
                    note_id.clone(),
                    parent.map(str::to_string),
                    project.to_string(),
                    rect,
                ));
            }

            if action.changed {
                *pending_changed = true;
            }
            if let Some(tid) = action.toggle_collapse {
                if !self.collapsed_notes.remove(&tid) {
                    self.collapsed_notes.insert(tid);
                }
            }
            if let Some(parent_id) = action.add_subnote {
                if let Some(n) = self.db.add_subnote(&parent_id, "", "") {
                    self.collapsed_notes.remove(&parent_id);
                    self.focus_note = Some((n.id, true));
                    *pending_changed = true;
                }
            }
            if let Some(nid) = action.start_drag {
                if let Some(n) = self.db.notes.iter().find(|x| x.id == nid).cloned() {
                    let title = if n.title.trim().is_empty() {
                        note_title_from(&n.body)
                    } else {
                        n.title.clone()
                    };
                    let color = self
                        .db
                        .project(&n.project)
                        .map(|p| project_color(p.color))
                        .unwrap_or(ACCENT);
                    self.note_drag = Some(crate::NoteDrag {
                        note: n.id.clone(),
                        title,
                        color,
                    });
                }
            }
            if let Some(url) = action.open_link {
                self.link_view = Some(url);
            }
            if let Some(key) = action.preview_image {
                self.preview_image = Some(key);
            }
            let deleted = action.delete.is_some();
            if let Some(id) = action.delete {
                if pending_delete.is_none() {
                    *pending_delete = Some(id);
                }
            }
            if !deleted && !self.collapsed_notes.contains(&note_id) {
                self.render_notes_tree(
                    ui,
                    project,
                    Some(&note_id),
                    depth + 1,
                    img_dir,
                    visited,
                    pending_delete,
                    pending_changed,
                );
            }
            ui.add_space(8.0);
        }
    }

    fn note_card(
        &mut self,
        ui: &mut Ui,
        idx: usize,
        depth: usize,
        img_dir: &Path,
        note_id: &Id,
    ) -> NoteAction {
        let mut action = NoteAction::default();
        let today = today();
        let project_id = self.db.notes[idx].project.clone();
        let created = self.db.notes[idx].created;
        let has_children = !self.db.child_notes_for(&project_id, note_id).is_empty();
        let collapsed = self.collapsed_notes.contains(note_id);
        let old_indent = ui.spacing().indent;
        ui.spacing_mut().indent = 14.0 * depth as f32;
        let outer = ui.indent(("note_depth", note_id), |ui| {
            Frame::NONE
                .fill(CARD)
                .corner_radius(12)
                .inner_margin(10)
                .stroke(Stroke::new(1.0, BORDER))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let grip = drag_grip(ui).on_hover_text(
                            "Drag onto a day to turn this note into a task",
                        );
                        if grip.drag_started() {
                            action.start_drag = Some(note_id.clone());
                        }
                        if has_children {
                            if disclosure(ui, !collapsed, MUTED)
                                .on_hover_text("Collapse / expand sub-notes")
                                .clicked()
                            {
                                action.toggle_collapse = Some(note_id.clone());
                            }
                        }
                        ui.label(
                            RichText::new(friendly_date(created, today))
                                .size(11.0)
                                .color(FAINT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if text_button(ui, "Delete", FAINT, 11.5).clicked() {
                                action.delete = Some(note_id.clone());
                            }
                            if text_button(ui, "+ Subnote", MUTED, 11.5)
                                .on_hover_text("Nest a note inside this one")
                                .clicked()
                            {
                                action.add_subnote = Some(note_id.clone());
                            }
                        });
                    });

                    let title_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.db.notes[idx].title)
                            .id(egui::Id::unique(("note_title", note_id)))
                            .hint_text(RichText::new("Title").size(15.0).color(FAINT))
                            .font(FontId::proportional(15.5))
                            .text_color(TEXT)
                            .frame(Frame::NONE)
                            .margin(Margin::symmetric(0, 2))
                            .desired_width(f32::INFINITY),
                    );
                    if title_resp.changed() {
                        action.changed = true;
                    }
                    if matches!(&self.focus_note, Some((fid, true)) if fid == note_id) {
                        title_resp.request_focus();
                        self.focus_note = None;
                    }

                    let body_resp = ui.add(
                        egui::TextEdit::multiline(&mut self.db.notes[idx].body)
                            .id(egui::Id::unique(("note_body", note_id)))
                            .hint_text(
                                RichText::new("Write anything… paste links or screenshots")
                                    .size(13.0)
                                    .color(FAINT),
                            )
                            .font(FontId::proportional(13.5))
                            .text_color(TEXT)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY)
                            .frame(
                                Frame::NONE
                                    .fill(INPUT)
                                    .corner_radius(8)
                                    .inner_margin(8),
                            ),
                    );
                    if body_resp.changed() {
                        action.changed = true;
                    }

                    // Links found in the body
                    let links = extract_links(&self.db.notes[idx].body);
                    if !links.is_empty() {
                        ui.add_space(3.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for url in links {
                                let resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(short_link(&url))
                                                .size(12.0)
                                                .color(ACCENT)
                                                .underline(),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_text(url.clone());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    action.open_link = Some(url.clone());
                                }
                            }
                        });
                    }

                    // Attached screenshots
                    let images = self.db.notes[idx].images.clone();
                    if !images.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            for fname in &images {
                                let path = img_dir.join(fname);
                                let key = path.to_string_lossy().to_string();
                                if let Some((tex, size)) =
                                    texture_for(ui.ctx(), &mut self.textures, &key)
                                {
                                    let h = 92.0;
                                    let w = (h * size.x / size.y.max(1.0)).clamp(48.0, 250.0);
                                    let img_resp = ui.add(
                                        egui::Image::new(egui::load::SizedTexture::new(
                                            tex,
                                            vec2(w, h),
                                        ))
                                        .corner_radius(8)
                                        .sense(Sense::click()),
                                    );
                                    if img_resp.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if img_resp.clicked() {
                                        action.preview_image = Some(key.clone());
                                    }
                                }
                            }
                        });
                    }
                })
        });
        action.rect = Some(outer.inner.response.rect);
        ui.spacing_mut().indent = old_indent;
        action
    }

    fn delete_note_ui(&mut self, img_dir: &Path, note_id: &str) {
        let removed = self.db.delete_note(note_id);
        for note in removed {
            self.collapsed_notes.remove(&note.id);
            if self
                .focus_note
                .as_ref()
                .map_or(false, |(id, _)| id == &note.id)
            {
                self.focus_note = None;
            }
            for f in note.images {
                let p = img_dir.join(f);
                let _ = std::fs::remove_file(&p);
                self.textures.remove(&p.to_string_lossy().to_string());
            }
        }
        self.mark_dirty();
    }

    /// Sideways view for a clicked link.
    fn link_view_ui(&mut self, ui: &mut Ui, url: &str) {
        let mut back = false;
        let mut open = false;
        let mut copy = false;
        ui.horizontal(|ui| {
            if soft_button(ui, "‹ Back to notes", TEXT).clicked() {
                back = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("LINK").size(10.5).strong().color(MUTED));
            });
        });
        ui.add_space(8.0);
        Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(14)
            .stroke(Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(domain_of(url))
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(url).size(12.5).color(MUTED));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Open in browser").clicked() {
                        open = true;
                    }
                    if soft_button(ui, "Copy link", TEXT).clicked() {
                        copy = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Opens in your default browser. Press Esc or Back to return to the notes.")
                        .size(11.5)
                        .color(FAINT),
                );
            });

        if back {
            self.link_view = None;
        }
        if open {
            let _ = webbrowser::open(url);
        }
        if copy {
            ui.ctx().copy_text(url.to_string());
            self.toast = Some(("Link copied".into(), now_time(ui.ctx()) + 1.8));
        }
    }

    /// Full-screen-ish image preview with a remove button.
    pub fn preview_modal(&mut self, ctx: &egui::Context) {
        let Some(key) = self.preview_image.clone() else {
            return;
        };
        let mut close = false;
        let mut remove = false;
        let modal = egui::Modal::new(egui::Id::unique("image_preview"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .corner_radius(14)
                    .inner_margin(14)
                    .stroke(Stroke::new(1.0, BORDER_HI)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(900.0);
                if let Some((tex, size)) = texture_for(ctx, &mut self.textures, &key) {
                    let scale = (860.0 / size.x.max(1.0))
                        .min(560.0 / size.y.max(1.0))
                        .min(1.0);
                    let disp = size * scale;
                    let _ = ui.add(
                        egui::Image::new(egui::load::SizedTexture::new(tex, disp))
                            .corner_radius(8),
                    );
                } else {
                    ui.label(RichText::new("Image file is missing.").color(MUTED));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if soft_button(ui, "Remove image", RED).clicked() {
                        remove = true;
                    }
                    if soft_button(ui, "Close", TEXT).clicked() {
                        close = true;
                    }
                });
            });
        if modal.should_close() || close || remove {
            self.preview_image = None;
        }
        if remove {
            if let Some(fname) = std::path::Path::new(&key)
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
            {
                for n in &mut self.db.notes {
                    n.images.retain(|f| f != &fname);
                }
                let _ = std::fs::remove_file(&key);
                self.textures.remove(&key);
                self.mark_dirty();
            }
        }
    }

    /// Ctrl+V with an image in the clipboard → save it into the selected project.
    pub fn handle_paste(&mut self, ctx: &egui::Context) {
        let wants_paste = ctx.input(|i| i.key_pressed(egui::Key::V) && i.modifiers.command);
        if !wants_paste {
            return;
        }
        let Some(pid) = self.selected_project.clone() else {
            return;
        };
        if self.db.project(&pid).is_none() || self.link_view.is_some() {
            return;
        }
        // If the clipboard holds an image, grab it. If not, do nothing and let
        // egui's normal text paste run.
        let grabbed = std::panic::catch_unwind(|| {
            arboard::Clipboard::new()
                .ok()
                .and_then(|mut c| c.get_image().ok())
        })
        .ok()
        .flatten();
        let Some(img) = grabbed else {
            return;
        };
        if img.width == 0 || img.height == 0 {
            return;
        }
        let fname = format!("{}.png", new_id());
        let dir = project_images_dir(&self.data_dir, &pid);
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = dir.join(&fname);
        let Some(buf) = image::RgbaImage::from_raw(
            img.width as u32,
            img.height as u32,
            img.bytes.into_owned(),
        ) else {
            return;
        };
        if image::DynamicImage::ImageRgba8(buf).save(&path).is_err() {
            return;
        }

        // Attach to the focused note, or start a new "Screenshot" note.
        let focused = ctx.memory(|m| m.focused());
        let mut target: Option<usize> = None;
        if let Some(fid) = focused {
            for &i in &self.db.notes_for(&pid) {
                let nid = &self.db.notes[i].id;
                if fid == egui::Id::unique(("note_body", nid))
                    || fid == egui::Id::unique(("note_title", nid))
                {
                    target = Some(i);
                    break;
                }
            }
        }
        let idx = match target {
            Some(i) => i,
            None => {
                self.db.add_note(&pid, "Screenshot", "");
                self.db.notes.len() - 1
            }
        };
        self.db.notes[idx].images.push(fname);
        let key = path.to_string_lossy().to_string();
        let _ = texture_for(ctx, &mut self.textures, &key);
        let pname = self
            .db
            .project(&pid)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.toast = Some((
            format!("Screenshot saved to {pname}"),
            now_time(ctx) + 2.4,
        ));
        self.mark_dirty();
    }
}
