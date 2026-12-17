//! Right-hand panel: project details, progress, notes with links + pasted screenshots.

use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use crate::{TrellisApp, domain_of, friendly_date, now_time, short_link, texture_for};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, Ui, vec2,
};

impl TrellisApp {
    pub fn right_panel(&mut self, ui: &mut Ui) {
        let Some(pid) = self.selected_project.clone() else {
            return;
        };
        let Some(pidx) = self.db.projects.iter().position(|p| p.id == pid) else {
            self.selected_project = None;
            return;
        };

        if let Some(url) = self.link_view.clone() {
            self.link_view_ui(ui, &url);
            return;
        }

        let today = today();
        let color = project_color(self.db.projects[pidx].color);

        // ----- header -----
        ui.horizontal(|ui| {
            ui.label(RichText::new("PROJECT").size(10.5).strong().color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if text_button(ui, "×", MUTED, 16.0)
                    .on_hover_text("Close notes")
                    .clicked()
                {
                    self.selected_project = None;
                    self.editing = None;
                    self.confirm_delete = None;
                }
            });
        });

        let name_resp = ui.add(
            egui::TextEdit::singleline(&mut self.db.projects[pidx].name)
                .hint_text("Project name")
                .font(FontId::proportional(22.0))
                .text_color(TEXT)
                .frame(Frame::NONE)
                .margin(Margin::symmetric(0, 2))
                .desired_width(f32::INFINITY),
        );
        if name_resp.changed() {
            self.mark_dirty();
        }

        let mut delete_now = false;
        let mut cat_changed = false;
        ui.horizontal(|ui| {
            let cur = self.db.projects[pidx].category;
            egui::ComboBox::from_id_salt("proj_cat")
                .selected_text(
                    RichText::new(cur.label())
                        .size(12.0)
                        .color(category_color(cur)),
                )
                .width(100.0)
                .show_ui(ui, |ui| {
                    for c in Category::ALL {
                        if ui
                            .selectable_label(self.db.projects[pidx].category == c, c.label())
                            .clicked()
                        {
                            self.db.projects[pidx].category = c;
                            cat_changed = true;
                        }
                    }
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirming = self.confirm_delete.as_deref() == Some(pid.as_str());
                let label = if confirming {
                    "Click again to delete"
                } else {
                    "Delete project"
                };
                let btn = ui.add(
                    egui::Button::new(
                        RichText::new(label)
                            .size(12.0)
                            .color(if confirming { Color32::WHITE } else { RED }),
                    )
                    .fill(if confirming { RED } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(7),
                );
                if btn.clicked() {
                    if confirming {
                        delete_now = true;
                    } else {
                        self.confirm_delete = Some(pid.clone());
                    }
                }
            });
        });
        if cat_changed {
            self.mark_dirty();
        }
        if delete_now {
            self.db.delete_project(&pid);
            let _ = std::fs::remove_dir_all(project_images_dir(&self.data_dir, &pid));
            self.textures.retain(|k, _| !k.contains(&pid));
            self.selected_project = None;
            self.confirm_delete = None;
            self.editing = None;
            self.link_view = None;
            self.preview_image = None;
            self.mark_dirty();
            return;
        }

        // ----- progress card -----
        ui.add_space(6.0);
        let (done, planned) = self.db.week_progress(&pid, week_start(today));
        let streak = self.db.streak(&pid, today);
        let activity = self.db.activity(&pid, today, 14);
        Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("This week").size(12.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let txt = if planned >= done {
                            format!("{done} of {planned} done")
                        } else {
                            format!("{done} done")
                        };
                        let all_done = planned > 0 && done >= planned;
                        ui.label(
                            RichText::new(txt)
                                .size(12.5)
                                .strong()
                                .color(if all_done { GREEN } else { TEXT }),
                        );
                    });
                });
                ui.add_space(3.0);
                let ratio = if planned == 0 {
                    0.0
                } else {
                    done as f32 / planned.max(done) as f32
                };
                progress_bar(ui, ui.available_width(), 7.0, ratio, color);
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let streak_txt = if streak > 0 {
                        format!("{streak}-day streak")
                    } else {
                        "No streak yet".into()
                    };
                    ui.label(
                        RichText::new(streak_txt)
                            .size(12.0)
                            .color(if streak >= 2 { AMBER } else { MUTED }),
                    );
                    ui.label(
                        RichText::new(format!("· {done} done"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // 14-day activity bars
                        let max = activity.iter().copied().max().unwrap_or(0).max(1) as f32;
                        let bw = 5.0;
                        let gap = 2.5;
                        let h_max = 20.0;
                        let total_w = 14.0 * bw + 13.0 * gap;
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(total_w, h_max), Sense::hover());
                        for (i, count) in activity.iter().enumerate() {
                            let x = rect.left() + i as f32 * (bw + gap);
                            let h = if *count == 0 {
                                2.0
                            } else {
                                (3.0 + (*count as f32 / max) * (h_max - 3.0)).min(h_max)
                            };
                            let r = egui::Rect::from_min_size(
                                egui::pos2(x, rect.bottom() - h),
                                vec2(bw, h),
                            );
                            let c = if i + 1 == activity.len() {
                                if *count > 0 {
                                    color
                                } else {
                                    mix(CARD, Color32::WHITE, 0.10)
                                }
                            } else if *count > 0 {
                                alpha(color, 190)
                            } else {
                                mix(CARD, Color32::WHITE, 0.05)
                            };
                            ui.painter().rect_filled(r, CornerRadius::same(1), c);
                        }
                    });
                });
            });

        // ----- notes -----
        ui.add_space(10.0);
        let mut add_note_clicked = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("NOTES").size(10.5).strong().color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if soft_button(ui, "+ New note", TEXT).clicked() {
                    add_note_clicked = true;
                }
            });
        });
        if add_note_clicked {
            let n = self.db.add_note(&pid, "", "");
            self.focus_note = Some((n.id, true));
            self.mark_dirty();
        }

        let img_dir = project_images_dir(&self.data_dir, &pid);

        ScrollArea::vertical()
            .id_salt("notes_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let idxs = self.db.notes_for(&pid);
                if idxs.is_empty() {
                    Frame::NONE
                        .fill(CARD)
                        .corner_radius(12)
                        .inner_margin(12)
                        .stroke(Stroke::new(1.0, BORDER))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("No notes yet.").size(13.0).color(MUTED));
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(
                                    "Write one above, or use Capture in the sidebar for quick thoughts. Click into a note and press Ctrl+V to attach a screenshot — it is copied into this project's folder, so it never gets lost.",
                                )
                                .size(12.0)
                                .color(FAINT),
                            );
                        });
                }

                let mut changed = false;
                let mut to_delete: Option<Id> = None;
                let mut open_link: Option<String> = None;
                let mut preview_img: Option<String> = None;

                for idx in idxs {
                    let note_id = self.db.notes[idx].id.clone();
                    let created = self.db.notes[idx].created;

                    Frame::NONE
                        .fill(CARD)
                        .corner_radius(12)
                        .inner_margin(10)
                        .stroke(Stroke::new(1.0, BORDER))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(friendly_date(created, today))
                                        .size(11.0)
                                        .color(FAINT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if text_button(ui, "Delete", FAINT, 11.5).clicked() {
                                        to_delete = Some(note_id.clone());
                                    }
                                });
                            });

                            let title_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.db.notes[idx].title)
                                    .id(egui::Id::unique(("note_title", &note_id)))
                                    .hint_text(RichText::new("Title").size(15.0).color(FAINT))
                                    .font(FontId::proportional(15.5))
                                    .text_color(TEXT)
                                    .frame(Frame::NONE)
                                    .margin(Margin::symmetric(0, 2))
                                    .desired_width(f32::INFINITY),
                            );
                            if title_resp.changed() {
                                changed = true;
                            }
                            if matches!(&self.focus_note, Some((fid, true)) if fid == &note_id) {
                                title_resp.request_focus();
                                self.focus_note = None;
                            }

                            let body_resp = ui.add(
                                egui::TextEdit::multiline(&mut self.db.notes[idx].body)
                                    .id(egui::Id::unique(("note_body", &note_id)))
                                    .hint_text(
                                        RichText::new("Write anything… paste links or screenshots")
                                            .size(13.0)
                                            .color(FAINT),
                                    )
                                    .font(FontId::proportional(13.5))
                                    .text_color(TEXT)
                                    .desired_rows(1)
                                    .desired_width(f32::INFINITY)
                                    .frame(
                                        Frame::NONE
                                            .fill(INPUT)
                                            .corner_radius(8)
                                            .inner_margin(8),
                                    ),
                            );
                            if body_resp.changed() {
                                changed = true;
                            }

                            // Links found in the body
                            let links = extract_links(&self.db.notes[idx].body);
                            if !links.is_empty() {
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                    for url in links {
                                        let resp = ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(short_link(&url))
                                                        .size(12.0)
                                                        .color(ACCENT)
                                                        .underline(),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_text(url.clone());
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        if resp.clicked() {
                                            open_link = Some(url.clone());
                                        }
                                    }
                                });
                            }

                            // Attached screenshots
                            let images = self.db.notes[idx].images.clone();
                            if !images.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                    for fname in &images {
                                        let path = img_dir.join(fname);
                                        let key = path.to_string_lossy().to_string();
                                        if let Some((tex, size)) =
                                            texture_for(ui.ctx(), &mut self.textures, &key)
                                        {
                                            let h = 92.0;
                                            let w = (h * size.x / size.y.max(1.0))
                                                .clamp(48.0, 250.0);
                                            let img_resp = ui.add(
                                                egui::Image::new(
                                                    egui::load::SizedTexture::new(tex, vec2(w, h)),
                                                )
                                                .corner_radius(8)
                                                .sense(Sense::click()),
                                            );
                                            if img_resp.hovered() {
                                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                            }
                                            if img_resp.clicked() {
                                                preview_img = Some(key.clone());
                                            }
                                        }
                                    }
                                });
                            }
                        });
                    ui.add_space(8.0);
                }

                if changed {
                    self.mark_dirty();
                }
                if let Some(d) = to_delete {
                    if let Some(pos) = self.db.notes.iter().position(|n| n.id == d) {
                        let note = self.db.notes.remove(pos);
                        for f in note.images {
                            let p = img_dir.join(f);
                            let _ = std::fs::remove_file(&p);
                            self.textures.remove(&p.to_string_lossy().to_string());
                        }
                        self.mark_dirty();
                    }
                }
                if let Some(u) = open_link {
                    self.link_view = Some(u);
                }
                if let Some(k) = preview_img {
                    self.preview_image = Some(k);
                }
            });
    }

    /// Sideways view for a clicked link.
    fn link_view_ui(&mut self, ui: &mut Ui, url: &str) {
        let mut back = false;
        let mut open = false;
        let mut copy = false;
        ui.horizontal(|ui| {
            if soft_button(ui, "‹ Back to notes", TEXT).clicked() {
                back = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("LINK").size(10.5).strong().color(MUTED));
            });
        });
        ui.add_space(8.0);
        Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(14)
            .stroke(Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(domain_of(url))
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(url).size(12.5).color(MUTED));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Open in browser").clicked() {
                        open = true;
                    }
                    if soft_button(ui, "Copy link", TEXT).clicked() {
                        copy = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Opens in your default browser. Press Esc or Back to return to the notes.")
                        .size(11.5)
                        .color(FAINT),
                );
            });

        if back {
            self.link_view = None;
        }
        if open {
            let _ = webbrowser::open(url);
        }
        if copy {
            ui.ctx().copy_text(url.to_string());
            self.toast = Some(("Link copied".into(), now_time(ui.ctx()) + 1.8));
        }
    }

    /// Full-screen-ish image preview with a remove button.
    pub fn preview_modal(&mut self, ctx: &egui::Context) {
        let Some(key) = self.preview_image.clone() else {
            return;
        };
        let mut close = false;
        let mut remove = false;
        let modal = egui::Modal::new(egui::Id::unique("image_preview"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .corner_radius(14)
                    .inner_margin(14)
                    .stroke(Stroke::new(1.0, BORDER_HI)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(900.0);
                if let Some((tex, size)) = texture_for(ctx, &mut self.textures, &key) {
                    let scale = (860.0 / size.x.max(1.0))
                        .min(560.0 / size.y.max(1.0))
                        .min(1.0);
                    let disp = size * scale;
                    let _ = ui.add(
                        egui::Image::new(egui::load::SizedTexture::new(tex, disp))
                            .corner_radius(8),
                    );
                } else {
                    ui.label(RichText::new("Image file is missing.").color(MUTED));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if soft_button(ui, "Remove image", RED).clicked() {
                        remove = true;
                    }
                    if soft_button(ui, "Close", TEXT).clicked() {
                        close = true;
                    }
                });
            });
        if modal.should_close() || close || remove {
            self.preview_image = None;
        }
        if remove {
            if let Some(fname) = std::path::Path::new(&key)
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
            {
                for n in &mut self.db.notes {
                    n.images.retain(|f| f != &fname);
                }
                let _ = std::fs::remove_file(&key);
                self.textures.remove(&key);
                self.mark_dirty();
            }
        }
    }

    /// Ctrl+V with an image in the clipboard → save it into the selected project.
    pub fn handle_paste(&mut self, ctx: &egui::Context) {
        let wants_paste = ctx.input(|i| i.key_pressed(egui::Key::V) && i.modifiers.command);
        if !wants_paste {
            return;
        }
        let Some(pid) = self.selected_project.clone() else {
            return;
        };
        if self.db.project(&pid).is_none() || self.link_view.is_some() {
            return;
        }
        // If the clipboard holds an image, grab it. If not, do nothing and let
        // egui's normal text paste run.
        let grabbed = std::panic::catch_unwind(|| {
            arboard::Clipboard::new()
                .ok()
                .and_then(|mut c| c.get_image().ok())
        })
        .ok()
        .flatten();
        let Some(img) = grabbed else {
            return;
        };
        if img.width == 0 || img.height == 0 {
            return;
        }
        let fname = format!("{}.png", new_id());
        let dir = project_images_dir(&self.data_dir, &pid);
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = dir.join(&fname);
        let Some(buf) = image::RgbaImage::from_raw(
            img.width as u32,
            img.height as u32,
            img.bytes.into_owned(),
        ) else {
            return;
        };
        if image::DynamicImage::ImageRgba8(buf).save(&path).is_err() {
            return;
        }

        // Attach to the focused note, or start a new "Screenshot" note.
        let focused = ctx.memory(|m| m.focused());
        let mut target: Option<usize> = None;
        if let Some(fid) = focused {
            for &i in &self.db.notes_for(&pid) {
                let nid = &self.db.notes[i].id;
                if fid == egui::Id::unique(("note_body", nid))
                    || fid == egui::Id::unique(("note_title", nid))
                {
                    target = Some(i);
                    break;
                }
            }
        }
        let idx = match target {
            Some(i) => i,
            None => {
                self.db.add_note(&pid, "Screenshot", "");
                self.db.notes.len() - 1
            }
        };
        self.db.notes[idx].images.push(fname);
        let key = path.to_string_lossy().to_string();
        let _ = texture_for(ctx, &mut self.textures, &key);
        let pname = self
            .db
            .project(&pid)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.toast = Some((
            format!("Screenshot saved to {pname}"),
            now_time(ctx) + 2.4,
        ));
        self.mark_dirty();
    }
}
