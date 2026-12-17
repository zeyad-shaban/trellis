<p align="center"><img src="assets/icon.png" width="112" alt="Trellis icon"></p>

# Trellis

A calm, local-only desktop planner for when too many projects are floating around at once.
Built with Rust + [egui](https://github.com/emilk/egui) — a single small executable, no account, no server, no cloud.

![Trellis main window](docs/screenshot.png)

## What it does

- **Projects in three buckets** — *Projects* (grad/thesis, business, games…), *Growth* (Photoshop, reading…), *Health* (meds, gym…). Seven starter projects are created on first launch; rename, move between categories, or delete any of them.
- **Calendar you can drag on** — Week view (one agenda row per day) and Month view. Drag any one-off task chip from one day to another to reschedule it. Repeating habits stay put.
- **Planned day vs. deadline** — a task can be *worked on* Wednesday and *due* Friday. The planned day puts it on the calendar; the deadline is a separate, clickable badge. Tasks whose planned day has passed collect in an **Overdue** list with one-click *Today* / *Tomorrow* buttons, and tasks due on a day you didn't plan them for appear in **Due**.
- **Repeating habits with streaks** — *Daily*, *Weekdays*, or *Weekly* on chosen days (e.g. gym Mon/Wed/Fri). Tick it off today; it comes back tomorrow. Each tick is stored per date, so streaks and history are real.
- **Progress that keeps you going** — for every project: *this week* (done vs. planned), current *streak*, and a 14-day activity strip. The top bar shows today's done/planned across all projects.
- **Project notes** — each project has its own notes with an editable title and body. Any `http(s)://` link in a note becomes clickable: it opens in a side panel with *Open in browser* and *Copy link*. Click a note and press **Ctrl+V** to attach a screenshot from the clipboard — the image is copied into that project's data folder (never an external path), shown as a thumbnail, and opens in a preview with *Remove image*.
- **Capture inbox** — a small box at the top of the sidebar for whatever is in your head. Pick the project it belongs to, hit *Save* (or `Ctrl+Enter`), and it lands in that project's notes. Optionally pick *Revisit* → *Work on …* and it also becomes a task on that day. If "graduate" is on your mind, capture it and schedule it for your next free slot.
- **Local-first and safe** — everything lives in one folder on your machine. Changes auto-save ~0.35 s after you stop editing (and on close) using an atomic write. If `db.json` is ever unreadable it is kept as `db.corrupt.json` instead of being overwritten.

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
2. **Check it off** — click the checkbox in the day panel. Repeating habits get a streak toast; the first tick on a project also lights up a small dot next to the project in the sidebar.
3. **Reschedule** — drag a chip from one day to another in Week or Month view (press `Esc` mid-drag to cancel).
4. **Edit** — click *Edit* on a planned row to change its title, details, project, planned day, deadline or repeat rule, or to delete it.
5. **Open a project** — click its name in the sidebar to see its notes and progress. Click the name again (or `×` / `Esc`) to close the panel.
6. **Capture** — type into the *Capture* box, choose the destination project, and optionally click *Revisit…* to schedule a task for a day. It is saved to the project's notes; the scheduled task appears on the calendar.

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| `←` `→` / `↑` `↓` | Move the selected day by one day / one week (when not typing) |
| `Enter` | Submit the new-task field |
| `Ctrl+Enter` | Save the capture box |
| `Ctrl+V` | With an image on the clipboard: attach it to the focused note (or a new *Screenshot* note) of the open project |
| `Esc` | Close the date picker, image preview, link view, editor, drag, or the project panel |

## Where your data lives

| | |
| --- | --- |
| Windows | `%APPDATA%\Trellis\db.json` and `%APPDATA%\Trellis\images\<project-id>\*.png` |
| macOS | `~/Library/Application Support/Trellis/` |
| Linux | `~/.local/share/Trellis/` |

`db.json` is a plain, readable JSON file with your projects, tasks and notes. Back up that folder and you've backed up everything.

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
- `src/calendar.rs` — week agenda + month grid + chips
- `src/day.rs` — selected-day checklist, inline editor, add-task form
- `src/sidebar.rs` — capture card + project list
- `src/notes.rs` — notes, link view, screenshot paste + preview
- `src/overlay.rs` — date picker, drag ghost/drop, toasts, keyboard shortcuts
- `src/widgets.rs`, `src/theme.rs` — hand-drawn widgets and the dark palette

## License

[MIT](LICENSE)
