//! Day view: hourly timeline with draggable / resizable task time blocks.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{DayTimeline, NewSlotPopup, RowData, SlotSelect, TimeDrag, TimeDragMode, TrellisApp, short_date};
use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2,
    Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub const DAY_START_MIN: u16 = 6 * 60;
pub const DAY_END_MIN: u16 = 24 * 60;
const DEFAULT_HOUR_H: f32 = 48.0;
const MIN_BLOCK_H: f32 = 34.0;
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

fn minute_at_timeline(timeline: &DayTimeline, y: f32) -> u16 {
    let raw = (y - timeline.grid_top) / timeline.px_per_min + DAY_START_MIN as f32;
    snap_minutes(raw, SNAP_MIN).clamp(DAY_START_MIN, DAY_END_MIN)
}

impl TrellisApp {
    /// Hourly timeline for `self.anchor`: unscheduled chips on top, then 06:00-24:00 grid.
    pub fn calendar_day(&mut self, ui: &mut Ui, area: Rect) {
        let day = self.anchor;
        let today = today();
        let rows = self.rows_for_day(day);
        let unscheduled: Vec<RowData> = rows.iter().filter(|r| r.time.is_none()).cloned().collect();
        let timed: Vec<RowData> = rows.iter().filter(|r| r.time.is_some()).cloned().collect();
        let hour_h = DEFAULT_HOUR_H * self.calendar_zoom;
        let pct = (self.calendar_zoom * 100.0).round() as i32;

        ui.horizontal(|ui| {
            ui.label(RichText::new("DAY TIMELINE").size(10.5).strong().color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Drag empty slot to add \u{00b7} bottom edge resizes \u{00b7} Ctrl+scroll zoom {pct}% \u{00b7} Ctrl+0 reset"
                    ))
                    .size(11.0)
                    .color(FAINT),
                );
            });
        });
        ui.add_space(4.0);

        let mut pending_toggle: Option<String> = None;
        let mut pending_popup: Option<(String, Pos2)> = None;
        let mut pending_time_drag: Option<(String, bool)> = None;
        let mut pending_select_task: Option<String> = None;
        let select_mod = ui.ctx().input(|i| i.modifiers.command || i.modifiers.ctrl);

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
                            RichText::new("Nothing unscheduled. Add a task below, drag over an empty timeline slot, or drop a note on the timeline.")
                                .size(11.5)
                                .color(FAINT),
                        );
                    } else {
                        for row in &unscheduled {
                            let mut info = Self::chip_info_for(row, today, true);
                            // Repeating habits can also be dragged onto the timeline to get a time.
                            info.draggable = true;
                            info.selected = self.selected_tasks.contains(&row.id);
                            let alt = ui.ctx().input(|i| i.modifiers.alt);
                            let cr = chip(ui, &info, None, 232.0, 22.0);
                            if cr.response.clicked() && select_mod {
                                pending_select_task = Some(row.id.clone());
                            } else if cr.toggled {
                                pending_toggle = Some(row.id.clone());
                            } else if cr.response.clicked() {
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
        if let Some(id) = pending_select_task {
            self.toggle_task_selection(&id);
        }
        if let Some(id) = pending_toggle {
            self.toggle_task(&id, day);
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }
        if let Some((id, alt)) = pending_time_drag {
            if !alt && self.selected_tasks.contains(&id) && self.selected_tasks.len() > 1 {
                self.start_drag(&id, Some(day));
            } else if let Some(i) = self.db.task_index(&id) {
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
                    orig_len: self.db.tasks[i].duration_min.max(15),
                    is_copy: alt,
                });
            }
        }

        ui.add_space(4.0);
        let mut timeline_snapshot: Option<DayTimeline> = None;
        let mut pending_block_select: Option<String> = None;
        let mut pending_group_drag: Option<(String, Option<NaiveDate>)> = None;
        let available_h = ui.available_height().max(80.0);

        ScrollArea::vertical()
            .id_salt("day_timeline")
            .max_height(available_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ui.available_width().max(160.0);
                let hours = (DAY_END_MIN - DAY_START_MIN) as f32 / 60.0;
                let content_h = hours * hour_h + 24.0;
                let clip_rect = ui.clip_rect();
                let (grid_rect, grid_resp) =
                    ui.allocate_exact_size(vec2(width, content_h), Sense::click_and_drag());
                let content_left = grid_rect.left() + LABEL_W;
                let content_right = grid_rect.right() - 2.0;
                let top = grid_rect.top() + 12.0;
                let bottom = top + hours * hour_h;
                let px_per_min = hour_h / 60.0;
                let timeline = DayTimeline {
                    grid_rect,
                    clip_rect,
                    grid_top: top,
                    px_per_min,
                };

                // Hour lines/labels, half-hour guides, and small 15/30 minute ruler ticks.
                for q in (DAY_START_MIN / 15)..=(DAY_END_MIN / 15) {
                    let mins = q * 15;
                    let y = top + (mins - DAY_START_MIN) as f32 * px_per_min;
                    if y > bottom + 1.0 {
                        break;
                    }
                    let is_hour = mins % 60 == 0;
                    let is_half = mins % 30 == 0;
                    if is_hour {
                        let strong = (mins / 60) % 3 == 0;
                        ui.painter().line_segment(
                            [pos2(content_left, y), pos2(content_right, y)],
                            Stroke::new(1.0, if strong { BORDER } else { alpha(BORDER, 130) }),
                        );
                        if mins < 24 * 60 {
                            text_at(
                                ui,
                                &format!("{:02}:00", mins / 60),
                                pos2(grid_rect.left() + 4.0, y - 6.0),
                                10.5,
                                FAINT,
                                LABEL_W - 6.0,
                            );
                        }
                    } else if is_half {
                        ui.painter().line_segment(
                            [pos2(content_left, y), pos2(content_right, y)],
                            Stroke::new(1.0, alpha(BORDER, 80)),
                        );
                    }
                    let line_x = content_left - 4.0;
                    let (tick_len, tick_color) = if is_hour {
                        (9.0, BORDER_HI)
                    } else if is_half {
                        (7.0, alpha(FAINT, 210))
                    } else {
                        (4.5, alpha(FAINT, 145))
                    };
                    ui.painter().line_segment(
                        [pos2(line_x - tick_len, y), pos2(line_x, y)],
                        Stroke::new(1.0, tick_color),
                    );
                }
                ui.painter().vline(
                    content_left - 4.0,
                    top..=bottom,
                    Stroke::new(1.0, BORDER),
                );

                let mut start_time_drag: Option<(String, TimeDragMode, f32, bool)> = None;
                let mut block_toggle: Option<String> = None;
                let mut block_popup: Option<(String, Pos2)> = None;
                let mut block_rects: Vec<Rect> = Vec::new();

                for row in &timed {
                    let start = row.time.unwrap_or(DAY_START_MIN).max(DAY_START_MIN);
                    let dur = row.duration_min.max(15);
                    let top_y = top + (start - DAY_START_MIN) as f32 * px_per_min;
                    // Keep very short slots readable (title + duration always visible).
                    let vis_h = (dur as f32 * px_per_min).max(MIN_BLOCK_H);
                    let block = Rect::from_min_max(
                        pos2(content_left + 3.0, top_y),
                        pos2(content_right - 2.0, top_y + vis_h),
                    );
                    if block.bottom() <= top || block.top() >= bottom {
                        continue;
                    }
                    block_rects.push(block);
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
                    let is_selected = self.selected_tasks.contains(&row.id);
                    let fill = if is_selected {
                        mix(fill, ACCENT, 0.18)
                    } else {
                        fill
                    };
                    ui.painter().rect_filled(block, CornerRadius::same(7), fill);
                    if is_selected {
                        ui.painter().rect_stroke(
                            block,
                            CornerRadius::same(7),
                            Stroke::new(2.0, alpha(ACCENT, 235)),
                            StrokeKind::Inside,
                        );
                    } else {
                        ui.painter().rect_stroke(
                            block,
                            CornerRadius::same(7),
                            Stroke::new(
                                1.0,
                                alpha(color, if resp.dragged() { 220 } else { 130 }),
                            ),
                            StrokeKind::Inside,
                        );
                    }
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

                    // Duration badge (replaces the redundant "13:00 - 14:30" text).
                    let dur_label = format_duration(dur);
                    let dur_color = if row.done { FAINT } else { MUTED };
                    let dur_g = galley_single(
                        ui,
                        &dur_label,
                        FontId::new(10.5, FontFamily::Proportional),
                        dur_color,
                        120.0,
                    );
                    let pill_pad = 5.0;
                    let pill_w = dur_g.size().x + pill_pad * 2.0;
                    let pill_h = dur_g.size().y + 4.0;
                    let pill = Rect::from_min_size(
                        pos2(
                            (block.right() - 7.0 - pill_w).max(block.left() + 30.0),
                            block.top() + 4.0,
                        ),
                        vec2(pill_w, pill_h),
                    );
                    ui.painter().rect_filled(
                        pill,
                        CornerRadius::same(4),
                        alpha(color, if row.done { 24 } else { 62 }),
                    );
                    ui.painter().galley(
                        pos2(
                            pill.center().x - dur_g.size().x / 2.0,
                            pill.center().y - dur_g.size().y / 2.0,
                        ),
                        dur_g,
                        dur_color,
                    );

                    let text_left = block.left() + 27.0;
                    let title_max = (pill.left() - 6.0 - text_left).max(10.0);
                    let title_color = if row.done { FAINT } else { TEXT };
                    let g = galley_single(
                        ui,
                        &row.title,
                        FontId::new(12.5, FontFamily::Proportional),
                        title_color,
                        title_max,
                    );
                    let title_pos = pos2(text_left, block.top() + 5.5);
                    let title_w = g.size().x;
                    ui.painter().galley(title_pos, g, title_color);
                    if row.done {
                        ui.painter().line_segment(
                            [
                                pos2(title_pos.x, title_pos.y + 7.5),
                                pos2(title_pos.x + title_w, title_pos.y + 7.5),
                            ],
                            Stroke::new(1.0, alpha(title_color, 170)),
                        );
                    }

                    let handle = Rect::from_center_size(
                        pos2(block.center().x, block.bottom() - 4.0),
                        vec2(36.0, 4.0),
                    );
                    ui.painter().rect_filled(
                        handle,
                        CornerRadius::same(2),
                        alpha(color, if hover > 0.05 { 230 } else { 135 }),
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
                        if ui.ctx().input(|i| i.modifiers.command || i.modifiers.ctrl) {
                            pending_block_select = Some(row.id.clone());
                        } else if let Some(p) = pointer {
                            if p.x <= block.left() + 25.0 && block.contains(p) {
                                block_toggle = Some(row.id.clone());
                            } else {
                                block_popup = Some((row.id.clone(), p + vec2(0.0, 12.0)));
                            }
                        } else {
                            block_popup = Some((
                                row.id.clone(),
                                block.left_bottom() + vec2(8.0, 6.0),
                            ));
                        }
                    }
                    if resp.drag_started() {
                        let press = ui.ctx().input(|i| i.pointer.press_origin()).or(pointer);
                        let alt = ui.ctx().input(|i| i.modifiers.alt);
                        if let Some(pp) = press {
                            let press_min = ((pp.y - top) / px_per_min
                                + DAY_START_MIN as f32)
                                .clamp(DAY_START_MIN as f32, DAY_END_MIN as f32);
                            let resize_zone =
                                pp.x >= block.left() && pp.x <= block.right()
                                    && pp.y >= block.bottom() - 8.5;
                            if resize_zone {
                                // Offset from the pointer's press time to the slot's real end,
                                // so expanded short blocks resize smoothly with no jump.
                                let end_min = start as f32 + dur as f32;
                                let offset = end_min - press_min;
                                start_time_drag =
                                    Some((row.id.clone(), TimeDragMode::Resize, offset, alt));
                            } else {
                                let grab = (press_min - start as f32).max(0.0);
                                start_time_drag =
                                    Some((row.id.clone(), TimeDragMode::Move, grab, alt));
                            }
                        }
                    }
                }

                if let Some((id, mode, grab, alt)) = start_time_drag {
                    if !alt
                        && self.selected_tasks.contains(&id)
                        && self.selected_tasks.len() > 1
                    {
                        pending_group_drag = Some((id, Some(day)));
                    } else if let Some(i) = self.db.task_index(&id) {
                        let orig_time = self.db.tasks[i].time;
                        let orig_len = self.db.tasks[i].duration_min.max(15);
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

                let grid_area = Rect::from_min_max(
                    pos2(content_left, top),
                    pos2(content_right, bottom),
                );
                self.handle_slot_drag(
                    ui.ctx(),
                    timeline,
                    grid_area,
                    &grid_resp,
                    &block_rects,
                    day,
                );
                self.draw_slot_selection(ui, timeline);
                self.handle_time_drag(ui.ctx(), timeline, day);
                timeline_snapshot = Some(timeline);
            });

        if let Some(id) = pending_block_select {
            self.toggle_task_selection(&id);
        }
        if let Some((id, from)) = pending_group_drag {
            self.start_drag(&id, from);
        }
        self.day_timeline = timeline_snapshot;
        if let Some(t) = timeline_snapshot {
            let visible = t.grid_rect.intersect(t.clip_rect);
            if visible.is_positive() {
                self.day_rects.push((day, visible));
            }
        }
        let _ = area;
    }

    /// Drag over an empty timeline area to create a task directly in that slot.
    fn handle_slot_drag(
        &mut self,
        ctx: &egui::Context,
        timeline: DayTimeline,
        grid_area: Rect,
        grid_resp: &egui::Response,
        block_rects: &[Rect],
        day: NaiveDate,
    ) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.slot_select = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let down = ctx.input(|i| i.pointer.primary_down());
        if self.slot_select.is_none() && grid_resp.drag_started() && self.time_drag.is_none() {
            let press = ctx.input(|i| i.pointer.press_origin()).or(pointer);
            if let Some(p0) = press {
                if grid_area.contains(p0) && !block_rects.iter().any(|r| r.contains(p0)) {
                    let m = minute_at_timeline(&timeline, p0.y);
                    self.slot_select = Some(SlotSelect {
                        day,
                        anchor_min: m,
                        current_min: m,
                    });
                }
            }
        }
        if let Some(sel) = self.slot_select.as_mut() {
            if sel.day != day {
                self.slot_select = None;
                return;
            }
            if let Some(p) = pointer {
                let bottom_y = timeline.grid_top
                    + (DAY_END_MIN - DAY_START_MIN) as f32 * timeline.px_per_min;
                sel.current_min =
                    minute_at_timeline(&timeline, p.y.clamp(timeline.grid_top, bottom_y));
            }
            if !down {
                let sel = self.slot_select.take().unwrap();
                let (a, b) = if sel.anchor_min <= sel.current_min {
                    (sel.anchor_min, sel.current_min)
                } else {
                    (sel.current_min, sel.anchor_min)
                };
                let start = a.min(DAY_END_MIN.saturating_sub(SNAP_MIN));
                let end = b.max(start.saturating_add(SNAP_MIN)).min(DAY_END_MIN);
                let pos = pointer
                    .map(|p| p + vec2(12.0, 12.0))
                    .unwrap_or_else(|| pos2(grid_area.left() + 40.0, grid_area.top() + 40.0));
                self.open_slot_popup(ctx, day, start, end, pos);
            }
        }
    }

    /// Paint the active drag-selection highlight and its time/duration readout.
    fn draw_slot_selection(&mut self, ui: &mut Ui, timeline: DayTimeline) {
        let Some(sel) = &self.slot_select else {
            return;
        };
        if sel.day != self.anchor {
            return;
        }
        let (a, b) = if sel.anchor_min <= sel.current_min {
            (sel.anchor_min, sel.current_min)
        } else {
            (sel.current_min, sel.anchor_min)
        };
        let y0 = timeline.grid_top + (a - DAY_START_MIN) as f32 * timeline.px_per_min;
        let y1 = timeline.grid_top + (b - DAY_START_MIN) as f32 * timeline.px_per_min;
        let x0 = timeline.grid_rect.left() + LABEL_W + 3.0;
        let x1 = timeline.grid_rect.right() - 4.0;
        let rect = Rect::from_min_max(
            pos2(x0, y0.min(y1)),
            pos2(x1, y1.max(y0).max(y0.min(y1) + 2.0)),
        );
        let painter = ui.painter().with_clip_rect(timeline.clip_rect);
        painter.rect_filled(rect, CornerRadius::same(7), alpha(ACCENT, 36));
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.2, alpha(ACCENT, 225)),
            StrokeKind::Inside,
        );
        let label = format!(
            "{} - {} \u{00b7} {}",
            format_time(a),
            format_time(b),
            format_duration(b.saturating_sub(a).max(15))
        );
        let g = galley_single(
            ui,
            &label,
            FontId::new(11.0, FontFamily::Proportional),
            TEXT,
            (rect.width() - 16.0).max(40.0),
        );
        let ly = if rect.height() >= 22.0 {
            rect.top() + 4.0
        } else {
            (rect.top() - 16.0).max(timeline.grid_top)
        };
        painter.galley(pos2(rect.left() + 8.0, ly), g, TEXT);
    }

    fn open_slot_popup(
        &mut self,
        ctx: &egui::Context,
        day: NaiveDate,
        start_min: u16,
        end_min: u16,
        pos: Pos2,
    ) {
        let valid = |id: &Id| self.db.project(id).is_some();
        let project = self
            .selected_project
            .clone()
            .filter(valid)
            .or_else(|| self.last_project.clone().filter(valid))
            .or_else(|| self.db.projects.first().map(|p| p.id.clone()));
        let pos = crate::clamp_popup(ctx, pos, vec2(320.0, 220.0));
        self.new_slot_popup = Some(NewSlotPopup {
            day,
            start_min,
            end_min,
            title: String::new(),
            project,
            pos,
            opened: crate::now_time(ctx),
            focus_title: true,
        });
        self.task_popup = None;
    }

    /// Floating composer for a slot drag-selected on the Day timeline.
    pub fn new_slot_popup_ui(&mut self, ctx: &egui::Context) {
        let Some(mut popup) = self.new_slot_popup.clone() else {
            return;
        };
        if popup
            .project
            .as_ref()
            .map_or(true, |id| self.db.project(id).is_none())
        {
            popup.project = self.db.projects.first().map(|p| p.id.clone());
        }
        let mut close = false;
        let mut submit = false;
        let opened = popup.opened;
        let area = egui::Area::new(egui::Id::unique("new_slot_popup"))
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
                                RichText::new("NEW TASK")
                                    .size(10.5)
                                    .strong()
                                    .color(MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if text_button(ui, "X", MUTED, 13.0)
                                    .on_hover_text("Close (Esc)")
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                            tag(ui, &short_date(popup.day), MUTED, false);
                            ui.label(
                                RichText::new(format!(
                                    "{} - {}",
                                    format_time(popup.start_min),
                                    format_time(popup.end_min)
                                ))
                                .size(12.5)
                                .color(TEXT),
                            );
                            let dur = popup.end_min.saturating_sub(popup.start_min).max(15);
                            tag(ui, &format_duration(dur), ACCENT, false);
                        });
                        ui.add_space(6.0);
                        let title_resp = ui.add(
                            egui::TextEdit::singleline(&mut popup.title)
                                .id(egui::Id::unique("new_slot_title"))
                                .hint_text(
                                    RichText::new("Task title...")
                                        .size(13.0)
                                        .color(FAINT),
                                )
                                .desired_width(f32::INFINITY)
                                .frame(
                                    Frame::NONE
                                        .fill(INPUT)
                                        .corner_radius(8)
                                        .inner_margin(8),
                                ),
                        );
                        if popup.focus_title {
                            title_resp.request_focus();
                            popup.focus_title = false;
                        }
                        if title_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            submit = true;
                        }
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Project").size(11.5).color(MUTED));
                            let cur_name = popup
                                .project
                                .as_ref()
                                .and_then(|id| self.db.project(id))
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| "No project".into());
                            let cur_color = popup
                                .project
                                .as_ref()
                                .and_then(|id| self.db.project(id))
                                .map(|p| project_color(p.color))
                                .unwrap_or(FAINT);
                            egui::ComboBox::from_id_salt("new_slot_project")
                                .selected_text(
                                    RichText::new(cur_name).size(12.0).color(cur_color),
                                )
                                .width(180.0)
                                .show_ui(ui, |ui| {
                                    for p in &self.db.projects {
                                        if ui
                                            .selectable_label(
                                                popup.project.as_ref() == Some(&p.id),
                                                &p.name,
                                            )
                                            .clicked()
                                        {
                                            popup.project = Some(p.id.clone());
                                        }
                                    }
                                });
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if soft_button(ui, "Cancel", MUTED).clicked() {
                                close = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let can = !popup.title.trim().is_empty()
                                    && popup.project.is_some();
                                let btn = ui.add_enabled(
                                    can,
                                    egui::Button::new(
                                        RichText::new("Add task")
                                            .size(12.5)
                                            .strong()
                                            .color(Color32::from_rgb(0x10, 0x14, 0x1c)),
                                    )
                                    .fill(ACCENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(8),
                                );
                                if btn.clicked() {
                                    submit = true;
                                }
                            });
                        });
                        ui.label(
                            RichText::new("Enter to add \u{00b7} Esc to cancel")
                                .size(10.5)
                                .color(FAINT),
                        );
                    });
            });
        let popup_rect = area.response.rect;
        let nested_popup_open = ctx.any_popup_open() || self.date_pick.is_some();
        let now = crate::now_time(ctx);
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
        if submit {
            let title = popup.title.trim().to_string();
            if let Some(pid) = popup.project.clone() {
                if !title.is_empty() {
                    let start = popup
                        .start_min
                        .clamp(DAY_START_MIN, DAY_END_MIN.saturating_sub(15));
                    let end = popup.end_min.clamp(
                        start.saturating_add(15),
                        DAY_END_MIN.max(start.saturating_add(15)),
                    );
                    let task = self.db.add_task(&pid, &title, popup.day, Repeat::None, None);
                    if let Some(i) = self.db.task_index(&task.id) {
                        self.db.tasks[i].time = Some(start);
                        self.db.tasks[i].duration_min = end.saturating_sub(start).max(15);
                    }
                    self.toast = Some((
                        format!(
                            "Task created: {} - {} \u{00b7} {}",
                            format_time(start),
                            format_time(end),
                            format_duration(end.saturating_sub(start).max(15))
                        ),
                        crate::now_time(ctx) + 2.4,
                    ));
                    self.last_project = Some(pid);
                    self.new_slot_popup = None;
                    self.task_popup = None;
                    self.mark_dirty();
                }
            }
            return;
        }
        if close || dismiss {
            self.new_slot_popup = None;
        } else {
            self.new_slot_popup = Some(popup);
        }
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
                        self.selected_tasks.remove(&task_id);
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
                let raw_end = snap_minutes(raw + drag.grab_offset_min, SNAP_MIN) as u16;
                let remaining = DAY_END_MIN.saturating_sub(start).max(15);
                let len = raw_end
                    .saturating_sub(start)
                    .clamp(15, remaining);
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
