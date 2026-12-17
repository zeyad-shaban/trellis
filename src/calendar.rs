//! Calendar views: week (agenda rows) and month grid, both with drag & drop.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::TrellisApp;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};

impl TrellisApp {
    /// Week view: one row per day, chips wrap inside the row.
    pub fn calendar_week(&mut self, ui: &mut Ui, area: Rect) {
        let today = today();
        let anchor = self.anchor;
        let ws = week_start(anchor);
        let gap = 5.0;
        let row_h = ((area.height() - 6.0 * gap) / 7.0).max(30.0);
        let mut pending_select: Option<NaiveDate> = None;

        for i in 0..7 {
            let day = ws + Duration::days(i);
            let rect = Rect::from_min_size(
                pos2(area.left(), area.top() + i as f32 * (row_h + gap)),
                vec2(area.width(), row_h),
            );
            self.day_rects.push((day, rect));

            let is_today = day == today;
            let selected = day == anchor;
            let cell_resp = ui.interact(rect, ui.scope_id().with(("wk_row", day)), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(
                cell_resp.id.with("h"),
                cell_resp.hovered() && self.drag.is_none(),
                0.12,
            );

            let base = if is_today {
                mix(PANEL, ACCENT, 0.10)
            } else if selected {
                mix(PANEL, CARD, 0.55)
            } else {
                PANEL
            };
            let fill = mix(base, CARD, hover * 0.8);
            let radius = CornerRadius::same(12);
            ui.painter().rect_filled(rect, radius, fill);
            if selected {
                ui.painter().rect_stroke(
                    rect,
                    radius,
                    Stroke::new(1.2, alpha(ACCENT, 160)),
                    StrokeKind::Inside,
                );
            }

            // Date block on the left
            let wd = day.format("%a").to_string().to_uppercase();
            let wd_color = if is_today { ACCENT } else { FAINT };
            text_at(ui, &wd, pos2(rect.left() + 14.0, rect.top() + 8.0), 10.5, wd_color, 60.0);
            let day_color = if is_today || selected { TEXT } else { MUTED };
            text_at(
                ui,
                &day.day().to_string(),
                pos2(rect.left() + 14.0, rect.top() + 21.0),
                21.0,
                day_color,
                60.0,
            );
            let date_w = 74.0;
            ui.painter().vline(
                rect.left() + date_w + 6.0,
                (rect.top() + 8.0)..=(rect.bottom() - 8.0),
                Stroke::new(1.0, BORDER),
            );

            // Chips: pack greedily into lines; if some don't fit, the last line ends
            // with "+N more" so nothing is hidden silently.
            let rows = self.rows_for_day(day);
            let chips_rect = Rect::from_min_max(
                pos2(rect.left() + date_w + 16.0, rect.top() + 3.0),
                pos2(rect.right() - 6.0, rect.bottom() - 3.0),
            );
            if rows.is_empty() {
                if is_today {
                    let g = galley_single(
                        ui,
                        "Nothing planned — drag a task here or add one below",
                        FontId::new(12.0, FontFamily::Proportional),
                        FAINT,
                        chips_rect.width(),
                    );
                    ui.painter().galley(
                        pos2(chips_rect.left(), chips_rect.center().y - g.size().y / 2.0),
                        g,
                        FAINT,
                    );
                }
            } else {
                const CHIP_H: f32 = 20.0;
                const GAP_X: f32 = 5.0;
                const GAP_Y: f32 = 3.0;
                let avail_w = chips_rect.width();
                let max_lines =
                    (((chips_rect.height() + GAP_Y) / (CHIP_H + GAP_Y)).floor() as usize).max(1);
                let infos: Vec<ChipInfo> = rows.iter().map(|r| Self::chip_info(r, today)).collect();
                let widths: Vec<f32> = infos
                    .iter()
                    .map(|i| chip_natural_w(ui, i).min(avail_w).max(54.0))
                    .collect();

                // Greedy line packing.
                let mut lines: Vec<Vec<usize>> = Vec::new();
                let mut line_w: Vec<f32> = Vec::new();
                for (i, w) in widths.iter().copied().enumerate() {
                    let new_line = match lines.last() {
                        None => true,
                        Some(l) if l.is_empty() => false,
                        Some(_) => line_w.last().copied().unwrap_or(0.0) + GAP_X + w > avail_w + 0.5,
                    };
                    if new_line {
                        if lines.len() == max_lines {
                            break;
                        }
                        lines.push(vec![i]);
                        line_w.push(w);
                    } else {
                        lines.last_mut().unwrap().push(i);
                        *line_w.last_mut().unwrap() += GAP_X + w;
                    }
                }
                let mut shown: usize = lines.iter().map(Vec::len).sum();
                let hint_font = FontId::new(11.5, FontFamily::Proportional);
                if shown < rows.len() {
                    // Make room for "+N more" on the last line.
                    while let Some(last) = lines.last_mut() {
                        let hidden = rows.len() - shown;
                        let hint_w = text_width(ui, &format!("+{hidden} more"), hint_font.clone()) + 8.0;
                        let used = line_w.last().copied().unwrap_or(0.0);
                        if !last.is_empty() && used + GAP_X + hint_w > avail_w + 0.5 {
                            last.pop();
                            shown -= 1;
                            let lw: f32 = last.iter().map(|&j| widths[j]).sum::<f32>()
                                + GAP_X * last.len().saturating_sub(1) as f32;
                            *line_w.last_mut().unwrap() = lw;
                        } else if last.is_empty() && lines.len() > 1 {
                            lines.pop();
                            line_w.pop();
                        } else {
                            break;
                        }
                    }
                    shown = lines.iter().map(Vec::len).sum();
                }
                let more = rows.len().saturating_sub(shown);

                let mut drag_start: Option<String> = None;
                let mut chip_clicked: Option<NaiveDate> = None;
                for (li, line) in lines.iter().enumerate() {
                    let line_rect = Rect::from_min_size(
                        pos2(chips_rect.left(), chips_rect.top() + li as f32 * (CHIP_H + GAP_Y)),
                        vec2(avail_w, CHIP_H),
                    );
                    let is_last = li + 1 == lines.len();
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(line_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.set_clip_rect(rect.intersect(chips_rect));
                            ui.spacing_mut().item_spacing = vec2(GAP_X, 0.0);
                            for &i in line {
                                let r = chip(ui, &infos[i], None, widths[i], CHIP_H);
                                if r.drag_started() {
                                    drag_start = Some(rows[i].id.clone());
                                }
                                if r.clicked() {
                                    chip_clicked = Some(day);
                                }
                            }
                            if is_last && more > 0 {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("+{more} more"))
                                            .size(11.5)
                                            .color(FAINT),
                                    )
                                    .selectable(false),
                                );
                            }
                        },
                    );
                }
                if let Some(id) = drag_start {
                    self.start_drag(&id, day);
                }
                if let Some(d) = chip_clicked {
                    pending_select = Some(d);
                }
            }

            if cell_resp.clicked() {
                pending_select = Some(day);
            }
        }

        if let Some(d) = pending_select {
            self.anchor = d;
            self.editing = None;
        }
    }

    /// Month view: classic 7-column grid.
    pub fn calendar_month(&mut self, ui: &mut Ui, area: Rect) {
        let today = today();
        let anchor = self.anchor;
        let first = month_start(anchor);
        let grid_start =
            first - Duration::days(first.weekday().num_days_from_monday() as i64);
        let dim = days_in_month(first.year(), first.month());
        let last = first + Duration::days((dim - 1) as i64);
        let num_days = (last - grid_start).num_days() + 1;
        let weeks = ((num_days as f32) / 7.0).ceil().max(5.0) as usize;

        let header_h = 22.0;
        let gap = 5.0;
        let cell_w = (area.width() - gap * 6.0) / 7.0;
        let cell_h = ((area.height() - header_h - gap * (weeks as f32 - 1.0)) / weeks as f32).max(30.0);

        // Weekday header
        for (c, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
            .iter()
            .enumerate()
        {
            let x = area.left() + c as f32 * (cell_w + gap);
            let g = galley_single(
                ui,
                name,
                FontId::new(11.0, FontFamily::Proportional),
                FAINT,
                cell_w,
            );
            ui.painter().galley(
                pos2(x + (cell_w - g.size().x) / 2.0, area.top() + (header_h - g.size().y) / 2.0),
                g,
                FAINT,
            );
        }

        let grid_top = area.top() + header_h;
        let mut pending_select: Option<NaiveDate> = None;

        for idx in 0..(weeks * 7) {
            let day = grid_start + Duration::days(idx as i64);
            let r = idx / 7;
            let c = idx % 7;
            let cell = Rect::from_min_size(
                pos2(
                    area.left() + c as f32 * (cell_w + gap),
                    grid_top + r as f32 * (cell_h + gap),
                ),
                vec2(cell_w, cell_h),
            );
            self.day_rects.push((day, cell));

            let in_month = day.month() == anchor.month() && day.year() == anchor.year();
            let is_today = day == today;
            let selected = day == anchor;

            let cell_resp = ui.interact(cell, ui.scope_id().with(("mo_cell", day)), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(
                cell_resp.id.with("h"),
                cell_resp.hovered() && self.drag.is_none(),
                0.12,
            );

            let base = if in_month {
                PANEL
            } else {
                mix(PANEL, BG, 0.55)
            };
            let selected_base = if selected { mix(base, ACCENT, 0.13) } else { base };
            let fill = mix(selected_base, CARD, hover * 0.8);
            let radius = CornerRadius::same(10);
            ui.painter().rect_filled(cell, radius, fill);
            if selected {
                ui.painter().rect_stroke(
                    cell,
                    radius,
                    Stroke::new(1.4, alpha(ACCENT, 190)),
                    StrokeKind::Inside,
                );
            } else if is_today {
                ui.painter().rect_stroke(
                    cell,
                    radius,
                    Stroke::new(1.2, alpha(ACCENT, 95)),
                    StrokeKind::Inside,
                );
            }

            // Day number
            let num_color = if is_today {
                Color32::from_rgb(0x10, 0x14, 0x1c)
            } else if in_month {
                if selected { TEXT } else { MUTED }
            } else {
                FAINT
            };
            let center = pos2(cell.left() + 16.0, cell.top() + 15.0);
            if is_today {
                ui.painter().circle_filled(center, 10.0, ACCENT);
            }
            let g = galley_single(
                ui,
                &day.day().to_string(),
                FontId::new(12.5, FontFamily::Proportional),
                num_color,
                30.0,
            );
            ui.painter().galley(
                pos2(center.x - g.size().x / 2.0, center.y - g.size().y / 2.0),
                g,
                num_color,
            );

            // Small dot if something is due that day (deadline, not planned that day)
            let has_due = !self.db.deadlines_on(day).is_empty();
            if has_due {
                ui.painter()
                    .circle_filled(pos2(cell.right() - 11.0, cell.top() + 11.0), 2.6, AMBER);
            }

            // Chips
            let rows = self.rows_for_day(day);
            let chips_rect = Rect::from_min_max(
                pos2(cell.left() + 4.0, cell.top() + 26.0),
                pos2(cell.right() - 4.0, cell.bottom() - 4.0),
            );
            let chip_h = 19.0;
            let chip_gap = 3.0;
            let max_chips = (((chips_rect.height() + chip_gap) / (chip_h + chip_gap)).floor())
                .max(0.0) as usize;

            if max_chips > 0 && !rows.is_empty() {
                let show_n = if rows.len() > max_chips {
                    (max_chips - 1).max(1)
                } else {
                    rows.len()
                };
                let more = rows.len() - show_n.min(rows.len());
                let mut drag_start: Option<String> = None;
                let mut chip_clicked: Option<NaiveDate> = None;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(chips_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(cell.intersect(chips_rect));
                        ui.spacing_mut().item_spacing = vec2(0.0, chip_gap);
                        for row in rows.iter().take(show_n) {
                            let info = Self::chip_info(row, today);
                            let resp = chip(ui, &info, Some(chips_rect.width()), chips_rect.width(), chip_h);
                            if resp.drag_started() {
                                drag_start = Some(row.id.clone());
                            }
                            if resp.clicked() {
                                chip_clicked = Some(day);
                            }
                        }
                        if more > 0 && show_n >= 1 {
                            let (r, _) = ui.allocate_exact_size(
                                vec2(chips_rect.width(), 13.0),
                                Sense::hover(),
                            );
                            let g = galley_single(
                                ui,
                                &format!("+{more} more"),
                                FontId::new(10.5, FontFamily::Proportional),
                                FAINT,
                                chips_rect.width(),
                            );
                            ui.painter().galley(
                                pos2(r.left() + 3.0, r.center().y - g.size().y / 2.0),
                                g,
                                FAINT,
                            );
                        }
                    },
                );
                if let Some(id) = drag_start {
                    self.start_drag(&id, day);
                }
                if let Some(d) = chip_clicked {
                    pending_select = Some(d);
                }
            }

            if cell_resp.clicked() {
                pending_select = Some(day);
            }
        }

        if let Some(d) = pending_select {
            self.anchor = d;
            self.editing = None;
        }
    }
}
