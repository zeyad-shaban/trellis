//! Data model + persistence + all scheduling / progress logic.
//! Pure logic lives here (no egui) so it can be unit tested.

use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub type Id = String;

pub const DB_FILE: &str = "db.json";

pub fn default_duration_min() -> u16 {
    60
}

/// "09:30" for minutes from midnight.
pub fn format_time(minutes: u16) -> String {
    let m = minutes.min(24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Human duration for an allocated time slot, e.g. "45m", "1h", "1h 30m".
pub fn format_duration(minutes: u16) -> String {
    let m = minutes.max(1);
    let h = m / 60;
    let rem = m % 60;
    if h == 0 {
        format!("{rem}m")
    } else if rem == 0 {
        format!("{h}h")
    } else {
        format!("{h}h {rem}m")
    }
}

/// Narrow version for month chips, e.g. "30m", "1h", "1h30".
pub fn format_duration_compact(minutes: u16) -> String {
    let m = minutes.max(1);
    let h = m / 60;
    let rem = m % 60;
    if h == 0 {
        format!("{rem}m")
    } else if rem == 0 {
        format!("{h}h")
    } else {
        format!("{h}h{rem:02}")
    }
}

/// Snap a minute value to `step` minutes, clamped to one day.
pub fn snap_minutes(minutes: f32, step: u16) -> u16 {
    let step = step.max(1) as f32;
    ((minutes / step).round() * step).clamp(0.0, 24.0 * 60.0) as u16
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Monday of the week containing `d`.
pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

pub fn month_start(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return 28;
    };
    let next = first
        .checked_add_months(Months::new(1))
        .unwrap_or(first + Duration::days(31));
    next.pred_opt().map(|d| d.day()).unwrap_or(28)
}

/// Add (or subtract) months, keeping the day-of-month where possible (clamped).
pub fn shift_months(d: NaiveDate, delta: i32) -> NaiveDate {
    let first = month_start(d);
    let target = if delta >= 0 {
        first
            .checked_add_months(Months::new(delta as u32))
            .unwrap_or(first)
    } else {
        first
            .checked_sub_months(Months::new(delta.unsigned_abs()))
            .unwrap_or(first)
    };
    let day = d.day().min(days_in_month(target.year(), target.month()));
    NaiveDate::from_ymd_opt(target.year(), target.month(), day).unwrap_or(target)
}

pub fn new_id() -> Id {
    Uuid::new_v4().to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Category {
    pub id: Id,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: u8,
}

impl Category {
    pub fn label(&self) -> &str {
        &self.name
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    None,
    Daily,
    Weekdays,
    /// One entry per weekday, Monday first.
    Weekly([bool; 7]),
}

impl Repeat {
    pub fn is_repeating(self) -> bool {
        !matches!(self, Repeat::None)
    }

    /// Does this rule fire on `date`? (Does not consider the task's start date.)
    pub fn matches(self, date: NaiveDate) -> bool {
        let wd = date.weekday().num_days_from_monday() as usize;
        match self {
            Repeat::None => false,
            Repeat::Daily => true,
            Repeat::Weekdays => wd < 5,
            Repeat::Weekly(days) => days.get(wd).copied().unwrap_or(false),
        }
    }

    /// Short human label, e.g. "daily", "weekdays", "Mon · Thu".
    pub fn short_label(self) -> String {
        match self {
            Repeat::None => String::new(),
            Repeat::Daily => "daily".into(),
            Repeat::Weekdays => "weekdays".into(),
            Repeat::Weekly(days) => {
                const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                let picked: Vec<&str> = NAMES
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| days[*i])
                    .map(|(_, n)| *n)
                    .collect();
                if picked.is_empty() {
                    "weekly".into()
                } else if picked.len() == 7 {
                    "daily".into()
                } else {
                    picked.join(" · ")
                }
            }
        }
    }
}

/// Weekly rule with a single weekday selected.
pub fn weekly_on(weekday_index: usize) -> Repeat {
    let mut days = [false; 7];
    days[weekday_index.min(6)] = true;
    Repeat::Weekly(days)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub id: Id,
    pub name: String,
    /// Category id (see `Db::categories`).
    pub category: Id,
    #[serde(default)]
    pub color: u8,
    #[serde(default = "today")]
    pub created: NaiveDate,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub id: Id,
    pub project: Id,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    /// Planned day. For repeating tasks this is the first day the rule can fire.
    #[serde(default)]
    pub start: Option<NaiveDate>,
    /// Hard deadline, independent from the planned day.
    #[serde(default)]
    pub deadline: Option<NaiveDate>,
    #[serde(default)]
    pub repeat: Repeat,
    /// Optional start time, minutes from midnight.
    #[serde(default)]
    pub time: Option<u16>,
    /// Length of the time block in minutes (used when `time` is set).
    #[serde(default = "default_duration_min")]
    pub duration_min: u16,
    /// One-off tasks only.
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub done_on: Option<NaiveDate>,
    /// Repeating tasks: the days the habit was completed.
    #[serde(default)]
    pub done_dates: BTreeSet<NaiveDate>,
    #[serde(default = "today")]
    pub created: NaiveDate,
}

impl Task {
    pub fn is_repeating(&self) -> bool {
        self.repeat.is_repeating()
    }

    /// Should this task show up on `day`?
    pub fn appears_on(&self, day: NaiveDate) -> bool {
        match self.repeat {
            Repeat::None => self.start == Some(day),
            rule => {
                let start = self.start.unwrap_or(self.created);
                if day < start || !rule.matches(day) {
                    return false;
                }
                // A deadline on a repeating task acts as "last day".
                !matches!(self.deadline, Some(d) if day > d)
            }
        }
    }

    /// Completed state for the instance on `day`.
    pub fn is_done_on(&self, day: NaiveDate) -> bool {
        if self.is_repeating() {
            self.done_dates.contains(&day)
        } else {
            self.done
        }
    }

    /// Flip the checkbox for the instance on `day`.
    pub fn toggle_on(&mut self, day: NaiveDate) {
        if self.is_repeating() {
            if !self.done_dates.remove(&day) {
                self.done_dates.insert(day);
            }
        } else {
            self.done = !self.done;
            // Count the completion on the day it was ticked for (today unless an
            // older/newer day is selected in the calendar).
            self.done_on = if self.done { Some(day) } else { None };
        }
    }

    /// All dates on which this task was completed.
    pub fn completion_days(&self) -> Vec<NaiveDate> {
        if self.is_repeating() {
            self.done_dates.iter().copied().collect()
        } else {
            match (self.done, self.done_on) {
                (true, Some(d)) => vec![d],
                _ => Vec::new(),
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Note {
    pub id: Id,
    pub project: Id,
    /// Parent note for nested sub-notes.
    #[serde(default)]
    pub parent: Option<Id>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// File names stored under `<data>/images/<project>/`.
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default = "today")]
    pub created: NaiveDate,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Db {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for Db {
    fn default() -> Self {
        Self {
            version: 2,
            categories: Vec::new(),
            projects: Vec::new(),
            tasks: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// Parse `db.json`, migrating v1 files whose project categories were the fixed
/// enum names (`Projects`, `Growth`, `Health`) into editable categories.
fn parse_db(text: &str) -> Result<Db, String> {
    let mut value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    let has_categories = value
        .get("categories")
        .and_then(|v| v.as_array())
        .map_or(false, |a| !a.is_empty());
    if !has_categories {
        if let Some(obj) = value.as_object_mut() {
            let mut categories = Db::default_categories();
            if let Some(projects) = obj.get_mut("projects").and_then(|v| v.as_array_mut()) {
                for project in projects {
                    let Some(po) = project.as_object_mut() else {
                        continue;
                    };
                    let Some(old) = po
                        .get("category")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                    else {
                        continue;
                    };
                    if old.is_empty() {
                        continue;
                    }
                    let found = categories
                        .iter()
                        .find(|c| {
                            c.name.eq_ignore_ascii_case(&old) || c.id.eq_ignore_ascii_case(&old)
                        })
                        .cloned();
                    let cat = match found {
                        Some(c) => c,
                        None => {
                            let mut base: String = old
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() {
                                        c.to_ascii_lowercase()
                                    } else {
                                        '-'
                                    }
                                })
                                .collect();
                            base = base.trim_matches('-').to_string();
                            if base.is_empty() {
                                base = "category".into();
                            }
                            let mut id = base.clone();
                            let mut n = 2;
                            while categories.iter().any(|c| c.id == id) {
                                id = format!("{base}-{n}");
                                n += 1;
                            }
                            let c = Category {
                                id,
                                name: old.clone(),
                                color: (categories.len() % 8) as u8,
                            };
                            categories.push(c.clone());
                            c
                        }
                    };
                    po.insert(
                        "category".to_string(),
                        serde_json::Value::String(cat.id),
                    );
                }
            }
            obj.insert(
                "categories".to_string(),
                serde_json::to_value(categories).map_err(|e| e.to_string())?,
            );
            obj.insert("version".to_string(), serde_json::Value::from(2));
        }
    }
    let mut db: Db = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if db.categories.is_empty() {
        db.categories = Db::default_categories();
    }
    Ok(db)
}

impl Db {
    /// The starter categories (also used when migrating older databases).
    pub fn default_categories() -> Vec<Category> {
        vec![
            Category {
                id: "projects".into(),
                name: "Projects".into(),
                color: 0,
            },
            Category {
                id: "growth".into(),
                name: "Growth".into(),
                color: 3,
            },
            Category {
                id: "health".into(),
                name: "Health".into(),
                color: 6,
            },
        ]
    }

    pub fn seed() -> Self {
        let mut db = Db::default();
        db.categories = Self::default_categories();
        let seeds: [(&str, &str, u8); 7] = [
            ("projects", "Grad project", 0),
            ("projects", "Business", 1),
            ("projects", "Games", 2),
            ("growth", "Learn Photoshop", 3),
            ("growth", "Reading", 4),
            ("health", "Meds", 5),
            ("health", "Gym", 6),
        ];
        for (category, name, color) in seeds {
            db.projects.push(Project {
                id: new_id(),
                name: name.to_string(),
                category: category.to_string(),
                color,
                created: today(),
            });
        }
        db
    }

    /// Realistic sample data for demos / UI checks (`TRELLIS_DEMO=1`).
    pub fn demo() -> Self {
        let mut db = Db::seed();
        let t = today();
        let day = |offset: i64| t + Duration::days(offset);
        let pid = |db: &Db, name: &str| {
            db.projects
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.id.clone())
                .unwrap_or_default()
        };

        fn seed_task(db: &mut Db, project: &str, title: &str, start: NaiveDate, repeat: Repeat, deadline: Option<NaiveDate>, done: &[NaiveDate], done_off: bool) {
            let id = db.add_task(project, title, start, repeat, deadline).id;
            let i = db.task_index(&id).unwrap();
            db.tasks[i].done_dates.extend(done.iter().copied());
            if done_off {
                db.tasks[i].done = true;
                db.tasks[i].done_on = Some(start);
            }
        }

        // Habits that build streaks: every day in the last two weeks up to yesterday.
        let last_two_weeks = |skip_today: bool| -> Vec<NaiveDate> {
            let end = if skip_today { -1 } else { 0 };
            (-13..=end).map(day).collect()
        };

        let grad = pid(&db, "Grad project");
        seed_task(&mut db, &grad, "Literature review: chapter 2", t, Repeat::None, Some(day(1)), &[], false);
        seed_task(&mut db, &grad, "Print & submit signed forms", t, Repeat::None, Some(day(8)), &[], true);
        seed_task(&mut db, &grad, "Build survey form", day(-1), Repeat::None, Some(day(5)), &[], false);
        seed_task(&mut db, &grad, "Write 300 words", day(-9), Repeat::Daily, None, &last_two_weeks(true), false);
        db.tasks.last_mut().unwrap().done_dates.retain(|d| *d >= day(-5)); // 5-day streak

        let biz = pid(&db, "Business");
        seed_task(&mut db, &biz, "List 10 product ideas", t, Repeat::None, Some(day(2)), &[], false);
        seed_task(&mut db, &biz, "Set up landing page", day(1), Repeat::None, Some(day(6)), &[], false);
        seed_task(&mut db, &biz, "Post on socials", day(-14), Repeat::Weekly([true, false, true, false, true, false, false]), None, &[], false);
        let biz_social = db.tasks.last().unwrap().id.clone();
        let bi = db.task_index(&biz_social).unwrap();
        for i in 1..=13 {
            let d = day(-i);
            if db.tasks[bi].repeat.matches(d) {
                db.tasks[bi].done_dates.insert(d);
            }
        }

        let games = pid(&db, "Games");
        seed_task(&mut db, &games, "Sketch level 1 layout", day(1), Repeat::None, Some(day(4)), &[], false);
        seed_task(&mut db, &games, "Playtest with friends", day(3), Repeat::None, Some(day(7)), &[], false);

        let ps = pid(&db, "Learn Photoshop");
        seed_task(&mut db, &ps, "Watch: masking tutorial", t, Repeat::None, Some(day(1)), &[], false);
        seed_task(&mut db, &ps, "20 min Photoshop practice", day(-10), Repeat::Daily, None, &last_two_weeks(true), false);

        let reading = pid(&db, "Reading");
        seed_task(&mut db, &reading, "Finish chapter 3 of Atomic Habits", t, Repeat::None, Some(day(3)), &[], false);
        seed_task(&mut db, &reading, "Read 15 pages", day(-14), Repeat::Daily, None, &last_two_weeks(false), false);

        let meds = pid(&db, "Meds");
        seed_task(&mut db, &meds, "Morning meds", day(-14), Repeat::Daily, None, &last_two_weeks(false), false);
        seed_task(&mut db, &meds, "Evening meds", day(-14), Repeat::Daily, None, &last_two_weeks(true), false);

        let gym = pid(&db, "Gym");
        seed_task(&mut db, &gym, "Gym session", day(-14), Repeat::Weekly([true, false, true, false, true, false, false]), None, &[], false);
        let gym_id = db.tasks.last().unwrap().id.clone();
        let gi = db.task_index(&gym_id).unwrap();
        for i in 1..=13 {
            let d = day(-i);
            if db.tasks[gi].repeat.matches(d) {
                db.tasks[gi].done_dates.insert(d);
            }
        }
        seed_task(&mut db, &gym, "Stretch 10 min", day(-8), Repeat::Daily, None, &last_two_weeks(false), false);

        let timed: [(&str, &str, u16, u16); 5] = [
            ("Grad project", "Literature review: chapter 2", 9 * 60, 90),
            ("Grad project", "Write 300 words", 8 * 60, 60),
            ("Business", "List 10 product ideas", 10 * 60, 45),
            ("Learn Photoshop", "20 min Photoshop practice", 18 * 60, 30),
            ("Gym", "Stretch 10 min", 7 * 60, 30),
        ];
        for (project, title, time, dur) in timed {
            let p = pid(&db, project);
            if let Some(t) = db.tasks.iter_mut().find(|t| t.project == p && t.title == title) {
                t.time = Some(time);
                t.duration_min = dur;
            }
        }

        let notes: [(&str, &str, &str, i64); 6] = [
            (
                "Grad project",
                "Thesis outline",
                "Chapter 1 — Introduction (done)\nChapter 2 — Literature review (in progress)\nChapter 3 — Methodology\n\nReferences: https://scholar.google.com/ and https://www.zotero.org/",
                -3,
            ),
            (
                "Grad project",
                "Advisor meeting — key points",
                "• Narrow the research question before December 20\n• Send chapter 2 draft by Friday\n• Shared notes live in https://www.overleaf.com/project",
                -1,
            ),
            (
                "Business",
                "Pricing ideas",
                "Start with a simple one-time price.\nOffer a bundle later once the first 5 customers are in.\nCompetitor check: https://www.gumroad.com/",
                -2,
            ),
            (
                "Learn Photoshop",
                "Course links",
                "Beginner course: https://www.adobe.com/learn/photoshop\nMasking tutorial: https://www.youtube.com/results?search_query=photoshop+masking",
                -4,
            ),
            (
                "Reading",
                "Book list",
                "1. Atomic Habits — in progress\n2. Deep Work\n3. The Design of Everyday Things",
                -6,
            ),
            (
                "Gym",
                "Routine",
                "Mon / Wed / Fri — 45 min full body\nStart with 5 min warm-up, finish with stretching.",
                -5,
            ),
        ];
        for (project, title, body, offset) in notes {
            let p = pid(&db, project);
            let id = db.add_note(&p, title, body).id;
            if let Some(i) = db.notes.iter().position(|n| n.id == id) {
                db.notes[i].created = day(offset);
            }
        }
        if let Some(parent) = db
            .notes
            .iter()
            .find(|n| n.project == grad && n.title == "Thesis outline")
            .map(|n| n.id.clone())
        {
            if let Some(sub) = db.add_subnote(
                &parent,
                "Chapter 2 — reading list",
                "• Survey papers from the last 3 years\n• Methods comparison table\n• Note gaps for the proposal",
            ) {
                if let Some(i) = db.notes.iter().position(|n| n.id == sub.id) {
                    db.notes[i].created = day(-1);
                }
            }
        }

        db
    }

    pub fn load(dir: &Path) -> Self {
        let path = dir.join(DB_FILE);
        if let Ok(text) = fs::read_to_string(&path) {
            match parse_db(&text) {
                Ok(db) => return db,
                Err(err) => {
                    // Never silently lose data: keep a copy of the unreadable file.
                    eprintln!("Trellis: could not parse {}: {err}", path.display());
                    let _ = fs::copy(&path, dir.join("db.corrupt.json"));
                }
            }
        }
        Db::seed()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let tmp = dir.join("db.json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, dir.join(DB_FILE))?;
        Ok(())
    }

    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    pub fn category_mut(&mut self, id: &str) -> Option<&mut Category> {
        self.categories.iter_mut().find(|c| c.id == id)
    }

    pub fn add_category(&mut self, name: &str) -> Category {
        let color = (0u8..8)
            .find(|c| !self.categories.iter().any(|cat| cat.color == *c))
            .unwrap_or((self.categories.len() % 8) as u8);
        let category = Category {
            id: new_id(),
            name: name.trim().to_string(),
            color,
        };
        self.categories.push(category.clone());
        category
    }

    pub fn rename_category(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if let Some(c) = self.category_mut(id) {
            c.name = name.to_string();
            true
        } else {
            false
        }
    }

    /// Delete a category, moving its projects to the first remaining category.
    /// The last category cannot be deleted.
    pub fn delete_category(&mut self, id: &str) -> bool {
        if self.categories.len() <= 1 || !self.categories.iter().any(|c| c.id == id) {
            return false;
        }
        let fallback = self
            .categories
            .iter()
            .find(|c| c.id != id)
            .map(|c| c.id.clone())
            .unwrap_or_default();
        for p in &mut self.projects {
            if p.category == id {
                p.category = fallback.clone();
            }
        }
        self.categories.retain(|c| c.id != id);
        true
    }

    /// Move `id` before/after `target` in the category list. Returns true if changed.
    pub fn move_category_relative(&mut self, id: &str, target: &str, after: bool) -> bool {
        if id == target {
            return false;
        }
        let Some(from) = self.categories.iter().position(|c| c.id == id) else {
            return false;
        };
        if !self.categories.iter().any(|c| c.id == target) {
            return false;
        }
        let item = self.categories.remove(from);
        let Some(mut to) = self.categories.iter().position(|c| c.id == target) else {
            self.categories.insert(from.min(self.categories.len()), item);
            return false;
        };
        if after {
            to += 1;
        }
        let to = to.min(self.categories.len());
        self.categories.insert(to, item);
        true
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: &str) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn task_index(&self, id: &str) -> Option<usize> {
        self.tasks.iter().position(|t| t.id == id)
    }

    pub fn add_project(&mut self, category: &str, name: &str) -> Project {
        let color = (self.projects.len() % 8) as u8;
        let project = Project {
            id: new_id(),
            name: name.trim().to_string(),
            category: category.to_string(),
            color,
            created: today(),
        };
        self.projects.push(project.clone());
        project
    }

    /// Move project `id` next to `target` (also adopts the target's category).
    pub fn move_project_relative(&mut self, id: &str, target: &str, after: bool) -> bool {
        if id == target {
            return false;
        }
        let Some(from) = self.projects.iter().position(|p| p.id == id) else {
            return false;
        };
        let Some(target_cat) = self
            .projects
            .iter()
            .find(|p| p.id == target)
            .map(|p| p.category.clone())
        else {
            return false;
        };
        let mut item = self.projects.remove(from);
        let Some(mut to) = self.projects.iter().position(|p| p.id == target) else {
            self.projects.insert(from.min(self.projects.len()), item);
            return false;
        };
        item.category = target_cat;
        if after {
            to += 1;
        }
        let to = to.min(self.projects.len());
        self.projects.insert(to, item);
        true
    }

    /// Move a project to the end of `category`. Returns true when the category or order changed.
    pub fn move_project_to_category_end(&mut self, id: &str, category: &str) -> bool {
        let Some(from) = self.projects.iter().position(|p| p.id == id) else {
            return false;
        };
        let mut item = self.projects.remove(from);
        let old_category = item.category.clone();
        item.category = category.to_string();
        let insert_at = self
            .projects
            .iter()
            .rposition(|p| p.category == category)
            .map(|i| i + 1)
            .unwrap_or(self.projects.len());
        let changed = old_category != category || insert_at != from;
        self.projects.insert(insert_at, item);
        changed
    }

    pub fn delete_project(&mut self, id: &str) {
        self.projects.retain(|p| p.id != id);
        self.tasks.retain(|t| t.project != id);
        self.notes.retain(|n| n.project != id);
    }

    /// Remove a project + its tasks/notes, keeping enough to undo (Ctrl+Z).
    pub fn take_project(&mut self, id: &str) -> Option<DeleteUndo> {
        let index = self.projects.iter().position(|p| p.id == id)?;
        let project = self.projects.remove(index);
        let mut tasks = Vec::new();
        for i in (0..self.tasks.len()).rev() {
            if self.tasks[i].project == id {
                tasks.push((i, self.tasks.remove(i)));
            }
        }
        let mut notes = Vec::new();
        for i in (0..self.notes.len()).rev() {
            if self.notes[i].project == id {
                notes.push((i, self.notes.remove(i)));
            }
        }
        Some(DeleteUndo::Project {
            index,
            project,
            tasks,
            notes,
        })
    }

    pub fn take_task(&mut self, id: &str) -> Option<DeleteUndo> {
        let index = self.tasks.iter().position(|t| t.id == id)?;
        let task = self.tasks.remove(index);
        Some(DeleteUndo::Task { index, task })
    }

    /// Remove several tasks at once, keeping enough to restore them all with Ctrl+Z.
    pub fn take_tasks(&mut self, ids: &[Id]) -> Option<DeleteUndo> {
        let mut items = Vec::new();
        for i in (0..self.tasks.len()).rev() {
            if ids.contains(&self.tasks[i].id) {
                items.push((i, self.tasks.remove(i)));
            }
        }
        match items.len() {
            0 => None,
            1 => {
                let (index, task) = items.pop().unwrap();
                Some(DeleteUndo::Task { index, task })
            }
            _ => Some(DeleteUndo::Tasks { items }),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_task(
        &mut self,
        project: &str,
        title: &str,
        start: NaiveDate,
        repeat: Repeat,
        deadline: Option<NaiveDate>,
    ) -> Task {
        let task = Task {
            id: new_id(),
            project: project.to_string(),
            title: title.trim().to_string(),
            notes: String::new(),
            start: Some(start),
            deadline,
            repeat,
            time: None,
            duration_min: default_duration_min(),
            done: false,
            done_on: None,
            done_dates: BTreeSet::new(),
            created: today(),
        };
        self.tasks.push(task.clone());
        task
    }

    /// Create an unscheduled task at the top of its project's task list.
    pub fn add_unscheduled_task(&mut self, project: &str, title: &str) -> Task {
        let task = Task {
            id: new_id(),
            project: project.to_string(),
            title: title.trim().to_string(),
            notes: String::new(),
            start: None,
            deadline: None,
            repeat: Repeat::None,
            time: None,
            duration_min: default_duration_min(),
            done: false,
            done_on: None,
            done_dates: BTreeSet::new(),
            created: today(),
        };
        let pos = self
            .tasks
            .iter()
            .position(|t| t.project == project)
            .unwrap_or(self.tasks.len());
        self.tasks.insert(pos, task.clone());
        task
    }

    /// Move task `id` before/after `target` in the shared task order.
    pub fn move_task_relative(&mut self, id: &str, target: &str, after: bool) -> bool {
        if id == target {
            return false;
        }
        let Some(from) = self.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        if !self.tasks.iter().any(|t| t.id == target) {
            return false;
        }
        let item = self.tasks.remove(from);
        let Some(mut to) = self.tasks.iter().position(|t| t.id == target) else {
            self.tasks.insert(from.min(self.tasks.len()), item);
            return false;
        };
        if after {
            to += 1;
        }
        let to = to.min(self.tasks.len());
        self.tasks.insert(to, item);
        true
    }

    pub fn delete_task(&mut self, id: &str) {
        self.tasks.retain(|t| t.id != id);
    }

    /// Tasks shown on `day`: planned one-offs + recurring instances. Undone first.
    pub fn instances_on(&self, day: NaiveDate) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| t.appears_on(day)).collect();
        v.sort_by_key(|t| t.is_done_on(day));
        v
    }

    /// One-off tasks whose deadline is `day` but which are not planned for that day.
    pub fn deadlines_on(&self, day: NaiveDate) -> Vec<&Task> {
        let mut v: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| t.deadline == Some(day) && !t.is_done_on(day) && !t.appears_on(day))
            .collect();
        v.sort_by_key(|t| t.start);
        v
    }

    /// Undone one-off tasks whose planned day has passed.
    pub fn overdue(&self, today: NaiveDate) -> Vec<&Task> {
        let mut v: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| !t.is_repeating() && !t.done && matches!(t.start, Some(s) if s < today))
            .collect();
        v.sort_by_key(|t| t.start);
        v
    }

    /// How many things were completed for `project` on `day`.
    pub fn completions_on(&self, project: &str, day: NaiveDate) -> u32 {
        self.tasks
            .iter()
            .filter(|t| t.project == project)
            .map(|t| {
                if t.is_repeating() {
                    u32::from(t.done_dates.contains(&day))
                } else {
                    u32::from(t.done && t.done_on == Some(day))
                }
            })
            .sum()
    }

    /// (done, planned) for a project during the week starting `week_start`.
    /// `planned` is everything scheduled in that week.
    pub fn week_progress(&self, project: &str, week_start: NaiveDate) -> (u32, u32) {
        let mut done = 0;
        let mut planned = 0;
        for i in 0..7 {
            let day = week_start + Duration::days(i);
            done += self.completions_on(project, day);
            planned += self
                .tasks
                .iter()
                .filter(|t| t.project == project && t.appears_on(day))
                .count() as u32;
        }
        (done, planned)
    }

    /// Consecutive days with at least one completion, ending today (or yesterday
    /// if nothing was done yet today — the streak is still alive).
    pub fn streak(&self, project: &str, today: NaiveDate) -> u32 {
        let mut day = if self.completions_on(project, today) > 0 {
            today
        } else {
            today - Duration::days(1)
        };
        let mut n = 0;
        while self.completions_on(project, day) > 0 {
            n += 1;
            day -= Duration::days(1);
        }
        n
    }

    /// Completion counts for `project` over the last `days` days (oldest first, ends on `end`).
    pub fn activity(&self, project: &str, end: NaiveDate, days: i64) -> Vec<u32> {
        (0..days)
            .map(|i| self.completions_on(project, end - Duration::days(days - 1 - i)))
            .collect()
    }

    pub fn any_completion_on(&self, project: &str, day: NaiveDate) -> bool {
        self.completions_on(project, day) > 0
    }

    /// (done, planned) across all projects for a single day.
    pub fn day_progress_all(&self, day: NaiveDate) -> (u32, u32) {
        let mut done = 0;
        let mut planned = 0;
        for t in &self.tasks {
            if t.appears_on(day) {
                planned += 1;
                if t.is_done_on(day) {
                    done += 1;
                }
            }
        }
        (done, planned)
    }

    /// Notes of a project, newest first (indices into `self.notes`).
    pub fn notes_for(&self, project: &str) -> Vec<usize> {
        let mut idxs: Vec<usize> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.project == project)
            .map(|(i, _)| i)
            .collect();
        idxs.reverse();
        idxs
    }

    /// Move a note before/after a sibling (same project and parent) in visual order.
    pub fn move_note_relative(&mut self, id: &str, target: &str, after: bool) -> bool {
        if id == target {
            return false;
        }
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            return false;
        };
        let Some(target_note) = self.notes.iter().find(|n| n.id == target).cloned() else {
            return false;
        };
        if note.project != target_note.project || note.parent != target_note.parent {
            return false;
        }
        let project = note.project.clone();
        let parent = note.parent.clone();
        let is_root_note = |n: &Note| -> bool {
            n.parent.as_deref().map_or(true, |p| {
                p == n.id
                    || !self
                        .notes
                        .iter()
                        .any(|x| x.project == n.project && x.id == p)
            })
        };
        let mut slots: Vec<usize> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                if n.project != project {
                    return false;
                }
                match &parent {
                    Some(p) if p != &note.id && note.parent.is_some() && !is_root_note(&note) => {
                        n.parent.as_deref() == Some(p.as_str()) && &n.id != p
                    }
                    _ => is_root_note(n),
                }
            })
            .map(|(i, _)| i)
            .collect();
        if !slots.iter().any(|&i| self.notes[i].id == id)
            || !slots.iter().any(|&i| self.notes[i].id == target)
        {
            return false;
        }
        slots.sort_unstable();
        // Visual order is newest/index-reversed; keep that same convention.
        let mut visual: Vec<Id> = slots.iter().rev().map(|&i| self.notes[i].id.clone()).collect();
        visual.retain(|x| x != id);
        let Some(mut at) = visual.iter().position(|x| x == target) else {
            return false;
        };
        if after {
            at += 1;
        }
        visual.insert(at.min(visual.len()), id.to_string());
        let desired: Vec<Note> = visual
            .iter()
            .rev()
            .filter_map(|nid| self.notes.iter().find(|n| &n.id == nid).cloned())
            .collect();
        if desired.len() != slots.len() {
            return false;
        }
        for (slot, note) in slots.into_iter().zip(desired) {
            self.notes[slot] = note;
        }
        true
    }

    pub fn add_note(&mut self, project: &str, title: &str, body: &str) -> Note {
        let note = Note {
            id: new_id(),
            project: project.to_string(),
            parent: None,
            title: title.trim().to_string(),
            body: body.to_string(),
            images: Vec::new(),
            created: today(),
        };
        self.notes.push(note.clone());
        note
    }

    /// Notes at the top level of a project, newest first (indices into `self.notes`).
    /// Notes whose parent no longer exists are treated as top-level.
    pub fn root_notes_for(&self, project: &str) -> Vec<usize> {
        let ids: HashSet<&str> = self
            .notes
            .iter()
            .filter(|n| n.project == project)
            .map(|n| n.id.as_str())
            .collect();
        let mut idxs: Vec<usize> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.project == project
                    && n.parent
                        .as_deref()
                        .map_or(true, |p| p == n.id || !ids.contains(p))
            })
            .map(|(i, _)| i)
            .collect();
        idxs.reverse();
        idxs
    }

    /// Direct children of a note, newest first.
    pub fn child_notes_for(&self, project: &str, parent: &str) -> Vec<usize> {
        let mut idxs: Vec<usize> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.project == project && n.parent.as_deref() == Some(parent) && n.id != parent
            })
            .map(|(i, _)| i)
            .collect();
        idxs.reverse();
        idxs
    }

    pub fn add_subnote(&mut self, parent_id: &str, title: &str, body: &str) -> Option<Note> {
        let parent = self.notes.iter().find(|n| n.id == parent_id)?.clone();
        let note = Note {
            id: new_id(),
            project: parent.project,
            parent: Some(parent_id.to_string()),
            title: title.trim().to_string(),
            body: body.to_string(),
            images: Vec::new(),
            created: today(),
        };
        self.notes.push(note.clone());
        Some(note)
    }

    /// Remove a note and all of its descendants. Returns the removed notes.
    pub fn delete_note(&mut self, id: &str) -> Vec<Note> {
        match self.take_notes(id) {
            Some(DeleteUndo::Notes { items, .. }) => {
                items.into_iter().map(|(_, n)| n).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Remove a note subtree, keeping indices for undo (Ctrl+Z).
    pub fn take_notes(&mut self, id: &str) -> Option<DeleteUndo> {
        let root = self.notes.iter().find(|n| n.id == id)?;
        let label = if root.title.trim().is_empty() {
            note_title_from(&root.body)
        } else {
            root.title.clone()
        };
        let mut victims = HashSet::new();
        let mut queue = vec![id.to_string()];
        while let Some(cur) = queue.pop() {
            if !victims.insert(cur.clone()) {
                continue;
            }
            for n in &self.notes {
                if n.parent.as_deref() == Some(cur.as_str()) {
                    queue.push(n.id.clone());
                }
            }
        }
        let mut items = Vec::new();
        for i in (0..self.notes.len()).rev() {
            if victims.contains(&self.notes[i].id) {
                items.push((i, self.notes.remove(i)));
            }
        }
        if items.is_empty() {
            None
        } else {
            Some(DeleteUndo::Notes { label, items })
        }
    }

    /// Clone a task. `day` moves the copy's planned day; `time` overrides its
    /// time slot (Some(None) clears it). Completion state is reset.
    /// Copying a repeating task onto a specific day creates a one-off copy.
    pub fn duplicate_task_on(
        &mut self,
        task_id: &str,
        day: Option<NaiveDate>,
        time: Option<Option<u16>>,
    ) -> Option<Id> {
        let src = self.tasks.iter().find(|t| t.id == task_id)?.clone();
        let mut copy = src;
        copy.id = new_id();
        copy.created = today();
        copy.done = false;
        copy.done_on = None;
        copy.done_dates.clear();
        if let Some(d) = day {
            copy.start = Some(d);
            if copy.is_repeating() {
                copy.repeat = Repeat::None;
            }
        }
        if let Some(t) = time {
            copy.time = t.map(|m| m.min(24 * 60 - 15));
        }
        let id = copy.id.clone();
        self.tasks.push(copy);
        Some(id)
    }

    fn task_from_note_data(&mut self, note: &Note, day: NaiveDate, time: Option<u16>) -> Id {
        let title = if note.title.trim().is_empty() {
            note_title_from(&note.body)
        } else {
            note.title.clone()
        };
        let task = self.add_task(&note.project, &title, day, Repeat::None, None);
        let id = task.id.clone();
        if let Some(i) = self.task_index(&id) {
            self.tasks[i].notes = note.body.clone();
            self.tasks[i].time = time.map(|t| t.min(24 * 60 - 15));
            self.tasks[i].duration_min = default_duration_min();
        }
        id
    }

    /// Turn a note into a task. Direct children are re-parented to the note's
    /// parent so no sub-notes disappear. Returns the removed note + task id.
    pub fn note_to_task(
        &mut self,
        note_id: &str,
        day: NaiveDate,
        time: Option<u16>,
    ) -> Option<(Note, Id)> {
        let pos = self.notes.iter().position(|n| n.id == note_id)?;
        let note = self.notes.remove(pos);
        for n in &mut self.notes {
            if n.parent.as_deref() == Some(note_id) {
                n.parent = note.parent.clone();
            }
        }
        let task_id = self.task_from_note_data(&note, day, time);
        Some((note, task_id))
    }

    /// Create a task from a note while keeping the note in place (Alt-drag).
    pub fn copy_note_to_task(&mut self, note_id: &str, day: NaiveDate, time: Option<u16>) -> Option<Id> {
        let note = self.notes.iter().find(|n| n.id == note_id)?.clone();
        Some(self.task_from_note_data(&note, day, time))
    }

    /// Turn a task into a note (title + description). With `keep_task` the
    /// original task stays (Alt-drag). `project_override` lets a task move to
    /// the project whose notes panel it was dropped on.
    pub fn task_to_note(
        &mut self,
        task_id: &str,
        project_override: Option<&str>,
        keep_task: bool,
    ) -> Option<Note> {
        let task = self.tasks.iter().find(|t| t.id == task_id)?.clone();
        let project = project_override
            .filter(|pid| self.projects.iter().any(|p| p.id == *pid))
            .map(str::to_string)
            .unwrap_or_else(|| task.project.clone());
        let title = if task.title.trim().is_empty() {
            note_title_from(&task.notes)
        } else {
            task.title.clone()
        };
        let note = self.add_note(&project, &title, &task.notes);
        if !keep_task {
            self.delete_task(task_id);
        }
        Some(note)
    }

    /// Capture a thought into a project's notes. If `revisit` is set, also create
    /// a one-off task so the thought resurfaces on the calendar that day.
    pub fn capture(
        &mut self,
        project: &str,
        text: &str,
        revisit: Option<NaiveDate>,
    ) -> (Id, Option<Id>) {
        let text = text.trim();
        let title = note_title_from(text);
        let note = self.add_note(project, &title, text);
        let task = revisit.map(|day| {
            let t = self.add_task(project, &title, day, Repeat::None, None);
            t.id
        });
        (note.id, task)
    }
}

/// A deletion that can be restored with Ctrl+Z (drag-to-trash).
#[derive(Clone)]
pub enum DeleteUndo {
    Task {
        index: usize,
        task: Task,
    },
    Tasks {
        items: Vec<(usize, Task)>,
    },
    Notes {
        label: String,
        items: Vec<(usize, Note)>,
    },
    Project {
        index: usize,
        project: Project,
        tasks: Vec<(usize, Task)>,
        notes: Vec<(usize, Note)>,
    },
    /// Undo an Alt-drag duplicate by removing the created task(s).
    CreatedTask {
        label: String,
        ids: Vec<Id>,
    },
    /// Undo an Alt-drag task-to-note copy by removing the created note(s).
    CreatedNote {
        label: String,
        ids: Vec<Id>,
    },
}

impl DeleteUndo {
    pub fn label(&self) -> String {
        match self {
            DeleteUndo::Task { task, .. } => {
                if task.title.trim().is_empty() {
                    "task".into()
                } else {
                    task.title.clone()
                }
            }
            DeleteUndo::Tasks { items } => {
                if items.len() == 1 {
                    let title = &items[0].1.title;
                    if title.trim().is_empty() {
                        "task".into()
                    } else {
                        title.clone()
                    }
                } else {
                    format!("{} tasks", items.len())
                }
            }
            DeleteUndo::Notes { label, .. } => label.clone(),
            DeleteUndo::Project { project, .. } => project.name.clone(),
            DeleteUndo::CreatedTask { label, .. } => label.clone(),
            DeleteUndo::CreatedNote { label, .. } => label.clone(),
        }
    }

    /// Toast text after applying this undo entry.
    pub fn toast(&self) -> String {
        match self {
            DeleteUndo::CreatedTask { .. } | DeleteUndo::CreatedNote { .. } => {
                format!("Undid duplicate - {}", self.label())
            }
            _ => format!("Restored {}", self.label()),
        }
    }

    pub fn restore(self, db: &mut Db) {
        match self {
            DeleteUndo::Task { index, task } => {
                db.tasks.insert(index.min(db.tasks.len()), task);
            }
            DeleteUndo::Tasks { items } => {
                restore_items(&mut db.tasks, items);
            }
            DeleteUndo::Notes { items, .. } => {
                restore_items(&mut db.notes, items);
            }
            DeleteUndo::Project {
                index,
                mut project,
                tasks,
                notes,
            } => {
                if !db.categories.iter().any(|c| c.id == project.category) {
                    if let Some(c) = db.categories.first() {
                        project.category = c.id.clone();
                    }
                }
                db.projects.insert(index.min(db.projects.len()), project);
                restore_items(&mut db.tasks, tasks);
                restore_items(&mut db.notes, notes);
            }
            DeleteUndo::CreatedTask { ids, .. } => {
                db.tasks.retain(|t| !ids.contains(&t.id));
            }
            DeleteUndo::CreatedNote { ids, .. } => {
                db.notes.retain(|n| !ids.contains(&n.id));
            }
        }
    }
}

fn restore_items<T>(list: &mut Vec<T>, mut items: Vec<(usize, T)>) {
    items.sort_by_key(|(i, _)| *i);
    for (index, item) in items {
        list.insert(index.min(list.len()), item);
    }
}

/// First line of a thought, trimmed to a reasonable note title.
pub fn note_title_from(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .trim_start_matches(['-', '*', '#', ' ']);
    let mut title: String = first.chars().take(46).collect();
    if first.chars().count() > 46 {
        title = title.trim_end().to_string();
        title.push('…');
    }
    if title.is_empty() {
        "Untitled".into()
    } else {
        title
    }
}

/// Find http(s) links in free text (deduplicated, in order).
pub fn extract_links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &text[i..];
        let start = if rest.starts_with("https://") {
            Some(("https://", 8))
        } else if rest.starts_with("http://") {
            Some(("http://", 7))
        } else {
            None
        };
        if let Some((_, scheme_len)) = start {
            let mut end = i + scheme_len;
            for ch in text[end..].chars() {
                if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'' | '`') {
                    break;
                }
                end += ch.len_utf8();
            }
            let mut url = &text[i..end];
            // Strip trailing punctuation that belongs to the sentence.
            while let Some(last) = url.chars().last() {
                if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}') {
                    url = &url[..url.len() - last.len_utf8()];
                } else {
                    break;
                }
            }
            if url.len() > scheme_len && !out.iter().any(|u| u == url) {
                out.push(url.to_string());
            }
            i = end.max(i + 1);
        } else {
            i += rest.chars().next().map(char::len_utf8).unwrap_or(1);
        }
    }
    out
}

/// Directory holding image files for one project.
pub fn project_images_dir(data_dir: &Path, project: &str) -> std::path::PathBuf {
    data_dir.join("images").join(project)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn weekly_repeat_matches_only_selected_days() {
        // 2026-12-14 is a Monday.
        let rule = Repeat::Weekly([true, false, false, true, false, false, false]);
        assert!(rule.matches(d(2026, 12, 14)));
        assert!(rule.matches(d(2026, 12, 17)));
        assert!(!rule.matches(d(2026, 12, 15)));
    }

    #[test]
    fn recurring_task_appears_from_start_and_respects_deadline() {
        let mut task = Task {
            id: "t".into(),
            project: "p".into(),
            title: "Study".into(),
            notes: String::new(),
            start: Some(d(2026, 12, 16)),
            deadline: Some(d(2026, 12, 18)),
            repeat: Repeat::Daily,
            time: None,
            duration_min: default_duration_min(),
            done: false,
            done_on: None,
            done_dates: BTreeSet::new(),
            created: d(2026, 12, 16),
        };
        assert!(!task.appears_on(d(2026, 12, 15)));
        assert!(task.appears_on(d(2026, 12, 16)));
        assert!(task.appears_on(d(2026, 12, 18)));
        assert!(!task.appears_on(d(2026, 12, 19)));

        task.toggle_on(d(2026, 12, 16));
        assert!(task.is_done_on(d(2026, 12, 16)));
        assert!(!task.is_done_on(d(2026, 12, 17)));
        task.toggle_on(d(2026, 12, 16));
        assert!(!task.is_done_on(d(2026, 12, 16)));
    }

    #[test]
    fn weekdays_rule_skips_weekend() {
        // 2026-12-19 is a Saturday, 2026-12-21 Monday.
        assert!(!Repeat::Weekdays.matches(d(2026, 12, 19)));
        assert!(!Repeat::Weekdays.matches(d(2026, 12, 20)));
        assert!(Repeat::Weekdays.matches(d(2026, 12, 21)));
    }

    #[test]
    fn streak_counts_back_from_today_or_yesterday() {
        let mut db = Db::default();
        let p = db.add_project("growth", "Photoshop");
        let mut t = db.add_task(&p.id, "Practice", d(2026, 12, 1), Repeat::Daily, None);
        let idx = db.task_index(&t.id).unwrap();
        for day in [13, 14, 15, 16] {
            db.tasks[idx].done_dates.insert(d(2026, 12, day));
        }
        // Done through today -> 4.
        assert_eq!(db.streak(&p.id, d(2026, 12, 16)), 4);
        // Nothing yet today (17th) but yesterday was done -> streak still alive: 4.
        assert_eq!(db.streak(&p.id, d(2026, 12, 17)), 4);
        // A gap (18th with nothing on 17th) breaks it: 0.
        assert_eq!(db.streak(&p.id, d(2026, 12, 18)), 0);
        // undo one day in the middle
        db.tasks[idx].done_dates.remove(&d(2026, 12, 14));
        assert_eq!(db.streak(&p.id, d(2026, 12, 16)), 2);
        let _ = &mut t;
    }

    #[test]
    fn overdue_only_lists_past_undone_one_offs() {
        let mut db = Db::default();
        let p = db.add_project("projects", "Grad");
        db.add_task(&p.id, "Old", d(2026, 12, 10), Repeat::None, None);
        let done = db.add_task(&p.id, "Finished", d(2026, 12, 10), Repeat::None, None);
        let idx = db.task_index(&done.id).unwrap();
        db.tasks[idx].done = true;
        db.add_task(&p.id, "Today", d(2026, 12, 17), Repeat::None, None);
        db.add_task(&p.id, "Habit", d(2026, 12, 1), Repeat::Daily, None);
        let overdue = db.overdue(d(2026, 12, 17));
        assert_eq!(overdue.len(), 1);
        assert_eq!(overdue[0].title, "Old");
        let _ = &mut db;
    }

    #[test]
    fn capture_creates_note_and_optional_task() {
        let mut db = Db::default();
        let p = db.add_project("projects", "Business");
        let (note, task) = db.capture(&p.id, "Idea: sell templates\nmore detail", Some(d(2026, 12, 20)));
        assert!(task.is_some());
        let n = db.notes.iter().find(|n| n.id == note).unwrap();
        assert_eq!(n.title, "Idea: sell templates");
        assert!(n.body.contains("more detail"));
        let task_id = task.unwrap();
        let t = db.tasks.iter().find(|t| t.id == task_id).unwrap();
        assert_eq!(t.start, Some(d(2026, 12, 20)));
        assert_eq!(t.repeat, Repeat::None);
    }

    #[test]
    fn links_are_extracted_and_trimmed() {
        let links = extract_links(
            "see (https://example.com/a?b=1&c=2), and http://foo.org/x. Also https://example.com/a?b=1&c=2 again",
        );
        assert_eq!(
            links,
            vec![
                "https://example.com/a?b=1&c=2".to_string(),
                "http://foo.org/x".to_string()
            ]
        );
    }

    #[test]
    fn one_off_toggle_records_completion_on_the_ticked_day() {
        let mut db = Db::default();
        let p = db.add_project("projects", "Grad");
        let t = db.add_task(&p.id, "Assignment", d(2026, 12, 16), Repeat::None, Some(d(2026, 12, 18)));
        let idx = db.task_index(&t.id).unwrap();
        db.tasks[idx].toggle_on(d(2026, 12, 16));
        assert!(db.tasks[idx].is_done_on(d(2026, 12, 16)));
        assert_eq!(db.tasks[idx].done_on, Some(d(2026, 12, 16)));
        assert_eq!(db.completions_on(&p.id, d(2026, 12, 16)), 1);
        db.tasks[idx].toggle_on(d(2026, 12, 16));
        assert!(!db.tasks[idx].done);
        assert_eq!(db.tasks[idx].done_on, None);
        assert_eq!(db.completions_on(&p.id, d(2026, 12, 16)), 0);
    }

    #[test]
    fn deadlines_on_lists_only_tasks_not_planned_that_day() {
        let mut db = Db::default();
        let p = db.add_project("projects", "Grad");
        db.add_task(&p.id, "Planned & due", d(2026, 12, 18), Repeat::None, Some(d(2026, 12, 18)));
        db.add_task(&p.id, "Due only", d(2026, 12, 16), Repeat::None, Some(d(2026, 12, 18)));
        let due: Vec<&str> = db.deadlines_on(d(2026, 12, 18)).iter().map(|t| t.title.as_str()).collect();
        assert_eq!(due, vec!["Due only"]);
    }

    #[test]
    fn save_and_load_roundtrip_preserves_everything() {
        let dir = std::env::temp_dir().join(format!("trellis-test-{}", new_id()));
        let mut db = Db::default();
        let p = db.add_project("health", "Gym");
        let t = db.add_task(&p.id, "Lift", d(2026, 12, 14), Repeat::Weekly([true, false, true, false, true, false, false]), None);
        let idx = db.task_index(&t.id).unwrap();
        db.tasks[idx].toggle_on(d(2026, 12, 16));
        db.capture(&p.id, "Try the new routine\nlink https://example.com", Some(d(2026, 12, 19)));
        db.save(&dir).unwrap();
        let back = Db::load(&dir);
        assert_eq!(back.projects.len(), 1);
        assert_eq!(back.tasks.len(), 2);
        assert!(back.tasks[idx].is_done_on(d(2026, 12, 16)));
        assert_eq!(back.notes[0].title, "Try the new routine");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn month_shifting_clamps_day() {
        assert_eq!(shift_months(d(2026, 1, 31), 1), d(2026, 2, 28));
        assert_eq!(shift_months(d(2026, 3, 31), -1), d(2026, 2, 28));
        assert_eq!(shift_months(d(2026, 12, 15), 1), d(2027, 1, 15));
        assert_eq!(week_start(d(2026, 12, 17)), d(2026, 12, 14));
    }

    #[test]
    fn notes_are_sorted_newest_first_per_project() {
        let mut db = Db::default();
        let a = db.add_project("projects", "A");
        let b = db.add_project("projects", "B");
        db.add_note(&a.id, "first", "");
        db.add_note(&b.id, "other", "");
        db.add_note(&a.id, "second", "");
        let idxs = db.notes_for(&a.id);
        let titles: Vec<&str> = idxs.iter().map(|i| db.notes[*i].title.as_str()).collect();
        assert_eq!(titles, vec!["second", "first"]);
    }

    #[test]
    fn subnotes_nest_and_delete_with_their_parent() {
        let mut db = Db::default();
        let p = db.add_project("projects", "A");
        let parent = db.add_note(&p.id, "Parent", "");
        let child = db.add_subnote(&parent.id, "Child", "details").unwrap();
        let grand = db.add_subnote(&child.id, "Grandchild", "").unwrap();
        let root_titles: Vec<&str> = db
            .root_notes_for(&p.id)
            .iter()
            .map(|&i| db.notes[i].title.as_str())
            .collect();
        assert_eq!(root_titles, vec!["Parent"]);
        assert_eq!(
            db.child_notes_for(&p.id, &parent.id)
                .iter()
                .map(|&i| db.notes[i].id.as_str())
                .collect::<Vec<_>>(),
            vec![child.id.as_str()]
        );
        let removed = db.delete_note(&parent.id);
        assert_eq!(removed.len(), 3);
        assert!(removed.iter().any(|n| n.id == grand.id));
        assert!(db.notes.is_empty());
    }

    #[test]
    fn note_becomes_task_with_description_and_reparents_children() {
        let mut db = Db::default();
        let p = db.add_project("projects", "A");
        let note = db.add_note(&p.id, "Write intro", "First paragraph\nSecond paragraph");
        let sub = db.add_subnote(&note.id, "Refs", "").unwrap();
        let (removed, task_id) = db
            .note_to_task(&note.id, d(2026, 12, 20), Some(9 * 60))
            .unwrap();
        assert_eq!(removed.id, note.id);
        let t = db.tasks.iter().find(|t| t.id == task_id).unwrap();
        assert_eq!(t.title, "Write intro");
        assert_eq!(t.notes, "First paragraph\nSecond paragraph");
        assert_eq!(t.start, Some(d(2026, 12, 20)));
        assert_eq!(t.time, Some(540));
        assert_eq!(t.duration_min, 60);
        let sub_after = db.notes.iter().find(|n| n.id == sub.id).unwrap();
        assert_eq!(sub_after.parent, None);
        assert_eq!(
            db.root_notes_for(&p.id)
                .iter()
                .map(|&i| db.notes[i].id.clone())
                .collect::<Vec<_>>(),
            vec![sub.id]
        );
    }

    #[test]
    fn time_helpers_format_and_snap() {
        assert_eq!(format_time(0), "00:00");
        assert_eq!(format_duration(15), "15m");
        assert_eq!(format_duration(45), "45m");
        assert_eq!(format_duration(60), "1h");
        assert_eq!(format_duration(90), "1h 30m");
        assert_eq!(format_duration_compact(90), "1h30");
        assert_eq!(format_duration_compact(30), "30m");
        assert_eq!(format_time(9 * 60 + 30), "09:30");
        assert_eq!(format_time(24 * 60), "24:00");
        assert_eq!(snap_minutes(367.0, 15), 360);
        assert_eq!(snap_minutes(368.0, 15), 375);
    }

    #[test]
    fn old_task_json_gets_time_defaults() {
        // Old task JSON (before time slots) still deserializes; Repeat::None is serialized as "None".
        let task: Task = serde_json::from_str(
            r#"{"id":"t","project":"p","title":"Old","notes":"","start":"2026-12-17","deadline":null,"repeat":"None","done":false,"done_on":null,"done_dates":[],"created":"2026-12-17"}"#,
        )
        .unwrap();
        assert_eq!(task.time, None);
        assert_eq!(task.duration_min, 60);
    }

    #[test]
    fn old_note_json_gets_top_level_parent() {
        let note: Note = serde_json::from_str(
            r#"{"id":"n","project":"p","title":"Old","body":"","images":[],"created":"2026-12-17"}"#,
        )
        .unwrap();
        assert_eq!(note.parent, None);
    }

    #[test]
    fn old_database_categories_are_migrated() {
        let db = parse_db(
            r#"{
              "version": 1,
              "projects": [
                {"id":"p1","name":"Grad","category":"Projects","color":0},
                {"id":"p2","name":"Gym","category":"Health","color":1},
                {"id":"p3","name":"Fun","category":"Side Quests","color":2}
              ],
              "tasks": [],
              "notes": []
            }"#,
        )
        .unwrap();
        assert_eq!(db.version, 2);
        assert_eq!(db.categories.len(), 4);
        assert_eq!(db.category("p1").is_none(), true);
        assert_eq!(db.project("p1").unwrap().category, "projects");
        assert_eq!(db.project("p2").unwrap().category, "health");
        let side = db.category(&db.project("p3").unwrap().category).unwrap();
        assert_eq!(side.name, "Side Quests");
        assert_eq!(db.category("projects").unwrap().name, "Projects");
    }

    #[test]
    fn custom_categories_can_be_added_renamed_and_deleted() {
        let mut db = Db::seed();
        let custom = db.add_category("Side Quests");
        let p = db.add_project(&custom.id, "Dungeon");
        assert_eq!(db.category(&custom.id).unwrap().name, "Side Quests");
        assert!(db.rename_category(&custom.id, "Fun"));
        assert_eq!(db.category(&custom.id).unwrap().name, "Fun");
        assert!(db.delete_category(&custom.id));
        assert!(db.category(&custom.id).is_none());
        assert_eq!(db.project(&p.id).unwrap().category, "projects");
        // Never allow deleting every category.
        let ids: Vec<String> = db.categories.iter().map(|c| c.id.clone()).collect();
        for id in ids.iter().take(ids.len() - 1) {
            assert!(db.delete_category(id));
        }
        let last = db.categories[0].id.clone();
        assert!(!db.delete_category(&last));
        assert_eq!(db.categories.len(), 1);
    }

    #[test]
    fn duplicate_task_resets_completion_and_can_move_day_and_time() {
        let mut db = Db::seed();
        let p = db.add_project("projects", "A");
        let t = db.add_task(&p.id, "Essay", d(2026, 12, 18), Repeat::None, None);
        let i = db.task_index(&t.id).unwrap();
        db.tasks[i].toggle_on(d(2026, 12, 18));
        let copy = db
            .duplicate_task_on(&t.id, Some(d(2026, 12, 19)), Some(Some(10 * 60)))
            .unwrap();
        let c = db.tasks.iter().find(|x| x.id == copy).unwrap();
        assert_eq!(c.title, "Essay");
        assert_eq!(c.start, Some(d(2026, 12, 19)));
        assert_eq!(c.time, Some(600));
        assert!(!c.done);
        assert_eq!(c.done_on, None);
        assert!(db.tasks.iter().find(|x| x.id == t.id).unwrap().done);
        assert_eq!(db.tasks.len(), 2);
    }

    #[test]
    fn task_and_note_convert_both_ways_with_copy_option() {
        let mut db = Db::seed();
        let p = db.add_project("projects", "A");
        let q = db.add_project("growth", "B");
        let t = db.add_task(&p.id, "Plan", d(2026, 12, 18), Repeat::None, None);
        let i = db.task_index(&t.id).unwrap();
        db.tasks[i].notes = "Step one\nStep two".into();
        // Alt copy to notes keeps the task.
        let note = db.task_to_note(&t.id, Some(&q.id), true).unwrap();
        assert_eq!(note.project, q.id);
        assert_eq!(note.title, "Plan");
        assert_eq!(note.body, "Step one\nStep two");
        assert!(db.task_index(&t.id).is_some());
        // Moving the task into a note removes the task.
        let moved = db.task_to_note(&t.id, None, false).unwrap();
        assert_eq!(moved.title, "Plan");
        assert!(db.task_index(&t.id).is_none());
        // Copying a note to a task keeps the note.
        let copied = db
            .copy_note_to_task(&note.id, d(2026, 12, 20), Some(9 * 60))
            .unwrap();
        let ct = db.tasks.iter().find(|x| x.id == copied).unwrap();
        assert_eq!(ct.notes, "Step one\nStep two");
        assert_eq!(ct.time, Some(540));
        assert!(db.notes.iter().any(|n| n.id == note.id));
        // Moving a note removes only that note (children survive).
        let note2 = db.add_note(&p.id, "Parent", "body");
        let child = db.add_subnote(&note2.id, "Child", "").unwrap();
        let (removed, made) = db
            .note_to_task(&note2.id, d(2026, 12, 21), None)
            .unwrap();
        assert_eq!(removed.id, note2.id);
        assert!(db.tasks.iter().any(|x| x.id == made));
        assert_eq!(db.notes.iter().find(|n| n.id == child.id).unwrap().parent, None);
    }

    #[test]
    fn trash_deletions_restore_exact_state_with_undo() {
        let mut db = Db::seed();
        let p1 = db.add_project("projects", "P1");
        let p2 = db.add_project("growth", "P2");
        let cat = db.add_category("Custom");
        let pc = db.add_project(&cat.id, "PC");
        let t1 = db.add_task(&p1.id, "T1", d(2026, 12, 18), Repeat::None, None);
        let t2 = db.add_task(&p2.id, "T2", d(2026, 12, 19), Repeat::Daily, None);
        let t3 = db.add_task(&pc.id, "T3", d(2026, 12, 20), Repeat::None, None);
        let n1 = db.add_note(&p1.id, "N1", "body");
        let n2 = db.add_subnote(&n1.id, "N2", "child").unwrap();
        let n3 = db.add_note(&p2.id, "N3", "other");
        let _ = (t1, t2, t3, n2, n3);
        db.tasks[0].toggle_on(d(2026, 12, 18));

        // Task undo, including its original position and completion state.
        let before = serde_json::to_value(&db.tasks).unwrap();
        let tid = db.tasks[1].id.clone();
        let undo = db.take_task(&tid).unwrap();
        assert_eq!(db.tasks.len(), 2);
        undo.restore(&mut db);
        assert_eq!(serde_json::to_value(&db.tasks).unwrap(), before);

        // Note subtree undo gives back all descendants in their original order.
        let before = serde_json::to_value(&db.notes).unwrap();
        let undo = db.take_notes(&n1.id).unwrap();
        assert_eq!(db.notes.len(), 1);
        assert_eq!(undo.label(), "N1");
        undo.restore(&mut db);
        assert_eq!(serde_json::to_value(&db.notes).unwrap(), before);

        // Project undo restores project, its tasks, and its notes in order.
        let before_projects = serde_json::to_value(&db.projects).unwrap();
        let before_tasks = serde_json::to_value(&db.tasks).unwrap();
        let before_notes = serde_json::to_value(&db.notes).unwrap();
        let undo = db.take_project(&p1.id).unwrap();
        assert!(db.project(&p1.id).is_none());
        assert!(db.tasks.iter().all(|t| t.project != p1.id));
        assert!(db.notes.iter().all(|n| n.project != p1.id));
        undo.restore(&mut db);
        assert_eq!(serde_json::to_value(&db.projects).unwrap(), before_projects);
        assert_eq!(serde_json::to_value(&db.tasks).unwrap(), before_tasks);
        assert_eq!(serde_json::to_value(&db.notes).unwrap(), before_notes);
    }

    #[test]
    fn categories_projects_tasks_and_notes_can_be_reordered() {
        let mut db = Db::seed();
        let cats: Vec<Id> = db.categories.iter().map(|c| c.id.clone()).collect();
        assert!(db.move_category_relative(&cats[2], &cats[0], false));
        let names: Vec<&str> = db.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Health", "Projects", "Growth"]);

        let p1 = db.add_project("projects", "P1");
        let p2 = db.add_project("projects", "P2");
        let p3 = db.add_project("growth", "P3");
        assert!(db.move_project_relative(&p1.id, &p2.id, true));
        let order: Vec<&str> = db
            .projects
            .iter()
            .filter(|p| p.category == "projects")
            .map(|p| p.name.as_str())
            .collect();
        assert!(order.ends_with(&["P2", "P1"]));
        // Move P3 next to P2: it adopts the Projects category.
        assert!(db.move_project_relative(&p3.id, &p2.id, false));
        assert_eq!(db.project(&p3.id).unwrap().category, "projects");
        let order: Vec<&str> = db
            .projects
            .iter()
            .filter(|p| p.category == "projects")
            .map(|p| p.name.as_str())
            .collect();
        let i3 = order.iter().position(|x| *x == "P3").unwrap();
        let i2 = order.iter().position(|x| *x == "P2").unwrap();
        assert!(i3 < i2);

        let t1 = db.add_task(&p1.id, "T1", d(2026, 12, 18), Repeat::None, None);
        let t2 = db.add_task(&p1.id, "T2", d(2026, 12, 18), Repeat::None, None);
        let t3 = db.add_task(&p1.id, "T3", d(2026, 12, 18), Repeat::None, None);
        assert!(db.move_task_relative(&t3.id, &t1.id, false));
        let ids: Vec<&Id> = db.tasks.iter().map(|t| &t.id).collect();
        let a = ids.iter().position(|x| *x == &t3.id).unwrap();
        let b = ids.iter().position(|x| *x == &t1.id).unwrap();
        assert!(a < b);
        let _ = t2;

        // Unscheduled task lands at the top of its project's task list.
        let u = db.add_unscheduled_task(&p2.id, "Unscheduled");
        assert_eq!(u.start, None);
        let first_p2 = db.tasks.iter().find(|t| t.project == p2.id).unwrap();
        assert_eq!(first_p2.id, u.id);

        // Notes reorder within siblings in visual (newest-first) order.
        let n1 = db.add_note(&p1.id, "N1", "");
        let n2 = db.add_note(&p1.id, "N2", "");
        let n3 = db.add_note(&p1.id, "N3", "");
        let titles = |db: &Db| -> Vec<String> {
            db.root_notes_for(&p1.id)
                .iter()
                .map(|&i| db.notes[i].title.clone())
                .collect()
        };
        assert_eq!(titles(&db), vec!["N3", "N2", "N1"]);
        assert!(db.move_note_relative(&n1.id, &n3.id, false));
        assert_eq!(titles(&db), vec!["N1", "N3", "N2"]);
        assert!(db.move_note_relative(&n1.id, &n2.id, true));
        assert_eq!(titles(&db), vec!["N3", "N2", "N1"]);
        // Child notes reorder among themselves without touching root notes.
        let c1 = db.add_subnote(&n3.id, "C1", "").unwrap();
        let c2 = db.add_subnote(&n3.id, "C2", "").unwrap();
        assert!(db.move_note_relative(&c1.id, &c2.id, false));
        let child_titles: Vec<String> = db
            .child_notes_for(&p1.id, &n3.id)
            .iter()
            .map(|&i| db.notes[i].title.clone())
            .collect();
        assert_eq!(child_titles, vec!["C1", "C2"]);
        // Cannot reorder across levels.
        assert!(!db.move_note_relative(&c1.id, &n1.id, false));
    }

    #[test]
    fn multi_task_delete_restores_original_order() {
        let mut db = Db::seed();
        let p = db.add_project("projects", "A");
        let t1 = db.add_task(&p.id, "One", d(2026, 12, 18), Repeat::None, None);
        let _t2 = db.add_task(&p.id, "Two", d(2026, 12, 18), Repeat::None, None);
        let t3 = db.add_task(&p.id, "Three", d(2026, 12, 18), Repeat::None, None);
        let before: Vec<Id> = db.tasks.iter().map(|t| t.id.clone()).collect();
        let undo = db.take_tasks(&[t1.id.clone(), t3.id.clone()]).unwrap();
        assert_eq!(db.tasks.iter().filter(|t| t.project == p.id).count(), 1);
        undo.restore(&mut db);
        assert_eq!(db.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), before);
    }

    #[test]
    fn undo_created_task_and_note_removes_duplicates() {
        let mut db = Db::seed();
        let p = db.add_project("projects", "A");
        let t = db.add_task(&p.id, "Original", d(2026, 12, 18), Repeat::None, None);
        let copy = db
            .duplicate_task_on(&t.id, Some(d(2026, 12, 19)), None)
            .unwrap();
        assert!(db.task_index(&copy).is_some());
        let undo = DeleteUndo::CreatedTask {
            label: "Original".into(),
            ids: vec![copy.clone()],
        };
        assert_eq!(undo.toast(), "Undid duplicate - Original");
        undo.restore(&mut db);
        assert!(db.task_index(&copy).is_none());
        assert!(db.task_index(&t.id).is_some());

        let note = db.task_to_note(&t.id, None, true).unwrap();
        assert!(db.notes.iter().any(|n| n.id == note.id));
        let undo = DeleteUndo::CreatedNote {
            label: note.title.clone(),
            ids: vec![note.id.clone()],
        };
        assert!(undo.toast().starts_with("Undid duplicate"));
        undo.restore(&mut db);
        assert!(db.notes.iter().all(|n| n.id != note.id));
        assert!(db.task_index(&t.id).is_some());
    }
}
