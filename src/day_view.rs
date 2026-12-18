//! Day view: hourly timeline with draggable / resizable task time blocks.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{DayTimeline, RowData, TimeDrag, TimeDragMode, TrellisApp};
use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2,
    Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub const DAY_START_MIN: u16 = 6 * 60;
pub const DAY_END_MIN: u16 = 24 * 60;
const HOUR_H: f32 = 48.0;
const LABEL_W: f32 = 46.0;
const SNAP_MIN: u16 = 15;

fn draw_block_check(ui: &mut Ui, rect: Rect, done: bool, color: Color32) {
    let r = CornerRadius::same(3);
    if done {
        ui.painter().rect_filled(rect, r, alpha(color, 235));
        let c = rect.center();
        let s = Stroke::new(1.4, Color32::from_rgb(0x10, 0x14, 0x1c));
        ui.painter()
            .line_segment([pos2(c.x - 2.8, c.y), pos2(c.x - 0.7, c.y + 2.1)], s);
        ui.painter()
            .line_segment([pos2(c.x - 0.7, c.y + 2.1), pos2(c.x + 3.0, c.y - 2.3)], s);
    } else {
        ui.painter().rect_filled(rect, r, alpha(INPUT, 170));
        ui.painter().rect_stroke(
            rect,
            r,
            Stroke::new(1.2, alpha(color, 170)),
            StrokeKind::Inside,
        );
    }
}

impl TrellisApp {
    /// Hourly timeline for `self.anchor`: unscheduled chips on top, then 06:00–24:00 grid.
    pub fn calendar_day(&mut self, ui: &mut Ui, area: Rect) {
        let day = self.anchor;
        let today = today();
        let rows = self.rows_for_day(day);
        let unscheduled: Vec<RowData> = rows.iter().filter(|r| r.time.is_none()).cloned().collect();
        let timed: Vec<RowData> = rows.iter().filter(|r| r.time.is_some()).cloned().collect();

        ui.horizontal(|ui| {
            ui.label(RichText::new("DAY TIMELINE").size(10.5).strong().color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Drag chips onto the grid · drag blocks to move · bottom edge to resize")
                        .size(11.0)
                        .color(FAINT),
                );
            });
        });
        ui.add_space(4.0);

        let mut pending_toggle: Option<String> = None;
        let mut pending_popup: Option<(String, Pos2)> = None;
        let mut pending_time_drag: Option<(String, bool)> = None;

        Frame::NONE
            .fill(mix(PANEL, CARD, 0.35))
            .corner_radius(10)
            .inner_margin(7)
            .stroke(Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    ui.label(RichText::new("NO TIME").size(10.5).strong().color(MUTED));
                    if unscheduled.is_empty() {
                        ui.label(
                            RichText::new("Nothing unscheduled. Add a task below, or drop a note on the timeline.")
                                .size(11.5)
                                .color(FAINT),
                        );
                    } else {
                        for row in &unscheduled {
                            let mut info = Self::chip_info(row, today);
                            // Repeating habits can also be dragged onto the timeline to get a time.
                            info.draggable = true;
                            let alt = ui.ctx().input(|i| i.modifiers.alt);
                            let cr = chip(ui, &info, None, 232.0, 22.0);
                            if cr.toggled {
                                pending_toggle = Some(row.id.clone());
                            } else if cr.response.double_clicked() {
                                pending_popup = Some((
                                    row.id.clone(),
                                    cr.response.rect.left_bottom() + vec2(0.0, 6.0),
                                ));
                            }
                            if cr.response.drag_started() {
                                pending_time_drag = Some((row.id.clone(), alt));
                            }
                        }
                    }
                });
            });

        let ctx = ui.ctx().clone();
        if let Some(id) = pending_toggle {
            self.toggle_task(&id, day);
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }
        if let Some((id, alt)) = pending_time_drag {
            if let Some(i) = self.db.task_index(&id) {
                let task_id = if alt {
                    self.db
                        .duplicate_task_on(&id, Some(day), None)
                        .unwrap_or_else(|| id.clone())
                } else {
                    id
                };
                let i = self.db.task_index(&task_id).unwrap_or(i);
                self.time_drag = Some(TimeDrag {
                    task: task_id,
                    mode: TimeDragMode::Move,
                    grab_offset_min: 0.0,
                    orig_time: self.db.tasks[i].time,
                    orig_len: self.db.tasks[i].duration_min.max(30),
                    is_copy: alt,
                });
            }
        }

        ui.add_space(4.0);
        let px_per_min = HOUR_H / 60.0;
        let mut timeline_snapshot: Option<DayTimeline> = None;
        let available_h = ui.available_height().max(80.0);

        ScrollArea::vertical()
            .id_salt("day_timeline")
            .max_height(available_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ui.available_width().max(160.0);
                let hours = (DAY_END_MIN - DAY_START_MIN) as f32 / 60.0;
                let content_h = hours * HOUR_H + 24.0;
                let clip_rect = ui.clip_rect();
                let (grid_rect, _) = ui.allocate_exact_size(vec2(width, content_h), Sense::hover());
                let content_left = grid_rect.left() + LABEL_W;
                let content_right = grid_rect.right() - 2.0;
                let top = grid_rect.top() + 12.0;
                let bottom = top + hours * HOUR_H;

                // Hour + half-hour lines and labels.
                for h in (DAY_START_MIN / 60)..=(DAY_END_MIN / 60) {
                    let y = top + (h as f32 * 60.0 - DAY_START_MIN as f32) * px_per_min;
                    if y > bottom + 1.0 {
                        break;
                    }
                    let strong = h % 3 == 0;
                    ui.painter().line_segment(
                        [pos2(content_left, y), pos2(content_right, y)],
                        Stroke::new(1.0, if strong { BORDER } else { alpha(BORDER, 130) }),
                    );
                    if h < 24 {
                        let y2 = y + HOUR_H / 2.0;
                        if y2 < bottom {
                            ui.painter().line_segment(
                                [pos2(content_left, y2), pos2(content_right, y2)],
                                Stroke::new(1.0, alpha(BORDER, 45)),
                            );
                        }
                        text_at(
                            ui,
                            &format!("{h:02}:00"),
                            pos2(grid_rect.left() + 4.0, y - 6.0),
                            10.5,
                            FAINT,
                            LABEL_W - 6.0,
                        );
                    }
                }
                ui.painter().vline(
                    content_left - 4.0,
                    top..=bottom,
                    Stroke::new(1.0, BORDER),
                );

                let timeline = DayTimeline {
                    grid_rect,
                    clip_rect,
                    grid_top: top,
                    px_per_min,
                };

                let mut start_time_drag: Option<(String, TimeDragMode, f32, bool)> = None;
                let mut block_toggle: Option<String> = None;
                let mut block_popup: Option<(String, Pos2)> = None;

                for row in &timed {
                    let start = row.time.unwrap_or(DAY_START_MIN).max(DAY_START_MIN);
                    let dur = row.duration_min.max(15);
                    let top_y = top + (start - DAY_START_MIN) as f32 * px_per_min;
                    let vis_h = (dur as f32 * px_per_min).max(18.0);
                    let block = Rect::from_min_max(
                        pos2(content_left + 3.0, top_y),
                        pos2(content_right - 2.0, top_y + vis_h),
                    );
                    if block.bottom() <= top || block.top() >= bottom {
                        continue;
                    }
                    let resp = ui.interact(
                        block,
                        ui.scope_id().with(("time_block", &row.id)),
                        Sense::click_and_drag(),
                    );
                    let hover = ui.ctx().animate_bool_with_time(
                        resp.id.with("h"),
                        resp.hovered() || resp.dragged(),
                        0.12,
                    );
                    let color = row.color;

                    let base = if row.done {
                        mix(CARD, color, 0.06)
                    } else {
                        mix(CARD, color, 0.22)
                    };
                    let fill = mix(base, mix(CARD, color, 0.38), hover);
                    ui.painter().rect_filled(block, CornerRadius::same(7), fill);
                    ui.painter().rect_stroke(
                        block,
                        CornerRadius::same(7),
                        Stroke::new(
                            1.0,
                            alpha(color, if resp.dragged() { 220 } else { 130 }),
                        ),
                        StrokeKind::Inside,
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(block.min, vec2(3.5, block.height())),
                        CornerRadius::same(2),
                        if row.done { alpha(color, 130) } else { color },
                    );

                    let cb = Rect::from_center_size(
                        pos2(block.left() + 16.0, block.top() + 14.0),
                        vec2(11.0, 11.0),
                    );
                    draw_block_check(ui, cb, row.done, color);

                    let text_left = block.left() + 27.0;
                    let text_max = (block.right() - text_left - 6.0).max(10.0);
                    let title_color = if row.done { FAINT } else { TEXT };
                    let g = galley_single(
                        ui,
                        &row.title,
                        FontId::new(12.5, FontFamily::Proportional),
                        title_color,
                        text_max,
                    );
                    let title_pos = pos2(text_left, block.top() + 5.0);
                    let title_w = g.size().x;
                    ui.painter().galley(title_pos, g, title_color);
                    if row.done {
                        ui.painter().line_segment(
                            [
                                pos2(title_pos.x, title_pos.y + 7.0),
                                pos2(title_pos.x + title_w, title_pos.y + 7.0),
                            ],
                            Stroke::new(1.0, alpha(title_color, 170)),
                        );
                    }
                    if block.height() > 32.0 {
                        let label = format!(
                            "{} – {}",
                            format_time(start),
                            format_time(start.saturating_add(dur).min(DAY_END_MIN))
                        );
                        let tc = if row.done { FAINT } else { MUTED };
                        let g2 = galley_single(
                            ui,
                            &label,
                            FontId::new(10.5, FontFamily::Proportional),
                            tc,
                            text_max,
                        );
                        ui.painter().galley(pos2(text_left, block.top() + 22.0), g2, tc);
                    }

                    let handle = Rect::from_center_size(
                        pos2(block.center().x, block.bottom() - 4.0),
                        vec2(28.0, 3.0),
                    );
                    ui.painter().rect_filled(
                        handle,
                        CornerRadius::same(2),
                        alpha(color, if hover > 0.05 { 190 } else { 75 }),
                    );

                    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
                    let over_handle = pointer.map_or(false, |p| {
                        block.contains(p) && p.y >= block.bottom() - 9.0
                    });
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(if over_handle {
                            CursorIcon::ResizeVertical
                        } else {
                            CursorIcon::Default
                        });
                    }
                    if resp.clicked() {
                        if let Some(p) = pointer {
                            if p.x <= block.left() + 25.0 && block.contains(p) {
                                block_toggle = Some(row.id.clone());
                            }
                        }
                    }
                    if resp.double_clicked() {
                        if let Some(p) = pointer {
                            if !(p.x <= block.left() + 25.0 && block.contains(p)) {
                                block_popup = Some((row.id.clone(), p + vec2(0.0, 12.0)));
                            }
                        }
                    }
                    if resp.drag_started() {
                        let py = pointer.map(|p| p.y).unwrap_or(block.top());
                        let alt = ui.ctx().input(|i| i.modifiers.alt);
                        if py >= block.bottom() - 10.0 {
                            start_time_drag =
                                Some((row.id.clone(), TimeDragMode::Resize, 0.0, alt));
                        } else {
                            let grab =
                                ((py - block.top()) / px_per_min).clamp(0.0, dur as f32);
                            start_time_drag =
                                Some((row.id.clone(), TimeDragMode::Move, grab, alt));
                        }
                    }
                }

                if let Some((id, mode, grab, alt)) = start_time_drag {
                    if let Some(i) = self.db.task_index(&id) {
                        let orig_time = self.db.tasks[i].time;
                        let orig_len = self.db.tasks[i].duration_min.max(30);
                        let task_id = if alt {
                            self.db
                                .duplicate_task_on(&id, Some(day), Some(orig_time))
                                .unwrap_or_else(|| id.clone())
                        } else {
                            id
                        };
                        self.time_drag = Some(TimeDrag {
                            task: task_id,
                            mode,
                            grab_offset_min: grab,
                            orig_time,
                            orig_len,
                            is_copy: alt,
                        });
                    }
                }
                if let Some(id) = block_toggle {
                    self.toggle_task(&id, day);
                }
                if let Some((id, pos)) = block_popup {
                    self.open_task_popup(&id, pos, ui.ctx());
                }

                self.handle_time_drag(ui.ctx(), timeline, day);
                timeline_snapshot = Some(timeline);
            });

        self.day_timeline = timeline_snapshot;
        if let Some(t) = timeline_snapshot {
            let visible = t.grid_rect.intersect(t.clip_rect);
            if visible.is_positive() {
                self.day_rects.push((day, visible));
            }
        }
        let _ = area;
    }

    /// Apply an in-progress time-block move / resize, snap to 15 minutes.
    fn handle_time_drag(
        &mut self,
        ctx: &egui::Context,
        timeline: DayTimeline,
        day: NaiveDate,
    ) {
        let Some(drag) = self.time_drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if drag.is_copy {
                self.db.delete_task(&drag.task);
                self.mark_dirty();
            } else if let Some(i) = self.db.task_index(&drag.task) {
                self.db.tasks[i].time = drag.orig_time;
                self.db.tasks[i].duration_min = drag.orig_len;
                self.mark_dirty();
            }
            self.time_drag = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let down = ctx.input(|i| i.pointer.primary_down());
        let over_trash = pointer.map_or(false, |p| {
            self.trash_rect.map_or(false, |r| r.contains(p))
        });
        if over_trash {
            // Keep the task at its original time while hovering the trash so that
            // Ctrl+Z restores exactly the pre-drag state.
            if let Some(i) = self.db.task_index(&drag.task) {
                if !drag.is_copy {
                    self.db.tasks[i].time = drag.orig_time;
                    self.db.tasks[i].duration_min = drag.orig_len;
                }
            }
            if !down {
                if drag.is_copy {
                    self.db.delete_task(&drag.task);
                    self.mark_dirty();
                } else {
                    let task_id = drag.task.clone();
                    if let Some(undo) = self.db.take_task(&task_id) {
                        let label = undo.label();
                        self.push_undo(undo);
                        self.toast = Some((
                            format!("Deleted task · {label} · Ctrl+Z to undo"),
                            crate::now_time(ctx) + 2.8,
                        ));
                        self.mark_dirty();
                    }
                }
                self.time_drag = None;
            }
            return;
        }
        if !down {
            if drag.is_copy {
                if let Some(i) = self.db.task_index(&drag.task) {
                    let unchanged = self.db.tasks[i].time == drag.orig_time
                        && self.db.tasks[i].duration_min == drag.orig_len;
                    if unchanged {
                        self.db.delete_task(&drag.task);
                        self.mark_dirty();
                    } else {
                        let label = self.db.tasks[i].title.clone();
                        self.push_undo(DeleteUndo::CreatedTask {
                            label,
                            ids: vec![drag.task.clone()],
                        });
                        self.toast = Some((
                            "Task copied - Ctrl+Z to undo".into(),
                            crate::now_time(ctx) + 2.2,
                        ));
                    }
                }
            }
            self.time_drag = None;
            return;
        }
        let Some(p) = pointer else {
            return;
        };
        let Some(i) = self.db.task_index(&drag.task) else {
            self.time_drag = None;
            return;
        };
        let in_grid = timeline.grid_rect.contains(p) && timeline.clip_rect.contains(p);
        // An unscheduled chip only gets a time once it is over the grid.
        if drag.orig_time.is_none() && !in_grid {
            if self.db.tasks[i].time.is_some() {
                self.db.tasks[i].time = None;
            }
            return;
        }
        let raw = (p.y - timeline.grid_top) / timeline.px_per_min + DAY_START_MIN as f32;
        match drag.mode {
            TimeDragMode::Move => {
                let start = snap_minutes(raw - drag.grab_offset_min, SNAP_MIN) as u16;
                let max_start = DAY_END_MIN.saturating_sub(drag.orig_len);
                let start = start.clamp(DAY_START_MIN, max_start.max(DAY_START_MIN));
                if self.db.tasks[i].time != Some(start) || self.db.tasks[i].duration_min != drag.orig_len {
                    self.db.tasks[i].time = Some(start);
                    self.db.tasks[i].duration_min = drag.orig_len;
                    self.mark_dirty();
                }
            }
            TimeDragMode::Resize => {
                let start = drag.orig_time.unwrap_or(DAY_START_MIN).max(DAY_START_MIN);
                let raw_end = snap_minutes(raw, SNAP_MIN) as u16;
                let remaining = DAY_END_MIN.saturating_sub(start).max(30);
                let len = raw_end
                    .saturating_sub(start)
                    .clamp(30, remaining);
                if self.db.tasks[i].duration_min != len {
                    self.db.tasks[i].duration_min = len;
                    self.mark_dirty();
                }
            }
        }
        if self.anchor != day {
            self.anchor = day;
        }
    }
}
