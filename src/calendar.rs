//! Calendar views: Day timeline (in day_view.rs), scrollable vertical Week agenda,
//! and Month grid. Single-clicking a day selects it without moving the view;
//! double-clicking a day opens its full Day view. Tasks can be clicked, ticked,
//! dragged, or Ctrl+clicked to select several at once (then dragged to the trash together).

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::TrellisApp;
use crate::ViewMode;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin,
    Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};

/// Height of one day card in Week view (depends only on its task count + zoom).
fn week_day_height(
    tasks: &[Task],
    day: NaiveDate,
    chip_h: f32,
    gap_y: f32,
) -> f32 {
    let row_count = tasks.iter().filter(|t| t.appears_on(day)).count();
    (row_count as f32 * (chip_h + gap_y) + 16.0).max(58.0)
}

impl TrellisApp {
    /// Week view: scrollable day sections with tasks stacked vertically under each other.
    /// Continues in both directions (earlier and later weeks) so you can freely scroll up
    /// or down without being trapped in one week.
    pub fn calendar_week(&mut self, ui: &mut Ui, area: Rect) {
        let today = today();
        let ctx = ui.ctx().clone();
        let mut pending_select: Option<NaiveDate> = None;
        let mut pending_open_day: Option<NaiveDate> = None;
        let mut pending_popup: Option<(Id, Pos2)> = None;
        let mut pending_toggle: Option<(Id, NaiveDate)> = None;
        let mut pending_drag: Option<(Id, NaiveDate)> = None;
        let mut pending_select_task: Option<Id> = None;

        // Fixed virtual range: anchored to today's week so clicking a day never shifts
        // the content under the pointer. The range extends to include the anchor too.
        const WEEKS_BEFORE: i64 = 104;
        const WEEKS_AFTER: i64 = 104;
        const DAY_GAP: f32 = 10.0;
        const WEEK_GAP: f32 = 18.0;

        let today_ws = week_start(today);
        let anchor_ws = week_start(self.anchor);
        let default_first_ws = today_ws - Duration::days(7 * WEEKS_BEFORE);
        let first_ws = if anchor_ws < default_first_ws {
            anchor_ws - Duration::days(7 * WEEKS_BEFORE)
        } else {
            default_first_ws
        };
        let last_ws = today_ws.max(anchor_ws) + Duration::days(7 * WEEKS_AFTER);
        let week_count = ((last_ws - first_ws).num_days() / 7) as i64 + 1;

        let chip_h = (22.0 * self.calendar_zoom).clamp(16.0, 44.0);
        let gap_y = (3.0 * self.calendar_zoom).clamp(2.0, 6.0);

        // Find the selected day's top offset so we can jump there only when requested
        // (Today / arrows / changing week), never on an ordinary day click.
        let mut anchor_y = 0.0_f32;
        {
            let mut y = 0.0_f32;
            for wi in 0..week_count {
                if wi > 0 {
                    y += WEEK_GAP;
                }
                let week_base = first_ws + Duration::days(wi * 7);
                for d in 0..7 {
                    let day = week_base + Duration::days(d);
                    if day == self.anchor {
                        anchor_y = y;
                    }
                    y += week_day_height(&self.db.tasks, day, chip_h, gap_y) + DAY_GAP;
                }
            }
        }

        let mut scroll = ScrollArea::vertical()
            .id_salt("week_scroll")
            .max_height(area.height().max(80.0))
            .auto_shrink([false, false])
            .content_margin(egui::Margin::same(0));
        if self.week_scroll_anchor {
            scroll = scroll.vertical_scroll_offset(anchor_y.max(0.0));
        }

        scroll.show_viewport(ui, |ui, viewport| {
            let width = ui.available_width().max(200.0);

            // Total content height (all weeks laid out; only visible days are painted).
            let mut total_h = 0.0_f32;
            for wi in 0..week_count {
                if wi > 0 {
                    total_h += WEEK_GAP;
                }
                let week_base = first_ws + Duration::days(wi * 7);
                for d in 0..7 {
                    total_h +=
                        week_day_height(&self.db.tasks, week_base + Duration::days(d), chip_h, gap_y)
                            + DAY_GAP;
                }
            }
            let (_id, content_rect) = ui.allocate_space(vec2(width, total_h.max(1.0)));
            let origin = content_rect.min;
            let parent_clip = ui.clip_rect();
            let vis_min = viewport.min.y - 64.0;
            let vis_max = viewport.max.y + 64.0;
            let select_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);

            let mut y = 0.0_f32;
            for wi in 0..week_count {
                if wi > 0 {
                    y += WEEK_GAP;
                }
                let week_base = first_ws + Duration::days(wi * 7);

                for d in 0..7_i64 {
                    let day = week_base + Duration::days(d);
                    let section_h = week_day_height(&self.db.tasks, day, chip_h, gap_y);
                    let day_top = y;
                    y += section_h + DAY_GAP;
                    if day_top >= vis_max || day_top + section_h <= vis_min {
                        continue;
                    }

                    let rect =
                        Rect::from_min_size(origin + vec2(0.0, day_top), vec2(width, section_h));
                    let visible_rect = rect.intersect(parent_clip);
                    if visible_rect.is_positive() {
                        self.day_rects.push((day, visible_rect));
                    }

                    let cell_id = ui.scope_id().with(("week_cell", day));
                    let cell_resp = ui.interact(rect, cell_id, Sense::click());
                    let is_today = day == today;
                    let selected = day == self.anchor;
                    let hover = ctx.animate_bool_with_time(
                        cell_resp.id.with("h"),
                        cell_resp.hovered() && self.drag.is_none(),
                        0.12,
                    );

                    // Alternate subtle day backgrounds so adjacent days read as separate
                    // cards (parity is global so Sunday/Monday differ across week breaks).
                    let alt = (day.num_days_from_ce() & 1) == 0;
                    let mut base = if alt {
                        mix(PANEL, CARD, 0.62)
                    } else {
                        mix(PANEL, BG, 0.30)
                    };
                    if is_today {
                        base = mix(base, RED, 0.14);
                    } else if selected {
                        base = mix(base, ACCENT, 0.13);
                    }
                    let fill = mix(base, CARD, hover * 0.72);
                    let radius = CornerRadius::same(12);
                    ui.painter().rect_filled(rect, radius, fill);
                    let border = if is_today {
                        Stroke::new(1.6, alpha(RED, 190))
                    } else if selected {
                        Stroke::new(1.5, alpha(ACCENT, 175))
                    } else {
                        Stroke::new(1.0, alpha(BORDER, 170))
                    };
                    ui.painter()
                        .rect_stroke(rect, radius, border, StrokeKind::Inside);

                    // Date block on the left.
                    let wd = day.format("%a").to_string().to_uppercase();
                    let wd_color = if is_today { RED } else { FAINT };
                    text_at(
                        ui,
                        &wd,
                        pos2(rect.left() + 14.0, rect.top() + 10.0),
                        10.5,
                        wd_color,
                        60.0,
                    );
                    let day_color = if is_today {
                        mix(TEXT, RED, 0.30)
                    } else if selected {
                        TEXT
                    } else {
                        MUTED
                    };
                    text_at(
                        ui,
                        &day.day().to_string(),
                        pos2(rect.left() + 14.0, rect.top() + 23.0),
                        21.0,
                        day_color,
                        60.0,
                    );
                    let date_w = 74.0;
                    ui.painter().vline(
                        rect.left() + date_w + 6.0,
                        (rect.top() + 10.0)..=(rect.bottom() - 10.0),
                        Stroke::new(
                            1.0,
                            if is_today {
                                alpha(RED, 125)
                            } else {
                                alpha(BORDER, 200)
                            },
                        ),
                    );

                    let chips_rect = Rect::from_min_max(
                        pos2(rect.left() + date_w + 16.0, rect.top() + 8.0),
                        pos2(rect.right() - 8.0, rect.bottom() - 8.0),
                    );
                    let rows = self.rows_for_day(day);
                    let mut chip_used = false;
                    if rows.is_empty() {
                        if is_today {
                            let g = galley_single(
                                ui,
                                "Nothing planned - drag a task or note here",
                                FontId::new(12.0, FontFamily::Proportional),
                                FAINT,
                                chips_rect.width(),
                            );
                            ui.painter().galley(
                                pos2(
                                    chips_rect.left(),
                                    chips_rect.center().y - g.size().y / 2.0,
                                ),
                                g,
                                FAINT,
                            );
                        }
                    } else {
                        let mut drag_start: Option<Id> = None;
                        let mut chip_click: Option<(Id, Rect)> = None;
                        let mut chip_toggled: Option<Id> = None;
                        let mut chip_select: Option<Id> = None;
                        ui.scope_builder(
                            UiBuilder::new()
                                .max_rect(chips_rect)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                ui.set_clip_rect(
                                    parent_clip.intersect(visible_rect).intersect(chips_rect),
                                );
                                ui.spacing_mut().item_spacing = vec2(0.0, gap_y);
                                for row in &rows {
                                    let mut info = Self::chip_info_for(row, today, true);
                                    info.selected = self.selected_tasks.contains(&row.id);
                                    let cr = chip(
                                        ui,
                                        &info,
                                        Some(chips_rect.width()),
                                        chips_rect.width(),
                                        chip_h,
                                    );
                                    if visible_rect.is_positive() {
                                        self.week_chip_rects.push((
                                            day,
                                            row.id.clone(),
                                            cr.response.rect,
                                        ));
                                    }
                                    if cr.response.clicked() && select_mod {
                                        chip_select = Some(row.id.clone());
                                    } else if cr.toggled {
                                        chip_toggled = Some(row.id.clone());
                                    } else if cr.response.clicked() {
                                        chip_click = Some((row.id.clone(), cr.response.rect));
                                    }
                                    if cr.response.drag_started() {
                                        drag_start = Some(row.id.clone());
                                    }
                                }
                            },
                        );
                        if let Some(id) = chip_select {
                            pending_select_task = Some(id);
                            chip_used = true;
                        } else if let Some(id) = chip_toggled {
                            pending_toggle = Some((id, day));
                            chip_used = true;
                        } else if let Some((id, crect)) = chip_click {
                            pending_popup =
                                Some((id, crect.left_bottom() + vec2(0.0, 6.0)));
                            chip_used = true;
                        }
                        if let Some(id) = drag_start {
                            pending_drag = Some((id, day));
                        }
                    }

                    if !chip_used {
                        if cell_resp.double_clicked() {
                            pending_open_day = Some(day);
                        } else if cell_resp.clicked() {
                            pending_select = Some(day);
                        }
                    }
                }
            }
        });

        if self.week_scroll_anchor {
            self.week_scroll_anchor = false;
        }

        if let Some((id, day)) = pending_toggle {
            self.toggle_task(&id, day);
        }
        if let Some((id, from)) = pending_drag {
            self.start_drag(&id, Some(from));
        }
        if let Some(id) = pending_select_task {
            self.toggle_task_selection(&id);
        }
        if let Some(d) = pending_open_day {
            self.anchor = d;
            self.view = ViewMode::Day;
            self.task_popup = None;
            self.selected_tasks.clear();
        } else if let Some(d) = pending_select {
            self.anchor = d;
            self.selected_tasks.clear();
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }
    }

    /// Month view: classic 7-column grid with vertically stacked chips.
    pub fn calendar_month(&mut self, ui: &mut Ui, area: Rect) {
        let today = today();
        let anchor = self.anchor;
        let ctx = ui.ctx().clone();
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
        let cell_h =
            ((area.height() - header_h - gap * (weeks as f32 - 1.0)) / weeks as f32)
                .max(30.0);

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
                pos2(
                    x + (cell_w - g.size().x) / 2.0,
                    area.top() + (header_h - g.size().y) / 2.0,
                ),
                g,
                FAINT,
            );
        }

        let grid_top = area.top() + header_h;
        let mut pending_select: Option<NaiveDate> = None;
        let mut pending_open_day: Option<NaiveDate> = None;
        let mut pending_popup: Option<(Id, Pos2)> = None;
        let mut pending_toggle: Option<(Id, NaiveDate)> = None;
        let mut pending_drag: Option<(Id, NaiveDate)> = None;
        let mut pending_select_task: Option<Id> = None;
        let select_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);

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

            let cell_resp = ui.interact(
                cell,
                ui.scope_id().with(("mo_cell", day)),
                Sense::click(),
            );
            let hover = ctx.animate_bool_with_time(
                cell_resp.id.with("h"),
                cell_resp.hovered() && self.drag.is_none(),
                0.12,
            );

            let mut base = if in_month {
                PANEL
            } else {
                mix(PANEL, BG, 0.55)
            };
            if is_today {
                base = mix(base, RED, 0.14);
            } else if selected {
                base = mix(base, ACCENT, 0.13);
            }
            let fill = mix(base, CARD, hover * 0.8);
            let radius = CornerRadius::same(10);
            ui.painter().rect_filled(cell, radius, fill);
            if is_today {
                ui.painter().rect_stroke(
                    cell,
                    radius,
                    Stroke::new(1.4, alpha(RED, 155)),
                    StrokeKind::Inside,
                );
            } else if selected {
                ui.painter().rect_stroke(
                    cell,
                    radius,
                    Stroke::new(1.4, alpha(ACCENT, 190)),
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
                ui.painter().circle_filled(center, 10.0, RED);
            }
            let g = galley_single(
                ui,
                &day.day().to_string(),
                FontId::new(12.5, FontFamily::Proportional),
                num_color,
                30.0,
            );
            ui.painter().galley(
                pos2(
                    center.x - g.size().x / 2.0,
                    center.y - g.size().y / 2.0,
                ),
                g,
                num_color,
            );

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
            let chip_h = (19.0 * self.calendar_zoom).clamp(14.0, 34.0);
            let chip_gap = (3.0 * self.calendar_zoom).clamp(2.0, 5.0);
            let max_chips = (((chips_rect.height() + chip_gap) / (chip_h + chip_gap))
                .floor())
            .max(0.0) as usize;

            let mut chip_used = false;
            if max_chips > 0 && !rows.is_empty() {
                let show_n = if rows.len() > max_chips {
                    (max_chips - 1).max(1)
                } else {
                    rows.len()
                };
                let more = rows.len() - show_n.min(rows.len());
                let mut drag_start: Option<Id> = None;
                let mut chip_click: Option<(Id, Rect)> = None;
                let mut chip_toggled: Option<Id> = None;
                let mut chip_select: Option<Id> = None;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(chips_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(cell.intersect(chips_rect));
                        ui.spacing_mut().item_spacing = vec2(0.0, chip_gap);
                        for row in rows.iter().take(show_n) {
                            let mut info = Self::chip_info_for(row, today, false);
                            info.selected = self.selected_tasks.contains(&row.id);
                            let cr = chip(
                                ui,
                                &info,
                                Some(chips_rect.width()),
                                chips_rect.width(),
                                chip_h,
                            );
                            if cr.response.clicked() && select_mod {
                                chip_select = Some(row.id.clone());
                            } else if cr.toggled {
                                chip_toggled = Some(row.id.clone());
                            } else if cr.response.clicked() {
                                chip_click = Some((row.id.clone(), cr.response.rect));
                            }
                            if cr.response.drag_started() {
                                drag_start = Some(row.id.clone());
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
                if let Some(id) = chip_select {
                    pending_select_task = Some(id);
                    chip_used = true;
                } else if let Some(id) = chip_toggled {
                    pending_toggle = Some((id, day));
                    chip_used = true;
                } else if let Some((id, crect)) = chip_click {
                    pending_popup = Some((id, crect.left_bottom() + vec2(0.0, 6.0)));
                    chip_used = true;
                }
                if let Some(id) = drag_start {
                    pending_drag = Some((id, day));
                }
            }

            if !chip_used {
                if cell_resp.double_clicked() {
                    pending_open_day = Some(day);
                } else if cell_resp.clicked() {
                    pending_select = Some(day);
                }
            }
        }

        if let Some((id, day)) = pending_toggle {
            self.toggle_task(&id, day);
        }
        if let Some((id, from)) = pending_drag {
            self.start_drag(&id, Some(from));
        }
        if let Some(id) = pending_select_task {
            self.toggle_task_selection(&id);
        }
        if let Some(d) = pending_open_day {
            self.anchor = d;
            self.view = ViewMode::Day;
            self.task_popup = None;
            self.selected_tasks.clear();
        } else if let Some(d) = pending_select {
            self.anchor = d;
            self.selected_tasks.clear();
        }
        if let Some((id, pos)) = pending_popup {
            self.open_task_popup(&id, pos, &ctx);
        }
    }

    /// Small transient zoom HUD: appears while zooming, then fades away.
    pub fn calendar_zoom_hud(&mut self, ctx: &egui::Context, area: Rect) {
        let now = crate::now_time(ctx);
        let visible_target = now < self.zoom_hud_until;
        let t = ctx.animate_bool_with_time(
            egui::Id::unique("calendar_zoom_hud_vis"),
            visible_target,
            0.18,
        );
        if visible_target || t > 0.01 {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if t <= 0.01 || area.width() < 150.0 || area.height() < 130.0 {
            return;
        }
        let mut zoom = self.calendar_zoom;
        let mut changed = false;
        let pos = pos2(area.right() - 88.0, area.top() + 46.0);
        egui::Area::new(egui::Id::unique("calendar_zoom_hud"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_opacity(t);
                Frame::NONE
                    .fill(mix(CARD, Color32::BLACK, 0.10))
                    .corner_radius(11)
                    .inner_margin(Margin::symmetric(7, 7))
                    .stroke(Stroke::new(1.0, BORDER_HI))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 5],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_black_alpha(85),
                    })
                    .show(ui, |ui| {
                        ui.set_width(68.0);
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                            ui.label(RichText::new("ZOOM").size(9.0).strong().color(FAINT));
                            if text_button(ui, "+", MUTED, 16.0)
                                .on_hover_text("Zoom in (Ctrl+scroll)")
                                .clicked()
                            {
                                let mut next = (zoom * 1.15).min(2.0);
                                if (next - 1.0).abs() < 0.035 {
                                    next = 1.0;
                                }
                                zoom = next;
                                changed = true;
                            }
                            let pct = (zoom * 100.0).round() as i32;
                            let c = if (zoom - 1.0).abs() < 0.005 { MUTED } else { ACCENT };
                            ui.label(
                                RichText::new(format!("{pct}%"))
                                    .size(16.0)
                                    .strong()
                                    .color(c),
                            );
                            if text_button(ui, "-", MUTED, 16.0)
                                .on_hover_text("Zoom out (Ctrl+scroll)")
                                .clicked()
                            {
                                let mut next = (zoom / 1.15).max(0.6);
                                if (next - 1.0).abs() < 0.035 {
                                    next = 1.0;
                                }
                                zoom = next;
                                changed = true;
                            }
                            ui.add_space(3.0);
                            if soft_button(ui, "Reset 100%", if zoom != 1.0 { TEXT } else { FAINT })
                                .on_hover_text("Back to default zoom (Ctrl+0)")
                                .clicked()
                            {
                                zoom = 1.0;
                                changed = true;
                            }
                            ui.label(
                                RichText::new("Ctrl+0 resets")
                                    .size(8.5)
                                    .color(FAINT),
                            );
                        });
                    });
            });
        if changed {
            self.calendar_zoom = zoom;
            self.zoom_hud_until = now + 1.0;
            ctx.request_repaint();
        }
    }

}
