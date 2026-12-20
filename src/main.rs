//! Trellis — a calm, local planner: projects + calendar + notes.
//!
//! Everything is stored in a single data folder (db.json + images/<project>/),
//! by default `%APPDATA%/Trellis` on Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calendar;
mod day;
mod day_view;
mod model;
mod notes;
mod overlay;
mod sidebar;
mod theme;
mod widgets;

use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, RichText, Sense,
    Stroke, Ui, UiBuilder, pos2, vec2,
};
use model::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration as StdDuration, Instant};
use theme::*;
use widgets::*;

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Day,
    Week,
    Month,
}

#[derive(Clone)]
pub struct DragState {
    pub task: Id,
    pub from: Option<NaiveDate>,
    pub title: String,
    pub color: Color32,
    /// All tasks being dragged together (the primary task plus any Ctrl+click selection).
    pub group: Vec<Id>,
}

/// Dragging a note onto the calendar turns it into a task.
#[derive(Clone)]
pub struct NoteDrag {
    pub note: Id,
    pub title: String,
    pub color: Color32,
}

/// Dragging a project onto another category / project in the sidebar.
#[derive(Clone)]
pub struct ProjectDrag {
    pub project: Id,
    pub name: String,
    pub color: Color32,
    pub from: Id,
}

/// Dragging a category header to reorder it in the sidebar.
#[derive(Clone)]
pub struct CategoryDrag {
    pub category: Id,
    pub name: String,
    pub color: Color32,
}

/// Floating task details popup (opened by clicking a task).
#[derive(Clone)]
pub struct TaskPopup {
    pub task: Id,
    pub pos: Pos2,
    pub opened: f64,
}

/// Drag-selecting an empty area of the Day timeline to create a task in that slot.
#[derive(Clone)]
pub struct SlotSelect {
    pub day: NaiveDate,
    pub anchor_min: u16,
    pub current_min: u16,
}

/// Small composer opened after drag-selecting a slot on the Day timeline.
#[derive(Clone)]
pub struct NewSlotPopup {
    pub day: NaiveDate,
    pub start_min: u16,
    pub end_min: u16,
    pub title: String,
    pub project: Option<Id>,
    pub pos: Pos2,
    pub opened: f64,
    pub focus_title: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeDragMode {
    Move,
    Resize,
}

/// Dragging a task block (or unscheduled chip) inside the day timeline.
#[derive(Clone)]
pub struct TimeDrag {
    pub task: Id,
    pub mode: TimeDragMode,
    pub grab_offset_min: f32,
    pub orig_time: Option<u16>,
    pub orig_len: u16,
    /// Alt-drag made a duplicate up front; this is its id (and the original stays put).
    pub is_copy: bool,
}

/// Screen geometry of the day timeline, used for drag-drop time snapping.
#[derive(Clone, Copy)]
pub struct DayTimeline {
    pub grid_rect: egui::Rect,
    pub clip_rect: egui::Rect,
    pub grid_top: f32,
    pub px_per_min: f32,
}

#[derive(Clone)]
pub enum PickTarget {
    NewTaskDeadline,
    CaptureDate,
    TaskDeadline(Id),
    TaskStart(Id),
}

#[derive(Clone)]
pub struct DatePick {
    pub target: PickTarget,
    pub month: NaiveDate,
    pub pos: Pos2,
    pub opened: f64,
}

/// Flattened task info, used to paint rows / chips without holding borrows.
#[derive(Clone)]
pub struct RowData {
    pub id: Id,
    pub title: String,
    pub color: Color32,
    pub project_name: String,
    pub done: bool,
    pub repeating: bool,
    pub repeat_label: String,
    pub deadline: Option<NaiveDate>,
    pub start: Option<NaiveDate>,
    pub time: Option<u16>,
    pub duration_min: u16,
}

pub struct TrellisApp {
    pub db: Db,
    pub data_dir: PathBuf,
    pub dirty: bool,
    pub dirty_since: Option<Instant>,
    pub last_save_err: Option<String>,

    // navigation
    pub view: ViewMode,
    pub anchor: NaiveDate,
    pub selected_project: Option<Id>,
    pub last_project: Option<Id>,
    pub day_h: Option<f32>,
    pub day_panel_collapsed: bool,
    pub week_scroll_anchor: bool,
    /// Calendar zoom factor (1.0 = default). Ctrl+scroll over the calendar changes it.
    pub calendar_zoom: f32,
    /// Time until which the transient zoom HUD stays visible after the last zoom action.
    pub zoom_hud_until: f64,

    // calendar drag & drop
    pub drag: Option<DragState>,
    pub day_rects: Vec<(NaiveDate, egui::Rect)>,
    pub day_panel_rect: Option<(NaiveDate, egui::Rect)>,
    pub note_drag: Option<NoteDrag>,
    pub project_drag: Option<ProjectDrag>,
    pub category_drag: Option<CategoryDrag>,
    pub category_rects: Vec<(Id, egui::Rect)>,
    pub project_rects: Vec<(Id, Id, egui::Rect)>,
    pub week_chip_rects: Vec<(NaiveDate, Id, egui::Rect)>,
    pub day_task_rects: Vec<(Id, egui::Rect)>,
    pub project_task_rects: Vec<(Id, egui::Rect)>,
    pub note_rects: Vec<(Id, Option<Id>, Id, egui::Rect)>,
    /// Tasks Ctrl+clicked for a multi-task action (e.g. drag them to trash together).
    pub selected_tasks: HashSet<Id>,
    pub notes_drop_rect: Option<(Id, egui::Rect)>,
    pub trash_rect: Option<egui::Rect>,
    pub undo_stack: Vec<DeleteUndo>,
    pub time_drag: Option<TimeDrag>,
    pub day_timeline: Option<DayTimeline>,
    pub slot_select: Option<SlotSelect>,

    // add-task form
    pub new_project: Option<Id>,
    pub new_title: String,
    pub new_repeat: Repeat,
    pub new_deadline: Option<NaiveDate>,
    pub focus_new_title: bool,
    pub new_project_task_title: String,
    pub focus_project_task_input: bool,

    // floating task details popup
    pub task_popup: Option<TaskPopup>,
    pub new_slot_popup: Option<NewSlotPopup>,

    // quick capture
    pub capture_text: String,
    pub capture_project: Option<Id>,
    pub capture_date: Option<NaiveDate>,

    // category + project management
    pub adding_project: Option<Id>,
    pub new_project_name: String,
    pub focus_add_project: bool,
    pub adding_category: bool,
    pub new_category_name: String,
    pub focus_add_category: bool,
    pub renaming_category: Option<Id>,
    pub rename_category_name: String,
    pub focus_rename_category: bool,
    pub confirm_delete_category: Option<Id>,
    pub confirm_delete: Option<Id>,
    pub project_focus: bool,
    pub collapsed_notes: HashSet<Id>,

    // notes / links / images
    pub link_view: Option<String>,
    pub preview_image: Option<String>,
    pub textures: HashMap<String, egui::TextureHandle>,
    pub focus_note: Option<(Id, bool)>,

    // overlays
    pub date_pick: Option<DatePick>,
    pub toast: Option<(String, f64)>,

    // branding
    pub logo: Option<egui::TextureHandle>,
}

// ---------------------------------------------------------------------------
// Small formatting helpers
// ---------------------------------------------------------------------------

/// "Wed 17"
pub fn short_date(d: NaiveDate) -> String {
    d.format("%a %-d").to_string()
}

/// "Today" / "Yesterday" / "Dec 17" / "Dec 17, 2025"
pub fn friendly_date(d: NaiveDate, today: NaiveDate) -> String {
    if d == today {
        "Today".into()
    } else if d == today - Duration::days(1) {
        "Yesterday".into()
    } else if d.year() == today.year() {
        d.format("%b %-d").to_string()
    } else {
        d.format("%b %-d, %Y").to_string()
    }
}

pub fn domain_of(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.trim_start_matches("www.").to_string()
}

pub fn short_link(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let s = rest.trim_start_matches("www.");
    let mut out: String = s.chars().take(40).collect();
    if s.chars().count() > 40 {
        out.push('…');
    }
    out
}

pub fn now_time(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Keep a popup of roughly `est` size on screen, anchored at `pos`.
pub fn clamp_popup(ctx: &egui::Context, pos: Pos2, est: egui::Vec2) -> Pos2 {
    let screen = ctx.content_rect();
    let mut p = pos;
    if p.y + est.y > screen.bottom() {
        p.y = (pos.y - est.y - 34.0).max(screen.top() + 4.0);
    }
    if p.x + est.x > screen.right() {
        p.x = (screen.right() - est.x - 6.0).max(screen.left() + 4.0);
    }
    p
}

/// Load (and cache) an image file as an egui texture. Returns id + pixel size.
pub fn texture_for(
    ctx: &egui::Context,
    textures: &mut HashMap<String, egui::TextureHandle>,
    path: &str,
) -> Option<(egui::TextureId, egui::Vec2)> {
    if let Some(handle) = textures.get(path) {
        return Some((handle.id(), handle.resolution_vec2()));
    }
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    let handle = ctx.load_texture(format!("img:{path}"), color_image, egui::TextureOptions::LINEAR);
    let size = handle.resolution_vec2();
    textures.insert(path.to_string(), handle);
    let handle = textures.get(path)?;
    Some((handle.id(), size))
}

// ---------------------------------------------------------------------------
// App logic helpers
// ---------------------------------------------------------------------------

impl TrellisApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let data_dir = std::env::var_os("TRELLIS_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::data_dir()
                    .map(|d| d.join("Trellis"))
                    .unwrap_or_else(|| PathBuf::from("trellis-data"))
            });
        let _ = std::fs::create_dir_all(&data_dir);
        let fresh = !data_dir.join(DB_FILE).exists();
        let demo = fresh && std::env::var_os("TRELLIS_DEMO").is_some();
        let db = if demo { Db::demo() } else { Db::load(&data_dir) };
        let today = today();
        // In the demo, open the "Grad project" notes panel so the whole app is visible.
        let demo_project = if demo {
            db.projects
                .iter()
                .find(|p| p.name == "Grad project")
                .map(|p| p.id.clone())
        } else {
            None
        };

        let logo = app_icon_rgba().map(|(w, h, rgba)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            cc.egui_ctx
                .load_texture("trellis_logo", image, egui::TextureOptions::LINEAR)
        });

        Self {
            db,
            data_dir,
            dirty: fresh,
            dirty_since: Some(Instant::now()),
            last_save_err: None,

            view: ViewMode::Week,
            anchor: today,
            selected_project: demo_project.clone(),
            last_project: demo_project.clone(),
            capture_project: demo_project,
            day_h: None,
            day_panel_collapsed: false,
            week_scroll_anchor: true,
            calendar_zoom: 1.0,
            zoom_hud_until: 0.0,

            drag: None,
            day_rects: Vec::new(),
            day_panel_rect: None,
            note_drag: None,
            project_drag: None,
            category_drag: None,
            category_rects: Vec::new(),
            project_rects: Vec::new(),
            week_chip_rects: Vec::new(),
            day_task_rects: Vec::new(),
            project_task_rects: Vec::new(),
            note_rects: Vec::new(),
            selected_tasks: HashSet::new(),
            notes_drop_rect: None,
            trash_rect: None,
            undo_stack: Vec::new(),
            time_drag: None,
            day_timeline: None,
            slot_select: None,

            new_project: None,
            new_title: String::new(),
            new_repeat: Repeat::None,
            new_deadline: None,
            focus_new_title: false,
            new_project_task_title: String::new(),
            focus_project_task_input: false,

            task_popup: None,
            new_slot_popup: None,

            capture_text: String::new(),
            capture_date: None,

            adding_project: None,
            new_project_name: String::new(),
            focus_add_project: false,
            adding_category: false,
            new_category_name: String::new(),
            focus_add_category: false,
            renaming_category: None,
            rename_category_name: String::new(),
            focus_rename_category: false,
            confirm_delete_category: None,
            confirm_delete: None,
            project_focus: false,
            collapsed_notes: HashSet::new(),

            link_view: None,
            preview_image: None,
            textures: HashMap::new(),
            focus_note: None,

            date_pick: None,
            toast: None,

            logo,
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
    }

    pub fn save_now(&mut self) {
        match self.db.save(&self.data_dir) {
            Ok(()) => {
                self.dirty = false;
                self.dirty_since = None;
                self.last_save_err = None;
            }
            Err(e) => {
                self.last_save_err = Some(e.to_string());
            }
        }
    }

    fn default_project(&self) -> Option<Id> {
        self.selected_project
            .clone()
            .filter(|id| self.db.project(id).is_some())
            .or_else(|| {
                self.last_project
                    .clone()
                    .filter(|id| self.db.project(id).is_some())
            })
            .or_else(|| self.db.projects.first().map(|p| p.id.clone()))
    }

    pub fn row_from_task(&self, t: &Task, done: bool) -> RowData {
        let (color, project_name) = match self.db.project(&t.project) {
            Some(p) => (project_color(p.color), p.name.clone()),
            None => (FAINT, "Unknown".to_string()),
        };
        RowData {
            id: t.id.clone(),
            title: t.title.clone(),
            color,
            project_name,
            done,
            repeating: t.is_repeating(),
            repeat_label: t.repeat.short_label(),
            deadline: t.deadline,
            start: t.start,
            time: t.time,
            duration_min: t.duration_min.max(15),
        }
    }

    /// Scheduled tasks for `day` (one-off + recurring instances), undone first.
    pub fn rows_for_day(&self, day: NaiveDate) -> Vec<RowData> {
        self.db
            .instances_on(day)
            .into_iter()
            .map(|t| self.row_from_task(t, t.is_done_on(day)))
            .collect()
    }

    /// Tasks whose deadline is `day` but which are not planned for that day.
    pub fn due_rows_for_day(&self, day: NaiveDate) -> Vec<RowData> {
        self.db
            .deadlines_on(day)
            .into_iter()
            .map(|t| self.row_from_task(t, false))
            .collect()
    }

    pub fn overdue_rows(&self, today: NaiveDate) -> Vec<RowData> {
        self.db
            .overdue(today)
            .into_iter()
            .map(|t| self.row_from_task(t, false))
            .collect()
    }

    /// Chip metadata. Week view has room for "09:00 - 1h 30m - due Sat 19";
    /// Month cells are narrow, so they show a compact duration tag ("1h30")
    /// when a task has a time slot (the cell's amber dot still marks deadlines).
    pub fn chip_info_for(row: &RowData, today: NaiveDate, week_view: bool) -> ChipInfo {
        let deadline = if row.repeating {
            None
        } else {
            row.deadline.map(|d| {
                let color = if row.done {
                    FAINT
                } else if d < today {
                    RED
                } else if d <= today + Duration::days(2) {
                    AMBER
                } else {
                    MUTED
                };
                (format!("due {}", short_date(d)), color)
            })
        };
        let timing = if row.time.is_some() {
            if week_view {
                Some(format!(
                    "{}\u{00b7} {}",
                    format_time(row.time.unwrap_or(0)),
                    format_duration(row.duration_min)
                ))
            } else {
                Some(format_duration_compact(row.duration_min))
            }
        } else {
            None
        };
        let tag = if week_view {
            match (timing, deadline) {
                (Some(t), Some((d, c))) => Some((format!("{t} \u{00b7} {d}"), c)),
                (Some(t), None) => Some((t, MUTED)),
                (None, Some(d)) => Some(d),
                (None, None) => None,
            }
        } else {
            match (timing, deadline) {
                (Some(t), _) => Some((t, MUTED)),
                (None, Some(d)) => Some(d),
                (None, None) => None,
            }
        };
        ChipInfo {
            title: row.title.clone(),
            color: row.color,
            done: row.done,
            tag,
            draggable: true,
            selected: false,
        }
    }

    /// Toggle a task's membership in the Ctrl+click multi-selection.
    pub fn toggle_task_selection(&mut self, id: &str) {
        if !self.selected_tasks.remove(id) {
            if self.db.task_index(id).is_some() {
                self.selected_tasks.insert(id.to_string());
            }
        }
    }

    /// Tick the checkbox of a task for `day` (today for one-off tasks).
    pub fn toggle_task(&mut self, id: &str, day: NaiveDate) {
        let Some(i) = self.db.task_index(id) else {
            return;
        };
        self.db.tasks[i].toggle_on(day);
        let now_done = self.db.tasks[i].is_done_on(day);
        let repeating = self.db.tasks[i].is_repeating();
        let project = self.db.tasks[i].project.clone();
        let title = self.db.tasks[i].title.clone();
        if now_done && repeating {
            let streak = self.db.streak(&project, today());
            if streak >= 2 {
                // Negative expiry: ui() fills in the real deadline with the current frame time.
                self.toast = Some((format!("{streak}-day streak · {title}"), -1.0));
            }
        }
        self.mark_dirty();
    }

    pub fn push_undo(&mut self, undo: DeleteUndo) {
        self.undo_stack.push(undo);
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo_last_delete(&mut self, ctx: &egui::Context) {
        let Some(undo) = self.undo_stack.pop() else {
            self.toast = Some(("Nothing to undo".into(), now_time(ctx) + 1.6));
            return;
        };
        let msg = undo.toast();
        undo.restore(&mut self.db);
        if let Some(p) = &self.task_popup {
            if self.db.task_index(&p.task).is_none() {
                self.task_popup = None;
            }
        }
        if self
            .focus_note
            .as_ref()
            .map_or(false, |(id, _)| self.db.notes.iter().all(|n| &n.id != id))
        {
            self.focus_note = None;
        }
        self.collapsed_notes
            .retain(|id| self.db.notes.iter().any(|n| &n.id == id));
        self.toast = Some((msg, now_time(ctx) + 2.0));
        self.mark_dirty();
    }

    pub fn start_drag(&mut self, id: &str, from: Option<NaiveDate>) {
        let Some(t) = self.db.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let color = self
            .db
            .project(&t.project)
            .map(|p| project_color(p.color))
            .unwrap_or(ACCENT);
        // Dragging a task that is part of a Ctrl+click selection moves the whole selection.
        let group: Vec<Id> = if self.selected_tasks.contains(id) && self.selected_tasks.len() > 1 {
            self.db
                .tasks
                .iter()
                .filter(|t| self.selected_tasks.contains(&t.id))
                .map(|t| t.id.clone())
                .collect()
        } else {
            vec![t.id.clone()]
        };
        self.drag = Some(DragState {
            task: t.id.clone(),
            from,
            title: t.title.clone(),
            color,
            group,
        });
    }

    pub fn submit_new_task(&mut self, day: NaiveDate, project: Option<Id>) {
        let Some(pid) = project else { return };
        let title = self.new_title.trim().to_string();
        if title.is_empty() {
            return;
        }
        let repeat = match self.new_repeat {
            Repeat::Weekly(days) if !days.iter().any(|d| *d) => {
                weekly_on(day.weekday().num_days_from_monday() as usize)
            }
            r => r,
        };
        self.db
            .add_task(&pid, &title, day, repeat, self.new_deadline);
        self.new_title.clear();
        self.new_deadline = None;
        self.last_project = Some(pid);
        self.focus_new_title = true;
        self.mark_dirty();
    }

    /// Add an unscheduled task straight to a project (from the project panel).
    pub fn submit_project_task(&mut self, project: &str) {        let title = self.new_project_task_title.trim().to_string();
        if title.is_empty() {
            return;
        }
        self.db.add_unscheduled_task(project, &title);
        self.new_project_task_title.clear();
        self.focus_project_task_input = true;
        self.mark_dirty();
    }
}

// ---------------------------------------------------------------------------
// eframe entry point
// ---------------------------------------------------------------------------

impl eframe::App for TrellisApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if ctx.input(|i| i.viewport().close_requested()) && self.dirty {
            self.save_now();
        }

        // Drop stale selection (task may have been deleted).
        self.selected_tasks
            .retain(|id| self.db.tasks.iter().any(|t| &t.id == id));

        // Drop stale selection (project may have been deleted).
        if let Some(id) = &self.selected_project {
            if self.db.project(id).is_none() {
                self.selected_project = None;
            }
        }
        if self.selected_project.is_none() {
            self.project_focus = false;
        }
        self.day_timeline = None;
        self.day_panel_rect = None;
        self.notes_drop_rect = None;
        self.trash_rect = None;
        self.category_rects.clear();
        self.project_rects.clear();
        self.week_chip_rects.clear();
        self.day_task_rects.clear();
        self.project_task_rects.clear();
        self.note_rects.clear();
        if self
            .task_popup
            .as_ref()
            .map_or(false, |p| self.db.task_index(&p.task).is_none())
        {
            self.task_popup = None;
        }

        self.handle_global_keys(&ctx);
        self.handle_paste(&ctx);
        debug_screenshot(&ctx);

        egui::Panel::top("top_bar")
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(14, 9)),
            )
            .show(ui, |ui| self.top_bar(ui));

        if self.project_focus && self.selected_project.is_some() {
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(BG).inner_margin(Margin::same(12)))
                .show(ui, |ui| self.project_focus_ui(ui));
        } else {
            if self.selected_project.is_some() {
                egui::Panel::right("right_panel")
                    .resizable(true)
                    .default_size(372.0)
                    .size_range(300.0..=560.0)
                    .frame(Frame::NONE.fill(PANEL).inner_margin(Margin::same(14)))
                    .show(ui, |ui| self.right_panel(ui));
            }

            egui::Panel::left("left_panel")
                .resizable(true)
                .default_size(270.0)
                .size_range(238.0..=360.0)
                .frame(Frame::NONE.fill(PANEL).inner_margin(Margin::same(14)))
                .show(ui, |ui| self.sidebar(ui));

            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(BG).inner_margin(Margin::same(12)))
                .show(ui, |ui| self.center(ui));
        }

        self.task_popup_ui(&ctx);
        self.new_slot_popup_ui(&ctx);
        self.date_picker_popup(&ctx);
        self.preview_modal(&ctx);
        self.handle_note_drag(&ctx);
        self.handle_project_drag(&ctx);
        self.handle_category_drag(&ctx);
        self.handle_drag(&ctx);
        // A negative expiry means "start the toast now" (used by actions that have no ctx).
        if let Some((_, until)) = &mut self.toast {
            if *until < 0.0 {
                *until = now_time(&ctx) + 1.8;
            }
        }
        self.toast_ui(&ctx);

        // Debounced auto-save.
        if self.dirty {
            if self
                .dirty_since
                .map_or(true, |t| t.elapsed() > StdDuration::from_millis(350))
            {
                self.save_now();
            }
            ctx.request_repaint_after(StdDuration::from_millis(250));
        }
    }
}

impl TrellisApp {
    /// Top bar: brand, view switch, date navigation, today's summary.
    fn top_bar(&mut self, ui: &mut Ui) {
        let today = today();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            // App icon (the same PNG the window / executable icon uses).
            let (logo, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            if let Some(tex) = &self.logo {
                ui.painter().image(
                    tex.id(),
                    logo,
                    egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                // Fallback: little trellis mark drawn by hand.
                ui.painter().rect_filled(
                    logo,
                    CornerRadius::same(6),
                    mix(CARD_HI, ACCENT, 0.35),
                );
                let base = logo.bottom() - 6.0;
                for (i, h) in [8.0_f32, 14.0, 10.0].iter().enumerate() {
                    let x = logo.left() + 7.0 + i as f32 * 6.0;
                    ui.painter().line_segment(
                        [pos2(x, base), pos2(x, base - h)],
                        Stroke::new(2.0, Color32::from_rgb(0xf3, 0xf6, 0xfc)),
                    );
                }
                ui.painter().line_segment(
                    [
                        pos2(logo.left() + 5.0, logo.top() + 9.0),
                        pos2(logo.right() - 5.0, logo.top() + 9.0),
                    ],
                    Stroke::new(1.6, Color32::from_rgb(0xf3, 0xf6, 0xfc)),
                );
            }

            ui.add_space(2.0);
            ui.label(RichText::new("Trellis").size(17.0).strong().color(TEXT));

            if self.project_focus {
                ui.add_space(10.0);
                let name = self
                    .selected_project
                    .as_ref()
                    .and_then(|id| self.db.project(id))
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                ui.label(RichText::new(name).size(13.0).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if soft_button(ui, "Back to planner", TEXT).clicked() {
                        self.project_focus = false;
                    }
                    ui.label(RichText::new("FOCUS").size(10.5).strong().color(ACCENT));
                });
                return;
            }

            ui.add_space(12.0);

            // Day | Week | Month segmented control
            Frame::NONE
                .fill(mix(PANEL, Color32::BLACK, 0.28))
                .corner_radius(9)
                .inner_margin(3)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut chosen = None;
                    if seg_button(ui, "Day", self.view == ViewMode::Day).clicked() {
                        chosen = Some(ViewMode::Day);
                    }
                    if seg_button(ui, "Week", self.view == ViewMode::Week).clicked() {
                        chosen = Some(ViewMode::Week);
                    }
                    if seg_button(ui, "Month", self.view == ViewMode::Month).clicked() {
                        chosen = Some(ViewMode::Month);
                    }
                    if let Some(v) = chosen {
                        self.view = v;
                        if v == ViewMode::Week {
                            self.week_scroll_anchor = true;
                        }
                        self.task_popup = None;
                    }
                });

            ui.add_space(6.0);
            if soft_button(ui, "Today", TEXT).clicked() {
                self.anchor = today;
                self.week_scroll_anchor = true;
                self.task_popup = None;
            }
            if text_button(ui, "‹", MUTED, 18.0)
                .on_hover_text("Previous")
                .clicked()
            {
                self.nav(-1);
            }
            let label = self.period_label();
            ui.label(RichText::new(label).size(14.5).strong().color(TEXT));
            if text_button(ui, "›", MUTED, 18.0)
                .on_hover_text("Next")
                .clicked()
            {
                self.nav(1);
            }

            // Right side: today's progress + save state
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (done, planned) = self.db.day_progress_all(today);
                if planned == 0 {
                    ui.label(RichText::new("Nothing planned today").size(12.5).color(FAINT));
                } else {
                    let all_done = done >= planned;
                    ui.label(
                        RichText::new(format!("{done} of {planned} done today"))
                            .size(12.5)
                            .color(if all_done { GREEN } else { MUTED }),
                    );
                    progress_bar(
                        ui,
                        64.0,
                        6.0,
                        done as f32 / planned as f32,
                        if all_done { GREEN } else { ACCENT },
                    );
                }
                if let Some(err) = &self.last_save_err {
                    ui.label(
                        RichText::new(format!("Save failed: {err}"))
                            .size(11.5)
                            .color(RED),
                    );
                }
            });
        });
    }

    fn nav(&mut self, delta: i32) {
        match self.view {
            ViewMode::Day => self.anchor += Duration::days(delta as i64),
            ViewMode::Week => self.anchor += Duration::days(7 * delta as i64),
            ViewMode::Month => self.anchor = shift_months(self.anchor, delta),
        }
        self.week_scroll_anchor = true;
        self.task_popup = None;
    }

    fn period_label(&self) -> String {
        match self.view {
            ViewMode::Day => self.anchor.format("%A, %b %-d").to_string(),
            ViewMode::Month => self.anchor.format("%B %Y").to_string(),
            ViewMode::Week => {
                let s = week_start(self.anchor);
                let e = s + Duration::days(6);
                if s.year() == e.year() && s.month() == e.month() {
                    format!(
                        "{} {} – {}, {}",
                        s.format("%b"),
                        s.day(),
                        e.day(),
                        e.year()
                    )
                } else if s.year() == e.year() {
                    format!(
                        "{} {} – {} {}, {}",
                        s.format("%b"),
                        s.day(),
                        e.format("%b"),
                        e.day(),
                        e.year()
                    )
                } else {
                    format!(
                        "{} {}, {} – {} {}, {}",
                        s.format("%b"),
                        s.day(),
                        s.year(),
                        e.format("%b"),
                        e.day(),
                        e.year()
                    )
                }
            }
        }
    }

    /// Center area: calendar on top, draggable splitter, selected-day checklist below.
    fn center(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let total_h = area.height();
        let default_day_h = (total_h * 0.40).clamp(236.0, 330.0);
        let max_day_h = (total_h - 200.0).max(170.0);
        let expanded_day_h = self.day_h.unwrap_or(default_day_h).clamp(170.0, max_day_h);
        let collapsed = self.day_panel_collapsed;
        const COLLAPSED_H: f32 = 40.0;
        let day_h = if collapsed { COLLAPSED_H } else { expanded_day_h };
        let cal_h = (total_h - day_h - 10.0).max(120.0);

        // Explicit rects: a scope_builder child must not disturb the panel's layout cursor.
        let cal_rect = egui::Rect::from_min_size(area.min, vec2(area.width(), cal_h));
        let sp_rect = egui::Rect::from_min_size(
            pos2(area.left(), cal_rect.bottom() + 1.0),
            vec2(area.width(), 8.0),
        );
        let dp_rect = egui::Rect::from_min_max(pos2(area.left(), sp_rect.bottom()), area.max);

        self.day_rects.clear();
        self.day_panel_rect = if collapsed {
            None
        } else {
            Some((self.anchor, dp_rect))
        };

        // Ctrl+scroll / pinch over the calendar zooms the current view.
        let ctx = ui.ctx().clone();
        if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
            if cal_rect.contains(ptr)
                && self.drag.is_none()
                && self.time_drag.is_none()
                && self.slot_select.is_none()
                && self.note_drag.is_none()
                && self.project_drag.is_none()
                && self.category_drag.is_none()
            {
                let zoom = ctx.input(|i| i.zoom_delta());
                if (zoom - 1.0).abs() > 0.001 {
                    let mut next = (self.calendar_zoom * zoom).clamp(0.6, 2.0);
                    // Snap close to default so it's easy to land on 100% again.
                    if (next - 1.0).abs() < 0.035 {
                        next = 1.0;
                    }
                    if (next - self.calendar_zoom).abs() > 0.0001 {
                        self.calendar_zoom = next;
                        self.zoom_hud_until = now_time(&ctx) + 1.0;
                    }
                }
            }
        }

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(cal_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(cal_rect);
                match self.view {
                    ViewMode::Day => self.calendar_day(ui, cal_rect),
                    ViewMode::Week => self.calendar_week(ui, cal_rect),
                    ViewMode::Month => self.calendar_month(ui, cal_rect),
                }
            },
        );
        self.calendar_zoom_hud(&ctx, cal_rect);

        // Splitter handle (hidden while the day panel is collapsed to its title bar).
        if !collapsed {
            let sp_resp = ui.interact(sp_rect, ui.scope_id().with("splitter"), Sense::drag());
            if sp_resp.hovered() || sp_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if sp_resp.dragged() {
                self.day_h = Some((expanded_day_h - sp_resp.drag_delta().y).clamp(170.0, max_day_h));
            }
            let pill = egui::Rect::from_center_size(sp_rect.center(), vec2(46.0, 3.0));
            let a = if sp_resp.hovered() || sp_resp.dragged() {
                1.0
            } else {
                0.5
            };
            ui.painter()
                .rect_filled(pill, CornerRadius::same(2), alpha(BORDER_HI, (255.0 * a) as u8));
        }

        // Day checklist panel
        let dp_margin_y = if collapsed { 6 } else { 14 };
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(dp_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(dp_rect);
                Frame::NONE
                    .fill(PANEL)
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(14, dp_margin_y))
                    .stroke(Stroke::new(1.0, BORDER))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height((dp_rect.height() - dp_margin_y as f32 * 2.0).max(0.0));
                        self.day_panel(ui);
                    });
            },
        );

        // Reserve the whole area in the parent panel so its layout doesn't collapse.
        ui.allocate_space(vec2(area.width(), area.height()));
    }
}

/// Dev helper: set `TRELLIS_SCREENSHOT=out.png` to save the rendered window as a PNG
/// (after `TRELLIS_SCREENSHOT_PASS` frames, default 6) and exit. Handy for docs / UI checks.
fn debug_screenshot(ctx: &egui::Context) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    static REQUESTED: AtomicBool = AtomicBool::new(false);
    static START: OnceLock<Instant> = OnceLock::new();
    let Ok(path) = std::env::var("TRELLIS_SCREENSHOT") else {
        return;
    };
    let start = START.get_or_init(Instant::now);
    let due = match std::env::var("TRELLIS_SCREENSHOT_AT")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        // Wall-clock delay in ms, so a test driver can interact before the shot is taken.
        Some(ms) => start.elapsed() >= StdDuration::from_millis(ms),
        None => {
            let pass: u64 = std::env::var("TRELLIS_SCREENSHOT_PASS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(6);
            ctx.cumulative_pass_nr() >= pass
        }
    };
    if due && !REQUESTED.swap(true, Ordering::SeqCst) {
        ctx.request_screenshot(move |img| {
            let [w, h] = img.resolution();
            let _ = image::save_buffer(
                &path,
                img.as_raw(),
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            );
            std::process::exit(0);
        });
    }
    ctx.request_repaint_after(StdDuration::from_millis(40));
}

/// The app icon as RGBA pixels + size (window icon, taskbar icon, in-app logo).
fn app_icon_rgba() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .into_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 780.0])
        .with_min_inner_size([1024.0, 660.0])
        .with_title("Trellis");
    if let Some((width, height, rgba)) = app_icon_rgba() {
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width,
            height,
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Trellis",
        options,
        Box::new(|cc| {
            theme::setup(&cc.egui_ctx);
            Ok(Box::new(TrellisApp::new(cc)))
        }),
    )
}
