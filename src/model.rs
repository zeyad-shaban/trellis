//! Data model + persistence + all scheduling / progress logic.
//! Pure logic lives here (no egui) so it can be unit tested.

use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub type Id = String;

pub const DB_FILE: &str = "db.json";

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

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Projects,
    Growth,
    Health,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Projects, Category::Growth, Category::Health];

    pub fn label(self) -> &'static str {
        match self {
            Category::Projects => "Projects",
            Category::Growth => "Growth",
            Category::Health => "Health",
        }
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
    pub category: Category,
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
    pub projects: Vec<Project>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for Db {
    fn default() -> Self {
        Self {
            version: 1,
            projects: Vec::new(),
            tasks: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl Db {
    pub fn seed() -> Self {
        let mut db = Db::default();
        let seeds: [(Category, &str, u8); 7] = [
            (Category::Projects, "Grad project", 0),
            (Category::Projects, "Business", 1),
            (Category::Projects, "Games", 2),
            (Category::Growth, "Learn Photoshop", 3),
            (Category::Growth, "Reading", 4),
            (Category::Health, "Meds", 5),
            (Category::Health, "Gym", 6),
        ];
        for (category, name, color) in seeds {
            db.projects.push(Project {
                id: new_id(),
                name: name.to_string(),
                category,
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

        db
    }

    pub fn load(dir: &Path) -> Self {
        let path = dir.join(DB_FILE);
        if let Ok(text) = fs::read_to_string(&path) {
            match serde_json::from_str::<Db>(&text) {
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

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: &str) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn task_index(&self, id: &str) -> Option<usize> {
        self.tasks.iter().position(|t| t.id == id)
    }

    pub fn add_project(&mut self, category: Category, name: &str) -> Project {
        let color = (self.projects.len() % 8) as u8;
        let project = Project {
            id: new_id(),
            name: name.trim().to_string(),
            category,
            color,
            created: today(),
        };
        self.projects.push(project.clone());
        project
    }

    pub fn delete_project(&mut self, id: &str) {
        self.projects.retain(|p| p.id != id);
        self.tasks.retain(|t| t.project != id);
        self.notes.retain(|n| n.project != id);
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
            done: false,
            done_on: None,
            done_dates: BTreeSet::new(),
            created: today(),
        };
        self.tasks.push(task.clone());
        task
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

    pub fn add_note(&mut self, project: &str, title: &str, body: &str) -> Note {
        let note = Note {
            id: new_id(),
            project: project.to_string(),
            title: title.trim().to_string(),
            body: body.to_string(),
            images: Vec::new(),
            created: today(),
        };
        self.notes.push(note.clone());
        note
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
        let p = db.add_project(Category::Growth, "Photoshop");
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
        let p = db.add_project(Category::Projects, "Grad");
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
        let p = db.add_project(Category::Projects, "Business");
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
        let p = db.add_project(Category::Projects, "Grad");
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
        let p = db.add_project(Category::Projects, "Grad");
        db.add_task(&p.id, "Planned & due", d(2026, 12, 18), Repeat::None, Some(d(2026, 12, 18)));
        db.add_task(&p.id, "Due only", d(2026, 12, 16), Repeat::None, Some(d(2026, 12, 18)));
        let due: Vec<&str> = db.deadlines_on(d(2026, 12, 18)).iter().map(|t| t.title.as_str()).collect();
        assert_eq!(due, vec!["Due only"]);
    }

    #[test]
    fn save_and_load_roundtrip_preserves_everything() {
        let dir = std::env::temp_dir().join(format!("trellis-test-{}", new_id()));
        let mut db = Db::default();
        let p = db.add_project(Category::Health, "Gym");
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
        let a = db.add_project(Category::Projects, "A");
        let b = db.add_project(Category::Projects, "B");
        db.add_note(&a.id, "first", "");
        db.add_note(&b.id, "other", "");
        db.add_note(&a.id, "second", "");
        let idxs = db.notes_for(&a.id);
        let titles: Vec<&str> = idxs.iter().map(|i| db.notes[*i].title.as_str()).collect();
        assert_eq!(titles, vec!["second", "first"]);
    }
}
