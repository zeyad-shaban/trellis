//! Overlays: date-picker popup, drag ghost / drop handling, toast, keyboard shortcuts.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{PickTarget, TrellisApp, now_time, short_date};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Key, Layout,
    Margin, Pos2, RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};

/// A small floating pill following the pointer while dragging a task/note/project.
fn drag_ghost(
    ctx: &egui::Context,
    pointer: Pos2,
    title: &str,
    color: Color32,
    salt: &str,
    copyable: bool,
) {
    let copying = copyable && ctx.input(|i| i.modifiers.alt);
    let label = if copying {
        format!("{title}  ·  Copy")
    } else {
        title.to_string()
    };
    let accent = if copying { ACCENT } else { color };
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique(salt),
    ));
    let font = FontId::new(12.5, FontFamily::Proportional);
    let mut job = egui::text::LayoutJob::simple_singleline(label, font, TEXT);
    job.wrap.max_width = 270.0;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = ctx.fonts_mut(|f| f.layout_job(job));
    let w = g.size().x + 28.0;
    let h = 26.0;
    let r = egui::Rect::from_min_size(pointer + vec2(12.0, 14.0), vec2(w, h));
    painter.rect_filled(r, CornerRadius::same(7), mix(CARD, accent, 0.24));
    painter.rect_stroke(
        r,
        CornerRadius::same(7),
        Stroke::new(1.0, alpha(accent, 150)),
        StrokeKind::Inside,
    );
    painter.circle_filled(pos2(r.left() + 11.0, r.center().y), 3.2, accent);
    painter.galley(
        pos2(r.left() + 18.0, r.center().y - g.size().y / 2.0),
        g,
        TEXT,
    );
}

fn drop_highlight(ctx: &egui::Context, rect: egui::Rect, color: Color32, salt: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique(salt),
    ));
    painter.rect_filled(rect, CornerRadius::same(12), alpha(color, 26));
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.8, alpha(color, 220)),
        StrokeKind::Inside,
    );
}

fn drop_line(ctx: &egui::Context, x0: f32, x1: f32, y: f32, color: Color32, salt: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique(salt),
    ));
    painter.line_segment(
        [pos2(x0, y), pos2(x1, y)],
        Stroke::new(2.5, color),
    );
    painter.circle_filled(pos2(x0, y), 3.0, color);
    painter.circle_filled(pos2(x1, y), 3.0, color);
}

impl TrellisApp {
    fn pick_value(&self, t: &PickTarget) -> Option<NaiveDate> {
        match t {
            PickTarget::NewTaskDeadline => self.new_deadline,
            PickTarget::CaptureDate => self.capture_date,
            PickTarget::TaskDeadline(id) => self
                .db
                .tasks
                .iter()
                .find(|x| &x.id == id)
                .and_then(|x| x.deadline),
            PickTarget::TaskStart(id) => self
                .db
                .tasks
                .iter()
                .find(|x| &x.id == id)
                .and_then(|x| x.start),
        }
    }

    fn apply_pick(&mut self, target: &PickTarget, v: Option<NaiveDate>) {
        match target {
            PickTarget::NewTaskDeadline => self.new_deadline = v,
            PickTarget::CaptureDate => self.capture_date = v,
            PickTarget::TaskDeadline(id) => {
                if let Some(i) = self.db.task_index(id) {
                    self.db.tasks[i].deadline = v;
                    self.mark_dirty();
                }
            }
            PickTarget::TaskStart(id) => {
                if let (Some(i), Some(d)) = (self.db.task_index(id), v) {
                    self.db.tasks[i].start = Some(d);
                    self.mark_dirty();
                }
            }
        }
    }

    /// Floating calendar popup used for deadlines / planned days / capture date.
    pub fn date_picker_popup(&mut self, ctx: &egui::Context) {
        let Some(mut dp) = self.date_pick.clone() else {
            return;
        };
        let today = today();
        let now = now_time(ctx);
        let selected = self.pick_value(&dp.target);
        let show_clear = matches!(
            dp.target,
            PickTarget::NewTaskDeadline
                | PickTarget::CaptureDate
                | PickTarget::TaskDeadline(_)
        );

        // None = nothing chosen, Some(None) = clear, Some(Some(day)) = set day
        let mut choice: Option<Option<NaiveDate>> = None;

        let area = egui::Area::new(egui::Id::unique("date_picker_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(dp.pos)
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, BORDER_HI))
                    .corner_radius(12)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(238.0);

                        // Month navigation
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if text_button(ui, "‹", MUTED, 17.0).clicked() {
                                dp.month = shift_months(dp.month, -1);
                            }
                            let title = dp.month.format("%B %Y").to_string();
                            let rem = (ui.available_width() - 34.0).max(10.0);
                            ui.allocate_ui_with_layout(
                                vec2(rem, 24.0),
                                Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(title).size(13.5).strong().color(TEXT),
                                        )
                                        .selectable(false),
                                    );
                                },
                            );
                            if text_button(ui, "›", MUTED, 17.0).clicked() {
                                dp.month = shift_months(dp.month, 1);
                            }
                        });
                        ui.add_space(2.0);

                        let w = ui.available_width();
                        let cw = w / 7.0;

                        // Weekday header
                        let header_top = ui.cursor().top();
                        let header_left = ui.cursor().left();
                        for (i, name) in
                            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate()
                        {
                            let g = galley_single(
                                ui,
                                name,
                                FontId::new(10.5, FontFamily::Proportional),
                                FAINT,
                                cw,
                            );
                            ui.painter().galley(
                                pos2(
                                    header_left + i as f32 * cw + (cw - g.size().x) / 2.0,
                                    header_top,
                                ),
                                g,
                                FAINT,
                            );
                        }
                        ui.add_space(18.0);

                        // Grid (always 6 weeks so the popup height is stable)
                        let (grid_rect, _) =
                            ui.allocate_exact_size(vec2(w, 6.0 * 29.0), Sense::hover());
                        let grid_start = dp.month
                            - Duration::days(dp.month.weekday().num_days_from_monday() as i64);
                        let ch = 29.0;
                        for i in 0..42 {
                            let day = grid_start + Duration::days(i as i64);
                            let cell = egui::Rect::from_min_size(
                                pos2(
                                    grid_rect.left() + (i % 7) as f32 * cw,
                                    grid_rect.top() + (i / 7) as f32 * ch,
                                ),
                                vec2(cw, ch),
                            )
                            .shrink(2.5);
                            let resp = ui.interact(cell, ui.scope_id().with(("dpday", day)), Sense::click());
                            let hover = ui.ctx().animate_bool_with_time(
                                resp.id.with("h"),
                                resp.hovered(),
                                0.08,
                            );
                            let in_month =
                                day.month() == dp.month.month() && day.year() == dp.month.year();
                            let is_sel = selected == Some(day);
                            let is_today = day == today;
                            if is_sel {
                                ui.painter().rect_filled(cell, CornerRadius::same(7), ACCENT);
                            } else if hover > 0.01 {
                                ui.painter().rect_filled(
                                    cell,
                                    CornerRadius::same(7),
                                    mix(Color32::TRANSPARENT, CARD_HI, hover),
                                );
                            } else if is_today {
                                ui.painter().rect_stroke(
                                    cell,
                                    CornerRadius::same(7),
                                    Stroke::new(1.0, alpha(ACCENT, 160)),
                                    StrokeKind::Inside,
                                );
                            }
                            let color = if is_sel {
                                Color32::from_rgb(0x10, 0x14, 0x1c)
                            } else if is_today {
                                ACCENT
                            } else if in_month {
                                TEXT
                            } else {
                                FAINT
                            };
                            let g = galley_single(
                                ui,
                                &day.day().to_string(),
                                FontId::new(12.5, FontFamily::Proportional),
                                color,
                                40.0,
                            );
                            ui.painter().galley(
                                pos2(
                                    cell.center().x - g.size().x / 2.0,
                                    cell.center().y - g.size().y / 2.0,
                                ),
                                g,
                                color,
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                choice = Some(Some(day));
                            }
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if soft_button(ui, "Today", TEXT).clicked() {
                                choice = Some(Some(today));
                            }
                            if show_clear && soft_button(ui, "Clear", MUTED).clicked() {
                                choice = Some(None);
                            }
                        });
                    });
            });

        let popup_rect = area.response.rect;
        let mut close = false;
        if now > dp.opened + 0.08 {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
            if ctx.input(|i| i.pointer.any_click()) {
                if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !popup_rect.contains(p) {
                        close = true;
                    }
                }
            }
        }
        if let Some(v) = choice {
            self.apply_pick(&dp.target, v);
            close = true;
        }
        if close {
            self.date_pick = None;
        } else {
            self.date_pick = Some(dp);
        }
    }

    /// Calendar cell or day-checklist panel under the pointer.
    fn drop_target_at(&self, pointer: Pos2) -> Option<(NaiveDate, egui::Rect)> {
        if let Some((d, r)) = self.day_rects.iter().find(|(_, r)| r.contains(pointer)) {
            return Some((*d, *r));
        }
        if let Some((d, r)) = &self.day_panel_rect {
            if r.contains(pointer) {
                return Some((*d, *r));
            }
        }
        None
    }

    /// Time slot (snapped to 15 min) if `pointer` is over the day timeline grid.
    fn timeline_slot_at(&self, pointer: Pos2) -> Option<u16> {
        let t = self.day_timeline?;
        if !t.grid_rect.contains(pointer) || !t.clip_rect.contains(pointer) {
            return None;
        }
        let raw = (pointer.y - t.grid_top) / t.px_per_min
            + crate::day_view::DAY_START_MIN as f32;
        let start = snap_minutes(raw, 15);
        Some(
            start
                .clamp(crate::day_view::DAY_START_MIN, 24 * 60 - 60)
                .min(24 * 60 - 15),
        )
    }

    /// While dragging a note: highlight a sibling note (reorder), a day (convert
    /// to task), or the trash zone (delete). Alt copies instead of moving.
    pub fn handle_note_drag(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.note_drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.note_drag = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let trash = pointer.and_then(|p| {
            self.trash_rect
                .filter(|r| r.contains(p))
                .map(|r| (p, r))
        });
        let drag_meta = self
            .db
            .notes
            .iter()
            .find(|n| n.id == drag.note)
            .map(|n| (n.project.clone(), n.parent.clone()));
        let note_target = if trash.is_none() {
            pointer.and_then(|p| {
                let (project, parent) = drag_meta.as_ref()?;
                self.note_rects
                    .iter()
                    .find(|(nid, nparent, nproject, r)| {
                        nid != &drag.note
                            && nproject == project
                            && nparent == parent
                            && r.contains(p)
                    })
                    .map(|(nid, _, _, r)| (nid.clone(), *r))
            })
        } else {
            None
        };
        let target = if trash.is_some() || note_target.is_some() {
            None
        } else {
            pointer.and_then(|p| self.drop_target_at(p).map(|(d, r)| (p, d, r)))
        };

        if let Some((_, rect)) = &note_target {
            let after = pointer.map(|p| p.y > rect.center().y).unwrap_or(false);
            let y = if after { rect.bottom() - 1.0 } else { rect.top() + 1.0 };
            drop_line(
                ctx,
                rect.left() + 8.0,
                rect.right() - 8.0,
                y,
                drag.color,
                "note_reorder_line",
            );
        } else if let Some((_, _, rect)) = target {
            drop_highlight(ctx, rect, drag.color, "note_drop_target");
        }
        if let Some(p) = pointer {
            drag_ghost(ctx, p, &drag.title, drag.color, "note_drag_ghost", true);
        }

        if !ctx.input(|i| i.pointer.primary_down()) {
            let copy = ctx.input(|i| i.modifiers.alt);
            if trash.is_some() {
                if let Some(undo) = self.db.take_notes(&drag.note) {
                    let label = undo.label();
                    self.push_undo(undo);
                    self.collapsed_notes.remove(&drag.note);
                    if self
                        .focus_note
                        .as_ref()
                        .map_or(false, |(id, _)| id == &drag.note)
                    {
                        self.focus_note = None;
                    }
                    self.toast = Some((
                        format!("Deleted note - {label} - Ctrl+Z to undo"),
                        now_time(ctx) + 2.8,
                    ));
                    self.mark_dirty();
                }
            } else if let Some((tid, trect)) = note_target {
                let after = pointer.map(|p| p.y > trect.center().y).unwrap_or(false);
                if self.db.move_note_relative(&drag.note, &tid, after) {
                    self.toast = Some(("Note reordered".into(), now_time(ctx) + 1.6));
                    self.mark_dirty();
                }
            } else if let Some((p, day, _)) = target {
                let time = if day == self.anchor {
                    self.timeline_slot_at(p)
                } else {
                    None
                };
                let created = if copy {
                    self.db
                        .copy_note_to_task(&drag.note, day, time)
                        .map(|id| (None, id))
                } else {
                    self.db
                        .note_to_task(&drag.note, day, time)
                        .map(|(note, id)| (Some(note), id))
                };
                if let Some((removed, task_id)) = created {
                    if let Some(note) = removed {
                        let img_dir = project_images_dir(&self.data_dir, &note.project);
                        for fname in &note.images {
                            let path = img_dir.join(fname);
                            let _ = std::fs::remove_file(&path);
                            self.textures.remove(&path.to_string_lossy().to_string());
                        }
                        self.collapsed_notes.remove(&note.id);
                        if self
                            .focus_note
                            .as_ref()
                            .map_or(false, |(id, _)| id == &note.id)
                        {
                            self.focus_note = None;
                        }
                    }
                    let title = self
                        .db
                        .tasks
                        .iter()
                        .find(|t| t.id == task_id)
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    if copy && !title.is_empty() {
                        self.push_undo(DeleteUndo::CreatedTask {
                            label: title.clone(),
                            ids: vec![task_id.clone()],
                        });
                    }
                    let when = match time {
                        Some(t) => format!("{} {}", short_date(day), format_time(t)),
                        None => short_date(day),
                    };
                    let tail = if copy { " - Ctrl+Z to undo" } else { "" };
                    self.toast = Some((
                        format!(
                            "{} on {when} - {title}{tail}",
                            if copy { "Task copied" } else { "Task created" }
                        ),
                        now_time(ctx) + 2.4,
                    ));
                    self.anchor = day;
                    self.task_popup = None;
                    self.mark_dirty();
                }
            }
            self.note_drag = None;
        }
    }

    /// While dragging a project in the sidebar: reorder next to another project,
    /// move to another category, or drop on trash to delete.
    pub fn handle_project_drag(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.project_drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.project_drag = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let trash = pointer.and_then(|p| {
            self.trash_rect
                .filter(|r| r.contains(p))
                .map(|r| (p, r))
        });
        let project_target = if trash.is_none() {
            pointer.and_then(|p| {
                self.project_rects
                    .iter()
                    .find(|(pid, _, r)| pid != &drag.project && r.contains(p))
                    .map(|(pid, cat, r)| (pid.clone(), cat.clone(), *r))
            })
        } else {
            None
        };
        let category_target = if trash.is_some() || project_target.is_some() {
            None
        } else {
            pointer.and_then(|p| {
                self.category_rects
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(c, r)| (c.clone(), *r))
            })
        };

        if let Some((_, _, rect)) = &project_target {
            let after = pointer.map(|p| p.y > rect.center().y).unwrap_or(false);
            let y = if after { rect.bottom() - 1.0 } else { rect.top() + 1.0 };
            drop_line(
                ctx,
                rect.left() + 2.0,
                rect.right() - 2.0,
                y,
                drag.color,
                "project_reorder_line",
            );
        } else if let Some((_, rect)) = &category_target {
            let c = self
                .db
                .project(&drag.project)
                .and_then(|p| self.db.category(&p.category))
                .map(category_color)
                .unwrap_or(ACCENT);
            drop_highlight(ctx, *rect, c, "project_drop_target");
        }
        if let Some(p) = pointer {
            drag_ghost(ctx, p, &drag.name, drag.color, "project_drag_ghost", false);
        }

        if !ctx.input(|i| i.pointer.primary_down()) {
            if trash.is_some() {
                if let Some(undo) = self.db.take_project(&drag.project) {
                    let label = undo.label();
                    self.push_undo(undo);
                    if self.selected_project.as_deref() == Some(drag.project.as_str()) {
                        self.selected_project = None;
                        self.project_focus = false;
                        self.link_view = None;
                        self.preview_image = None;
                        self.confirm_delete = None;
                        self.focus_note = None;
                    }
                    if let Some(p) = &self.task_popup {
                        let task_gone = self.db.task_index(&p.task).is_none();
                        if task_gone {
                            self.task_popup = None;
                        }
                    }
                    self.toast = Some((
                        format!("Deleted project - {label} - Ctrl+Z to undo"),
                        now_time(ctx) + 2.8,
                    ));
                    self.mark_dirty();
                }
            } else if let Some((target_pid, target_cat, _)) = project_target {
                let after = pointer
                    .map(|p| {
                        self.project_rects
                            .iter()
                            .find(|(pid, _, _)| pid == &target_pid)
                            .map_or(false, |(_, _, r)| p.y > r.center().y)
                    })
                    .unwrap_or(false);
                if self
                    .db
                    .move_project_relative(&drag.project, &target_pid, after)
                {
                    let cat_name = self
                        .db
                        .category(&target_cat)
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    self.toast = Some((
                        format!("Moved {} in {}", drag.name, cat_name),
                        now_time(ctx) + 2.0,
                    ));
                    self.mark_dirty();
                }
            } else if let Some((cat, _)) = category_target {
                let old_cat = self
                    .db
                    .project(&drag.project)
                    .map(|p| p.category.clone());
                if self
                    .db
                    .move_project_to_category_end(&drag.project, &cat)
                {
                    let cat_name = self
                        .db
                        .category(&cat)
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    let msg = if old_cat.as_deref() == Some(cat.as_str()) {
                        format!("Reordered {}", drag.name)
                    } else {
                        format!("Moved {} to {}", drag.name, cat_name)
                    };
                    self.toast = Some((msg, now_time(ctx) + 2.0));
                    self.mark_dirty();
                }
            }
            self.project_drag = None;
        }
    }

    /// While dragging a category grip: reorder categories in the sidebar.
    pub fn handle_category_drag(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.category_drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.category_drag = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let target = pointer.and_then(|p| {
            self.category_rects
                .iter()
                .find(|(cid, r)| cid != &drag.category && r.contains(p))
                .map(|(cid, r)| (cid.clone(), *r))
        });
        if let Some((_, rect)) = &target {
            let after = pointer.map(|p| p.y > rect.center().y).unwrap_or(false);
            let y = if after { rect.bottom() - 1.0 } else { rect.top() + 1.0 };
            drop_line(
                ctx,
                rect.left() + 4.0,
                rect.right() - 4.0,
                y,
                drag.color,
                "category_reorder_line",
            );
        }
        if let Some(p) = pointer {
            drag_ghost(ctx, p, &drag.name, drag.color, "category_drag_ghost", false);
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            if let Some((tid, rect)) = target {
                let after = pointer
                    .map(|p| p.y > rect.center().y)
                    .unwrap_or(false);
                if self.db.move_category_relative(&drag.category, &tid, after) {
                    self.toast = Some((
                        format!("Reordered category - {}", drag.name),
                        now_time(ctx) + 2.0,
                    ));
                    self.mark_dirty();
                }
            }
            self.category_drag = None;
        }
    }

    /// While dragging a task (calendar chip, checklist row, or project task):
    /// reorder next to another task, reschedule on a day, drop on the Day timeline,
    /// convert to a note on the notes panel, or delete in trash. Alt duplicates.
    pub fn handle_drag(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // Cancel the drag without rescheduling.
            self.drag = None;
            return;
        }
        let group_drag = drag.group.len() > 1;
        let alt = ctx.input(|i| i.modifiers.alt) && !group_drag;
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let trash = pointer.and_then(|p| {
            self.trash_rect
                .filter(|r| r.contains(p))
                .map(|r| (p, r))
        });
        let dragged = self
            .db
            .tasks
            .iter()
            .find(|t| t.id == drag.task)
            .cloned();

        // Reorder target: hovering another task chip / checklist row / project task row.
        let reorder: Option<(Id, Option<NaiveDate>, egui::Rect, bool)> =
            if trash.is_some() || alt || group_drag {
            None
        } else {
            pointer.and_then(|p| {
                let dragged = dragged.as_ref()?;
                if let Some((day, tid, r)) = self
                    .week_chip_rects
                    .iter()
                    .find(|(_, tid, r)| tid != &drag.task && r.contains(p))
                {
                    if dragged.is_repeating() && drag.from != Some(*day) {
                        return None;
                    }
                    return Some((tid.clone(), Some(*day), *r, p.y > r.center().y));
                }
                if let Some((tid, r)) = self
                    .day_task_rects
                    .iter()
                    .find(|(tid, r)| tid != &drag.task && r.contains(p))
                {
                    if dragged.is_repeating() && drag.from != Some(self.anchor) {
                        return None;
                    }
                    return Some((tid.clone(), Some(self.anchor), *r, p.y > r.center().y));
                }
                if let Some((tid, r)) = self
                    .project_task_rects
                    .iter()
                    .find(|(tid, r)| tid != &drag.task && r.contains(p))
                {
                    let target_project = self
                        .db
                        .tasks
                        .iter()
                        .find(|t| &t.id == tid)
                        .map(|t| t.project.clone());
                    if target_project == Some(dragged.project.clone()) {
                        return Some((tid.clone(), None, *r, p.y > r.center().y));
                    }
                }
                None
            })
        };

        let notes_target = if trash.is_some() || reorder.is_some() || group_drag {
            None
        } else {
            pointer.and_then(|p| {
                self.notes_drop_rect
                    .as_ref()
                    .filter(|(_, r)| r.contains(p))
                    .map(|(pid, r)| (p, pid.clone(), *r))
            })
        };
        let day_target =
            if trash.is_some() || reorder.is_some() || notes_target.is_some() || group_drag {
            None
        } else {
            pointer.and_then(|p| self.drop_target_at(p).map(|(d, r)| (p, d, r)))
        };

        if let Some((_, _, rect, after)) = &reorder {
            let y = if *after { rect.bottom() - 1.0 } else { rect.top() + 1.0 };
            drop_line(
                ctx,
                rect.left() + 4.0,
                rect.right() - 4.0,
                y,
                drag.color,
                "task_reorder_line",
            );
        } else if let Some((p, d, rect)) = day_target {
            let drop_time = self.timeline_slot_at(p);
            if drag.from != Some(d) || drop_time.is_some() {
                drop_highlight(ctx, rect, drag.color, "drag_overlay");
            }
        } else if let Some((_, _, rect)) = notes_target {
            drop_highlight(ctx, rect, drag.color, "notes_drop_target");
        }

        if let Some(p) = pointer {
            if group_drag {
                let label = if trash.is_some() {
                    format!("Delete {} tasks", drag.group.len())
                } else {
                    format!("{} tasks", drag.group.len())
                };
                drag_ghost(ctx, p, &label, drag.color, "drag_ghost", false);
            } else {
                drag_ghost(ctx, p, &drag.title, drag.color, "drag_ghost", true);
            }
        }

        if !ctx.input(|i| i.pointer.primary_down()) {
            if trash.is_some() {
                let ids = drag.group.clone();
                if let Some(undo) = self.db.take_tasks(&ids) {
                    let n = ids.len();
                    let label = undo.label();
                    self.push_undo(undo);
                    for id in &ids {
                        self.selected_tasks.remove(id);
                    }
                    if let Some(p) = &self.task_popup {
                        if ids.contains(&p.task) {
                            self.task_popup = None;
                        }
                    }
                    let msg = if n > 1 {
                        format!("Deleted {n} tasks - Ctrl+Z to undo")
                    } else {
                        format!("Deleted task - {label} - Ctrl+Z to undo")
                    };
                    self.toast = Some((msg, now_time(ctx) + 2.8));
                    self.mark_dirty();
                }
            } else if group_drag {
                // A multi-task selection can only be dropped on the trash.
            } else if let Some((target_id, target_day, _, after)) = reorder {
                if self.db.move_task_relative(&drag.task, &target_id, after) {
                    if let Some(day) = target_day {
                        if let Some(i) = self.db.task_index(&drag.task) {
                            if !self.db.tasks[i].is_repeating() {
                                self.db.tasks[i].start = Some(day);
                            }
                        }
                        self.anchor = day;
                    }
                    self.toast = Some(("Task reordered".into(), now_time(ctx) + 1.6));
                    self.mark_dirty();
                }
            } else if let Some((_, notes_pid, _)) = notes_target {
                let keep_task = alt;
                if let Some(note) =
                    self.db.task_to_note(&drag.task, Some(&notes_pid), keep_task)
                {
                    if keep_task {
                        self.push_undo(DeleteUndo::CreatedNote {
                            label: note.title.clone(),
                            ids: vec![note.id.clone()],
                        });
                    }
                    let msg = if keep_task {
                        format!("Note copied - {} - Ctrl+Z to undo", note.title)
                    } else {
                        format!("Task turned into note - {}", note.title)
                    };
                    self.toast = Some((msg, now_time(ctx) + 2.4));
                    if !keep_task {
                        self.selected_tasks.remove(&drag.task);
                        if let Some(p) = &self.task_popup {
                            if p.task == drag.task {
                                self.task_popup = None;
                            }
                        }
                    }
                    self.mark_dirty();
                }
            } else if let Some((p, d, _)) = day_target {
                let drop_time = self.timeline_slot_at(p);
                let repeating = dragged.as_ref().map_or(false, |t| t.is_repeating());
                let day_changed = drag.from != Some(d);
                let should_act = day_changed || drop_time.is_some();
                if should_act && (!repeating || drop_time.is_some() || alt) {
                    if alt {
                        let created = self.db.duplicate_task_on(
                            &drag.task,
                            Some(d),
                            drop_time.map(Some),
                        );
                        if let Some(id) = created {
                            let title = self
                                .db
                                .tasks
                                .iter()
                                .find(|t| t.id == id)
                                .map(|t| t.title.clone())
                                .unwrap_or_default();
                            self.push_undo(DeleteUndo::CreatedTask {
                                label: title.clone(),
                                ids: vec![id],
                            });
                            let when = match drop_time {
                                Some(t) => format!("{} {}", short_date(d), format_time(t)),
                                None => short_date(d),
                            };
                            self.toast = Some((
                                format!("Task copied to {when} - Ctrl+Z to undo"),
                                now_time(ctx) + 2.4,
                            ));
                        }
                    } else if let Some(i) = self.db.task_index(&drag.task) {
                        if repeating {
                            if let Some(t) = drop_time {
                                self.db.tasks[i].time = Some(t);
                            }
                        } else {
                            self.db.tasks[i].start = Some(d);
                            if let Some(t) = drop_time {
                                self.db.tasks[i].time = Some(t);
                            }
                        }
                    }
                    self.anchor = d;
                    self.mark_dirty();
                }
            }
            self.drag = None;
        }
    }

    /// Toast at the bottom center.
    pub fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((msg, until)) = self.toast.clone() else {
            return;
        };
        let now = now_time(ctx);
        if now > until {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(mix(CARD_HI, ACCENT, 0.12))
                    .corner_radius(10)
                    .stroke(Stroke::new(1.0, alpha(ACCENT, 110)))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).size(13.0).color(TEXT));
                    });
            });
        ctx.request_repaint();
    }

    /// Arrow keys move the selected day; Esc closes panels.
    pub fn handle_global_keys(&mut self, ctx: &egui::Context) {
        if self.drag.is_some()
            || self.note_drag.is_some()
            || self.project_drag.is_some()
            || self.category_drag.is_some()
            || self.time_drag.is_some()
            || self.slot_select.is_some()
        {
            return; // a drag handles its own Esc
        }
        if ctx.memory(|m| m.focused()).is_some() {
            return; // typing somewhere
        }
        let overlay_open = self.date_pick.is_some()
            || self.preview_image.is_some()
            || self.task_popup.is_some()
            || self.new_slot_popup.is_some();
        if overlay_open {
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num0)) {
            self.calendar_zoom = 1.0;
            self.zoom_hud_until = now_time(ctx) + 1.0;
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z)) {
            self.undo_last_delete(ctx);
            return;
        }
        let (left, right, up, down, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Escape),
            )
        });
        if esc && !self.selected_tasks.is_empty() {
            self.selected_tasks.clear();
            return;
        }
        if left {
            self.anchor -= Duration::days(1);
            self.week_scroll_anchor = true;
        }
        if right {
            self.anchor += Duration::days(1);
            self.week_scroll_anchor = true;
        }
        if up {
            self.anchor -= Duration::days(if self.view == crate::ViewMode::Day { 1 } else { 7 });
            self.week_scroll_anchor = true;
        }
        if down {
            self.anchor += Duration::days(if self.view == crate::ViewMode::Day { 1 } else { 7 });
            self.week_scroll_anchor = true;
        }
        if esc {
            if self.project_focus {
                self.project_focus = false;
            } else if self.link_view.is_some() {
                self.link_view = None;
            } else if self.selected_project.is_some() {
                self.selected_project = None;
                self.confirm_delete = None;
            }
        }
    }
}
