//! Overlays: date-picker popup, drag ghost / drop handling, toast, keyboard shortcuts.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{PickTarget, TrellisApp, now_time};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Key, Layout,
    Margin, RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};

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

    /// While dragging a task chip: highlight the target day + draw a ghost.
    pub fn handle_drag(&mut self, ctx: &egui::Context) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // Cancel the drag without rescheduling.
            self.drag = None;
            return;
        }
        let pointer = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .or_else(|| i.pointer.latest_pos())
        });
        let target = pointer.and_then(|p| {
            self.day_rects
                .iter()
                .find(|(_, r)| r.contains(p))
                .map(|(d, r)| (*d, *r))
        });

        if let Some((d, rect)) = target {
            if d != drag.from {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::unique("drag_overlay"),
                ));
                painter.rect_filled(rect, CornerRadius::same(12), alpha(ACCENT, 24));
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    Stroke::new(1.8, alpha(ACCENT, 220)),
                    StrokeKind::Inside,
                );
            }
        }

        if let Some(p) = pointer {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("drag_ghost"),
            ));
            let font = FontId::new(12.5, FontFamily::Proportional);
            let mut job = egui::text::LayoutJob::simple_singleline(
                drag.title.clone(),
                font,
                TEXT,
            );
            job.wrap.max_width = 240.0;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.overflow_character = Some('…');
            let g = ctx.fonts_mut(|f| f.layout_job(job));
            let w = g.size().x + 26.0;
            let h = 26.0;
            let r = egui::Rect::from_min_size(p + vec2(12.0, 14.0), vec2(w, h));
            painter.rect_filled(r, CornerRadius::same(7), mix(CARD, drag.color, 0.30));
            painter.rect_stroke(
                r,
                CornerRadius::same(7),
                Stroke::new(1.2, alpha(drag.color, 220)),
                StrokeKind::Inside,
            );
            painter.rect_filled(
                egui::Rect::from_min_size(r.min + vec2(4.0, 6.0), vec2(3.0, h - 12.0)),
                CornerRadius::same(2),
                drag.color,
            );
            painter.galley(
                pos2(r.left() + 13.0, r.center().y - g.size().y / 2.0),
                g,
                TEXT,
            );
        }

        if !ctx.input(|i| i.pointer.primary_down()) {
            if let Some((d, _)) = target {
                if d != drag.from {
                    if let Some(i) = self.db.task_index(&drag.task) {
                        if !self.db.tasks[i].is_repeating() {
                            self.db.tasks[i].start = Some(d);
                            self.anchor = d;
                            self.editing = None;
                            self.mark_dirty();
                        }
                    }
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
        if self.drag.is_some() {
            return; // dragging: Esc is handled by handle_drag
        }
        if ctx.memory(|m| m.focused()).is_some() {
            return; // typing somewhere
        }
        let overlay_open = self.date_pick.is_some() || self.preview_image.is_some();
        if overlay_open {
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
        if left {
            self.anchor -= Duration::days(1);
            self.editing = None;
        }
        if right {
            self.anchor += Duration::days(1);
            self.editing = None;
        }
        if up {
            self.anchor -= Duration::days(7);
            self.editing = None;
        }
        if down {
            self.anchor += Duration::days(7);
            self.editing = None;
        }
        if esc {
            if self.link_view.is_some() {
                self.link_view = None;
            } else if self.editing.is_some() {
                self.editing = None;
            } else if self.selected_project.is_some() {
                self.selected_project = None;
                self.confirm_delete = None;
            }
        }
    }
}
