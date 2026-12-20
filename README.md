<p align="center"><img src="assets/icon.png" width="112" alt="Trellis icon"></p>

# Trellis

A calm, local-only desktop planner for when too many projects are floating around at once.
Built with Rust + [egui](https://github.com/emilk/egui) — a single small executable, no account, no server, no cloud.

![Trellis main window](docs/screenshot.png)

## What it does

- **Customizable categories + projects** – start with *Projects*, *Growth* and *Health*, then add your own categories (`+ New category`), double-click a category name to rename it, or delete one (its projects move to the first remaining category). Seven starter projects are created on first launch; rename, move between categories (drag a project onto any category, or use the dropdown), or delete any of them. Drag a category grip or a project row to reorder; drop a project on another project to insert it there (even across categories). Order is saved.
- **Calendar you can drag on** – *Day*, *Week* and *Month* views. Week view lists tasks vertically under each day in smooth scrollable sections and keeps scrolling in both directions (earlier and later weeks) so you can reach any day without switching weeks. Clicking a day only selects it for the checklist below and never scrolls or switches views; double-clicking a day opens its full Day view. Today's card is marked with a soft red highlight. Mark any task done straight from its calendar chip, click a task for its floating details popup, or drag tasks between days.
- **Project tab tasks** - every project panel has a TASKS list and an *Add a task to this project...* field. New tasks start unscheduled at the top of the project list; drag one onto a calendar day or the Day timeline to give it a day/time slot. Click a project task for its popup, tick it there, or drag it to the notes panel to turn it into a note.
- **Drag to reorder anything** - drag category grips to reorder categories, drag projects to reorder within/across categories, drag task chips in Week view or rows in the Day checklist/project TASKS list to reorder them (and relocate to that day when dropped on another day's task), and drag a note grip onto a sibling note to reorder notes. A line shows where the item will land.
- **Day timeline** - an hourly grid (06:00-24:00) with small 15-minute ruler ticks and clearer 30-minute halfway markers. Drag over an empty area to select a slot and create a task directly in it (title + project composer opens with the time and duration filled in). Drag blocks to move, drag the bottom edge handle to resize (decided from the press point, so moving and resizing never swap by accident). Ctrl+scroll zooms the timeline; the zoom HUD fades away after you stop, and Ctrl+0 (or the HUD) returns to 100%.
- **Collapsible day checklist** - click the chevron in the selected-day panel header to tuck the checklist into a single title line (with its done count), giving the calendar the whole window; click that line to expand it again. Drag the splitter between them to resize the expanded panel.
- **Task popup** - click any task (calendar chip, Day block, project task row, or checklist row) once to open its floating editor with title, description, project, planned day, deadline, repeat rule, time slot, Done/Delete, and an `X`. It stays open while you pick from its dropdowns/date picker, and closes on `X`, `Esc`, or clicking away outside those controls.
- **Duration at a glance** - every timed task shows its allocated time as a badge (`30m`, `1h 30m`, ...): right-aligned on Day timeline blocks (replacing the redundant clock range), in Week chips (`09:00 - 1h 30m`), compact in Month chips (`1h30`), and in the Day checklist / project task rows. The Day timeline keeps short blocks at a readable minimum height so 15/30/45-minute tasks still show their title and duration.
- **Nested notes + focus mode** – notes can contain sub-notes (`+ Subnote`), collapsed with the chevron. Click the maximize icon in the project panel to give the project the whole window while writing (*Back to planner* or `Esc` returns). Drag the grip on any note onto a calendar day or the Day timeline to turn it into a task with the note body as its description. Drag a task from the calendar or checklist onto the notes panel to turn it back into a note.
- **Alt-drag to duplicate** – hold `Alt` while dragging tasks or notes: drag a task to another day/time to copy it, drop a note on the calendar to create a task while keeping the note, or drop a task on notes to create a note while keeping the task. The drag ghost shows a `Copy` badge. Project category moves are still moves.
- **Drag to trash + Ctrl+Z undo** – drag any project, task (calendar chip, Day block, checklist row, or project task row), or note onto the trash zone at the bottom of the sidebar to delete it. Ctrl+click several tasks to select them (they get an accent outline) and drag any of them to the trash to delete the whole group in one go. Press `Ctrl+Z` to restore the last deleted item or group, or to undo the last Alt-drag duplicate (multiple actions can be undone in order).
- **Planned day vs. deadline** – a task can be *worked on* Wednesday and *due* Friday. The planned day puts it on the calendar; the deadline is a separate, clickable badge. Tasks whose planned day has passed collect in an **Overdue** list with one-click *Today* / *Tomorrow* buttons, and tasks due on a day you didn't plan them for appear in **Due**.
- **Repeating habits with streaks** – *Daily*, *Weekdays*, or *Weekly* on chosen days (e.g. gym Mon/Wed/Fri). Tick it off today; it comes back tomorrow. Each tick is stored per date, so streaks and history are real.
- **Progress that keeps you going** – for every project: *this week* (done vs. planned), current *streak*, and a 14-day activity strip. The top bar shows today's done/planned across all projects.
- **Project notes** – each project has its own nested notes with an editable title and body. Any `http(s)://` link in a note becomes clickable: it opens in a side panel with *Open in browser* and *Copy link*. Click a note and press **Ctrl+V** to attach a screenshot from the clipboard – the image is copied into that project's data folder (never an external path), shown as a thumbnail, and opens in a preview with *Remove image*.
- **Capture inbox** – a small box at the top of the sidebar for whatever is in your head. Pick the project it belongs to, hit *Save* (or `Ctrl+Enter`), and it lands in that project's notes. Optionally pick *Revisit* → *Work on …* and it also becomes a task on that day. If "graduate" is on your mind, capture it and schedule it for your next free slot.
- **Local-first and safe** – everything lives in one folder on your machine. Changes auto-save ~0.35 s after you stop editing (and on close) using an atomic write. If `db.json` is ever unreadable it is kept as `db.corrupt.json` instead of being overwritten.

### Why these choices

| Feature | Why it helps |
| --- | --- |
| Capture box → notes | Gets ideas out of your head in seconds, so they stop competing for attention. |
| Planned day ≠ deadline | Removes the "I'll just do it the day it's due" trap; you decide *when* to work on it and still see the hard date. |
| Habits with streaks | Small daily wins that have to be repeated, not a 40-item list that resets every morning. |
| Weekly progress + 14-day strip | Shows effort on long projects like a thesis even when nothing feels "finished" yet. |

## Install & run

### Prebuilt binary

Grab `trellis.exe` from the [Releases](https://github.com/zeyad-shaban/trellis/releases) page and run it. No installer, no dependencies.

### Build from source

Requires a recent stable Rust toolchain (`cargo`).

```sh
git clone https://github.com/zeyad-shaban/trellis.git
cd trellis
cargo run --release
```

The executable is `target/release/trellis.exe` (Windows) or `target/release/trellis` (macOS/Linux).
The code is primarily tested on Windows 10/11; it only uses cross-platform eframe/wgpu, `chrono`, `serde`, and `arboard`.

## Using it

1. **Add a task** — click a day in the calendar, type in *Add a task for …* at the bottom of the day panel, pick the project, repeat rule and (optionally) a deadline, then press `Enter` or *Add*.
2. **Check it off** — click the checkbox in the day panel or straight on a calendar chip. Repeating habits get a streak toast; the first tick on a project also lights up a small dot next to the project in the sidebar.
3. **Reschedule / create in a slot** - drag a task from a calendar chip, project task list, or checklist row onto another day in Week/Month, or onto the Day timeline to set its time. In Day view, drag over an empty area of the timeline to select a slot and add a task directly in it. Drag a time block to move it, or its bottom edge handle to resize it (15-minute snapping). Press `Esc` mid-drag to cancel.
4. **Task details popup** - click a task once (chip, Day block, project task row, or checklist row) to open the floating editor; close it with `X`, `Esc`, or by clicking elsewhere. Use Ctrl+click on tasks to toggle a multi-selection (outline), then drag any selected task to the trash to delete them together.
5. **Open a project + add tasks there**  — click its name in the sidebar to see its tasks, notes and progress. Type in *Add a task to this project...* to add an unscheduled task, then drag it onto any calendar day or the Day timeline to schedule it. Click the maximize icon in the project panel to focus on that project; click *Back to planner* or press `Esc` to return. Click the name again (or `×` / `Esc`) to close the panel.
6. **Reorder anything** - drag the grip on a category header or a project row in the sidebar (drop on a project row to insert before/after it), drag task chips in Week view or rows in the Day checklist/project TASKS list (an insertion line appears), and drag a note grip onto a sibling note to reorder notes. To reschedule instead, drop a task on an empty part of a day or on the Day timeline.
7. **Nest notes + convert both ways** — click *+ Subnote* on any note to nest it. Drag a note's grip onto a calendar day or the Day timeline to turn it into a task (its body becomes the task description). Drag a task onto the notes panel to turn it into a note. Hold `Alt` while dropping to copy instead of move.
8. **Manage categories** — click *+ New category* at the bottom of the sidebar, double-click a category name to rename it, click its `×` twice to delete it, drag its grip to reorder it, and drag projects between categories or next to each other to reorder. Categories are stored in `db.json`; older databases migrate automatically.
9. **Delete with undo** — drag a project (sidebar), task (calendar chip, Day block, checklist row, or project task row), or note onto **Drag here to delete** at the bottom of the sidebar. Ctrl+click tasks first to select several and drag any of them to the trash zone to delete the selection together. Press `Ctrl+Z` to restore what was deleted, or to remove the last copy made with `Alt`-drag.
10. **Capture** — type into the *Capture* box, choose the destination project, and optionally click *Revisit…* to schedule a task for a day. It is saved to the project's notes; the scheduled task appears on the calendar.

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| `←` `→` / `↑` `↓` | Move the selected day by one day / one week (or one day in Day view) when not typing |
| `Enter` | Submit the new-task field |
| `Ctrl+Enter` | Save the capture box |
| `Ctrl+V` | With an image on the clipboard: attach it to the focused note (or a new *Screenshot* note) of the open project |
| `Esc` | Close the date picker, image preview, link view, task popup, new-slot composer, drag, focus mode, or the project panel |
| `Alt` + drag | Duplicate tasks or notes instead of moving them (tasks ↔ calendar, task ↔ note, note → task) |
| `Ctrl+Z` | Restore the last item deleted via trash, or undo the last Alt-drag duplicate (works multiple times, when not typing in a text field) |
| `Ctrl+scroll` | Zoom the calendar (Day hour slots, Week/Month chips); a brief zoom HUD shows the percentage and fades out when you stop |
| `Ctrl+0` | Reset calendar zoom to 100% |

## Where your data lives

| | |
| --- | --- |
| Windows | `%APPDATA%\Trellis\db.json` and `%APPDATA%\Trellis\images\<project-id>\*.png` |
| macOS | `~/Library/Application Support/Trellis/` |
| Linux | `~/.local/share/Trellis/` |

`db.json` is a plain, readable JSON file with your categories, projects, tasks and notes. Old v1 databases (fixed category names) are migrated automatically on load. Back up that folder and you've backed up everything.

Set `TRELLIS_DATA_DIR=/some/folder` to use a different data folder (handy for testing or a portable setup on a USB stick).

## Development

```sh
cargo test            # pure scheduling / streak / capture / persistence logic
cargo build --release
```

Handy environment variables for demos and UI checks (all optional):

| Variable | Effect |
| --- | --- |
| `TRELLIS_DATA_DIR` | Use a different data folder instead of the default one. |
| `TRELLIS_DEMO=1` | On a fresh data folder, fill it with relative-to-today sample data and open the "Grad project" panel. |
| `TRELLIS_SCREENSHOT=out.png` | Save the rendered window to a PNG and exit (used to regenerate `docs/screenshot.png`). |

Source layout:

- `src/model.rs` — data types, scheduling rules, streaks, progress, capture, persistence, unit tests
- `src/main.rs` — app state, top bar, layout, save logic
- `src/calendar.rs` – scrollable vertical week agenda + month grid + chips + double-click-to-day
- `src/day_view.rs` – Day timeline: time blocks, drag to move / resize, time snapping, Alt-copy
- `src/day.rs` – selected-day checklist, draggable task rows, floating task popup, add-task form
- `src/sidebar.rs` — capture card + customizable categories + project list + drag-to-delete trash zone
- `src/notes.rs` – nested notes, link view, screenshot paste + preview, project focus mode
- `src/overlay.rs` — date picker, drag ghost/drop, toasts, keyboard shortcuts
- `src/widgets.rs`, `src/theme.rs` — hand-drawn widgets and the dark palette

## License

[MIT](LICENSE)
