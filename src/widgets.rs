//! Small hand-drawn widgets so the app has one consistent look.

use crate::theme::*;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Galley, Painter, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::sync::Arc;

pub fn galley_single(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, Color32::WHITE))
        .size()
        .x
}

/// Paint a single line of text at `pos` without allocating layout space.
pub fn text_at(ui: &Ui, text: &str, pos: Pos2, size: f32, color: Color32, max_w: f32) {
    let g = galley_single(ui, text, FontId::new(size, FontFamily::Proportional), color, max_w);
    ui.painter().galley(pos, g, color);
}

/// Allocate a fixed-width single-line text cell (ellipsized if too long).
/// Used for aligned checklist rows; clickable so clicking a task title can expand it.
pub fn text_trunc(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_w: f32,
    strike: bool,
) -> Response {
    let font = FontId::new(size, FontFamily::Proportional);
    let (rect, resp) = ui.allocate_exact_size(vec2(max_w.max(1.0), size + 7.0), Sense::click());
    let g = galley_single(ui, text, font, color, max_w);
    let pos = pos2(rect.left(), rect.center().y - g.size().y / 2.0);
    let text_w = g.size().x;
    ui.painter().galley(pos, g, color);
    if strike {
        ui.painter().line_segment(
            [
                pos2(pos.x, rect.center().y),
                pos2(pos.x + text_w, rect.center().y),
            ],
            Stroke::new(1.0, alpha(color, 170)),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Same as `text_trunc`, but draggable (used for task rows in the day checklist).
pub fn text_trunc_drag(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_w: f32,
    strike: bool,
) -> Response {
    let font = FontId::new(size, FontFamily::Proportional);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(max_w.max(1.0), size + 7.0),
        Sense::click_and_drag(),
    );
    let g = galley_single(ui, text, font, color, max_w);
    let pos = pos2(rect.left(), rect.center().y - g.size().y / 2.0);
    let text_w = g.size().x;
    ui.painter().galley(pos, g, color);
    if strike {
        ui.painter().line_segment(
            [
                pos2(pos.x, rect.center().y),
                pos2(pos.x + text_w, rect.center().y),
            ],
            Stroke::new(1.0, alpha(color, 170)),
        );
    }
    if resp.dragged() || resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
    resp
}

// ---------------------------------------------------------------------------
// Generic buttons
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn painted_button(
    ui: &mut Ui,
    label: &str,
    font: FontId,
    text_color: Color32,
    fill: Color32,
    hover_fill: Color32,
    stroke: Option<Stroke>,
    pad_x: f32,
    height: f32,
    radius: u8,
) -> Response {
    let tw = text_width(ui, label, font.clone());
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + pad_x * 2.0, height), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let f = mix(fill, hover_fill, h);
    if f.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(radius), f);
    }
    if let Some(s) = stroke {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(radius), s, StrokeKind::Inside);
    }
    let g = galley_single(ui, label, font, text_color, tw + 1.0);
    ui.painter().galley(
        pos2(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        text_color,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Text button with a subtle hover background.
pub fn text_button(ui: &mut Ui, label: &str, color: Color32, size: f32) -> Response {
    painted_button(
        ui,
        label,
        FontId::new(size, FontFamily::Proportional),
        color,
        Color32::TRANSPARENT,
        CARD_HI,
        None,
        9.0,
        24.0,
        6,
    )
}

/// Filled accent button for primary actions.
pub fn accent_button(ui: &mut Ui, label: &str) -> Response {
    painted_button(
        ui,
        label,
        FontId::new(13.0, FontFamily::Proportional),
        Color32::from_rgb(0x0f, 0x13, 0x1c),
        ACCENT,
        mix(ACCENT, Color32::WHITE, 0.18),
        None,
        12.0,
        28.0,
        8,
    )
}

/// Soft button (outlined card look).
pub fn soft_button(ui: &mut Ui, label: &str, color: Color32) -> Response {
    painted_button(
        ui,
        label,
        FontId::new(12.5, FontFamily::Proportional),
        color,
        CARD,
        CARD_HI,
        Some(Stroke::new(1.0, BORDER)),
        10.0,
        26.0,
        7,
    )
}

/// Segmented-control button (Week / Month).
pub fn seg_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    painted_button(
        ui,
        label,
        FontId::new(13.0, FontFamily::Proportional),
        if selected { TEXT } else { MUTED },
        if selected { CARD_HI } else { Color32::TRANSPARENT },
        if selected { CARD_HI } else { CARD },
        None,
        14.0,
        28.0,
        7,
    )
}

/// Small tag / pill; clickable when `clickable`.
pub fn tag(ui: &mut Ui, text: &str, color: Color32, clickable: bool) -> Response {
    let font = FontId::new(11.0, FontFamily::Proportional);
    let tw = text_width(ui, text, font.clone());
    let (rect, resp) = ui.allocate_exact_size(
        vec2(tw + 12.0, 18.0),
        if clickable { Sense::click() } else { Sense::hover() },
    );
    let hover = if clickable {
        ui.ctx()
            .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1)
    } else {
        0.0
    };
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(5),
        alpha(color, (26.0 + 34.0 * hover) as u8),
    );
    let g = galley_single(ui, text, font, color, tw + 1.0);
    ui.painter().galley(
        pos2(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        color,
    );
    if clickable && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Animated round checkbox.
pub fn check_box(ui: &mut Ui, done: bool, color: Color32, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let t = ctx.animate_bool_with_time(resp.id.with("d"), done, 0.16);
    let r = rect.shrink(1.0);
    let radius = CornerRadius::same((size * 0.3).round() as u8);
    let bg = mix(mix(CARD, CARD_HI, hover), color, t);
    ui.painter().rect_filled(r, radius, bg);
    if t < 0.99 {
        let border = mix(BORDER_HI, color, hover * 0.5 + t * 0.5);
        ui.painter()
            .rect_stroke(r, radius, Stroke::new(1.2, border), StrokeKind::Inside);
    }
    if t > 0.02 {
        let c = r.center();
        let s = Stroke::new(1.8, alpha(Color32::from_rgb(0x10, 0x14, 0x1c), (255.0 * t) as u8));
        ui.painter().line_segment(
            [
                pos2(c.x - size * 0.21, c.y + size * 0.02),
                pos2(c.x - size * 0.05, c.y + size * 0.17),
            ],
            s,
        );
        ui.painter().line_segment(
            [
                pos2(c.x - size * 0.05, c.y + size * 0.17),
                pos2(c.x + size * 0.22, c.y - size * 0.16),
            ],
            s,
        );
    }
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Small animated chevron for expandable rows. Rotates from ">" to "v".
pub fn disclosure(ui: &mut Ui, expanded: bool, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let t = ctx.animate_bool_with_time(resp.id.with("e"), expanded, 0.16);
    if hover > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            mix(Color32::TRANSPARENT, CARD_HI, hover),
        );
    }
    let c = rect.center();
    let ang = t * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = ang.sin_cos();
    let pts = [(-1.7_f32, -3.2_f32), (1.8, 0.0), (-1.7, 3.2)];
    let rot = |p: (f32, f32)| pos2(c.x + p.0 * cos - p.1 * sin, c.y + p.0 * sin + p.1 * cos);
    let stroke = Stroke::new(1.6, mix(color, TEXT, hover));
    ui.painter().line_segment([rot(pts[0]), rot(pts[1])], stroke);
    ui.painter().line_segment([rot(pts[1]), rot(pts[2])], stroke);
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Six-dot drag grip used on cards that can be dragged somewhere.
pub fn drag_grip(ui: &mut Ui) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::drag());
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered() || resp.dragged(), 0.1);
    if hover > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            mix(Color32::TRANSPARENT, CARD_HI, hover),
        );
    }
    let c = rect.center();
    let col = mix(FAINT, TEXT, hover * 0.7);
    for dx in [-2.6_f32, 2.6] {
        for dy in [-4.0_f32, 0.0, 4.0] {
            ui.painter().circle_filled(pos2(c.x + dx, c.y + dy), 1.15, col);
        }
    }
    if resp.dragged() || resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::Default);
    }
    resp
}

/// Maximize / restore icon button for the project notes panel.
pub fn focus_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    if hover > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            mix(Color32::TRANSPARENT, CARD_HI, hover),
        );
    }
    let c = rect.center();
    let col = if active {
        ACCENT
    } else {
        mix(MUTED, TEXT, hover)
    };
    let d = if active { 4.0 } else { 4.8 };
    let arm = 3.4;
    for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let p = pos2(c.x + sx * d, c.y + sy * d);
        let stroke = Stroke::new(1.4, col);
        ui.painter()
            .line_segment([p, pos2(p.x - sx * arm, p.y)], stroke);
        ui.painter()
            .line_segment([p, pos2(p.x, p.y - sy * arm)], stroke);
    }
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Hand-drawn trash can icon used by the drag-to-delete drop zone.
pub fn paint_trash_can(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 20.0;
    let p = center;
    let st = Stroke::new(1.6, color);
    // Lid + handle.
    painter.line_segment(
        [p + vec2(-7.0 * s, -5.0 * s), p + vec2(7.0 * s, -5.0 * s)],
        st,
    );
    painter.line_segment(
        [p + vec2(-2.5 * s, -5.0 * s), p + vec2(-2.5 * s, -8.0 * s)],
        st,
    );
    painter.line_segment(
        [p + vec2(2.5 * s, -5.0 * s), p + vec2(2.5 * s, -8.0 * s)],
        st,
    );
    painter.line_segment(
        [p + vec2(-2.5 * s, -8.0 * s), p + vec2(2.5 * s, -8.0 * s)],
        st,
    );
    // Body.
    painter.line_segment(
        [p + vec2(-4.6 * s, -2.5 * s), p + vec2(-3.8 * s, 8.0 * s)],
        st,
    );
    painter.line_segment(
        [p + vec2(4.6 * s, -2.5 * s), p + vec2(3.8 * s, 8.0 * s)],
        st,
    );
    painter.line_segment(
        [p + vec2(-3.8 * s, 8.0 * s), p + vec2(3.8 * s, 8.0 * s)],
        st,
    );
    // Inner ribs.
    let rib = Stroke::new(1.3, color);
    painter.line_segment(
        [p + vec2(-1.5 * s, 0.0), p + vec2(-1.2 * s, 5.2 * s)],
        rib,
    );
    painter.line_segment(
        [p + vec2(1.5 * s, 0.0), p + vec2(1.2 * s, 5.2 * s)],
        rib,
    );
}

/// Rounded progress bar. `ratio` is clamped to 0..=1.
pub fn progress_bar(ui: &mut Ui, width: f32, height: f32, ratio: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let r = CornerRadius::same((height / 2.0).round().max(1.0) as u8);
    ui.painter()
        .rect_filled(rect, r, mix(CARD, Color32::BLACK, 0.28));
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.0 {
        let w = (width * ratio).max(height);
        let fill = Rect::from_min_size(rect.min, vec2(w, height));
        ui.painter().rect_filled(fill, r, color);
    }
}

/// Highlight behind a checklist/project task row that is Ctrl+clicked.
pub fn selection_outline(ui: &Ui, rect: egui::Rect) {
    let r = rect.expand2(vec2(4.0, 1.0));
    ui.painter()
        .rect_filled(r, CornerRadius::same(6), alpha(ACCENT, 20));
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(6),
        Stroke::new(1.0, alpha(ACCENT, 150)),
        StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// Task chip (used in month cells and week rows)
// ---------------------------------------------------------------------------

pub struct ChipInfo {
    pub title: String,
    pub color: Color32,
    pub done: bool,
    /// Small right-aligned text, e.g. "due Fri".
    pub tag: Option<(String, Color32)>,
    pub draggable: bool,
    /// Part of the current Ctrl+click multi-selection.
    pub selected: bool,
}

/// Width a chip needs to show its checkbox, full title and tag (before clamping).
pub fn chip_natural_w(ui: &Ui, info: &ChipInfo) -> f32 {
    let font = FontId::new(12.5, FontFamily::Proportional);
    let tag_font = FontId::new(11.0, FontFamily::Proportional);
    let tag_w = info
        .tag
        .as_ref()
        .map(|(t, _)| text_width(ui, t, tag_font) + 8.0)
        .unwrap_or(0.0);
    // 6px left padding + 11px checkbox + 4px gap + title + tag + 8px right padding.
    6.0 + 11.0 + 4.0 + text_width(ui, &info.title, font) + tag_w + 8.0
}

pub struct ChipResult {
    pub response: Response,
    /// True when the click landed on the little checkbox (mark done directly).
    pub toggled: bool,
}

/// Draws a task chip with a clickable completion checkbox. Clicking the title
/// returns `toggled = false` (select / open); clicking the box returns `toggled = true`.
/// `fixed_w` forces the width (month cells); otherwise the chip sizes to its text.
pub fn chip(
    ui: &mut Ui,
    info: &ChipInfo,
    fixed_w: Option<f32>,
    max_w: f32,
    height: f32,
) -> ChipResult {
    let font = FontId::new(12.5, FontFamily::Proportional);
    let tag_font = FontId::new(11.0, FontFamily::Proportional);
    let tag_w = info
        .tag
        .as_ref()
        .map(|(t, _)| text_width(ui, t, tag_font.clone()) + 8.0)
        .unwrap_or(0.0);
    let natural = chip_natural_w(ui, info);
    let w = match fixed_w {
        Some(w) => w,
        None => natural.min(max_w).max(54.0),
    };
    let sense = if info.draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(1.0), height), sense);
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered() || resp.dragged(), 0.12);
    let color = info.color;

    let base = if info.done {
        mix(CARD, color, 0.05)
    } else {
        mix(CARD, color, 0.17)
    };
    let mut fill = mix(base, mix(CARD, color, 0.33), hover);
    if info.selected {
        fill = mix(fill, ACCENT, 0.22);
    }
    let radius = CornerRadius::same(6);
    ui.painter().rect_filled(rect, radius, fill);
    if info.selected {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.8, alpha(ACCENT, 240)),
            StrokeKind::Inside,
        );
    } else if resp.hovered() || resp.dragged() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, alpha(color, if resp.dragged() { 200 } else { 130 })),
            StrokeKind::Inside,
        );
    }
    // Accent bar on the left (project colour).
    let bar = Rect::from_min_size(
        rect.min + vec2(3.0, height * 0.22),
        vec2(3.0, height * 0.56),
    );
    ui.painter().rect_filled(
        bar,
        CornerRadius::same(2),
        if info.done { alpha(color, 110) } else { color },
    );

    // Completion checkbox, always visible so tasks can be ticked straight from the calendar.
    let cb = Rect::from_center_size(
        pos2(rect.left() + 11.5, rect.center().y),
        vec2(11.0, 11.0),
    );
    let cb_r = CornerRadius::same(3);
    if info.done {
        ui.painter().rect_filled(cb, cb_r, alpha(color, 235));
        let c = cb.center();
        let s = Stroke::new(1.5, Color32::from_rgb(0x10, 0x14, 0x1c));
        ui.painter()
            .line_segment([pos2(c.x - 2.8, c.y), pos2(c.x - 0.7, c.y + 2.2)], s);
        ui.painter()
            .line_segment([pos2(c.x - 0.7, c.y + 2.2), pos2(c.x + 3.1, c.y - 2.4)], s);
    } else {
        ui.painter().rect_filled(
            cb,
            cb_r,
            mix(INPUT, alpha(color, 70), hover * 0.8 + 0.12),
        );
        ui.painter().rect_stroke(
            cb,
            cb_r,
            Stroke::new(1.2, alpha(color, 120 + (110.0 * hover) as u8)),
            StrokeKind::Inside,
        );
    }

    let text_left = rect.left() + 6.0 + 11.0 + 4.0;
    let tag_space = if info.tag.is_some() { tag_w } else { 0.0 };
    let text_max = (rect.right() - 7.0 - tag_space - text_left).max(4.0);
    let text_color = if info.done { FAINT } else { TEXT };

    if let Some((tag_text, tag_color)) = &info.tag {
        let c = if info.done { FAINT } else { *tag_color };
        let tg = galley_single(ui, tag_text, tag_font, c, tag_w.max(10.0));
        let pos = pos2(
            rect.right() - 7.0 - tg.size().x,
            rect.center().y - tg.size().y / 2.0,
        );
        ui.painter().galley(pos, tg, c);
    }

    let g = galley_single(ui, &info.title, font, text_color, text_max);
    let pos = pos2(text_left, rect.center().y - g.size().y / 2.0);
    let title_w = g.size().x;
    ui.painter().galley(pos, g, text_color);
    if info.done {
        ui.painter().line_segment(
            [
                pos2(text_left, rect.center().y),
                pos2(text_left + title_w, rect.center().y),
            ],
            Stroke::new(1.0, alpha(text_color, 170)),
        );
    }

    let pointer = resp.interact_pointer_pos();
    let in_check = pointer.map_or(false, |p| p.x <= rect.left() + 21.0 && rect.contains(p));
    let toggled = resp.clicked() && in_check;

    if resp.hovered() {
        ctx.set_cursor_icon(if info.draggable && resp.dragged() {
            CursorIcon::Default
        } else {
            CursorIcon::PointingHand
        });
    }
    ChipResult {
        response: resp,
        toggled,
    }
}
