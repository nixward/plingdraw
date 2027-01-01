//! The windows that ask something before anything else can be done.

use super::*;

impl PlingDrawApp {
    /// Asks what to do with changes that were not saved when a program stopped.
    pub(super) fn recovery_prompt(&mut self, ctx: &egui::Context) {
        let Some(copy) = &self.backup.found else {
            return;
        };
        let text = match copy.name() {
            Some(name) => format!("{APP_NAME} stopped before changes to '{name}' were saved"),
            None => format!("{APP_NAME} stopped before a new drawing was saved"),
        };
        let (mut recover, mut discard, mut later) = (false, false, false);
        let prompt = Modal::new("recovery".into()).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                let button = ui.button("Recover");
                if ui.memory(|memory| memory.focused().is_none()) {
                    button.request_focus();
                }
                recover = button.clicked();
                discard = ui.button("Discard").clicked();
                later = ui.button("Ask later").clicked();
            });
        });
        later |= prompt.should_close();
        if !(recover || discard || later) {
            return;
        }
        release_keys(ctx);
        let Some(copy) = self.backup.found.take() else {
            return;
        };
        if recover {
            self.recover(copy);
        } else if discard {
            copy.delete();
        }
        // Otherwise it is let go, and the next program to start asks about it.
        if !later && let Some(recovery) = &self.backup.store {
            // Each drawing needs a program of its own.
            match recovery.left_behind() {
                Some((next, _)) if discard => self.backup.found = Some(next),
                Some((_, others)) => {
                    let message = format!(
                        ". Drawings left to recover: {}. Choose New window",
                        others + 1
                    );
                    self.status_message.push_str(&message);
                }
                None => {}
            }
        }
        ctx.request_repaint();
    }

    /// `!Draw`'s `close` window.
    pub(super) fn unsaved_prompt(&mut self, ctx: &egui::Context) {
        let Some(leaving) = self.unsaved_prompt.clone() else {
            return;
        };
        let text = match self.loaded_path.as_deref().and_then(Path::file_name) {
            Some(name) => format!("Drawing '{}' has been modified", name.to_string_lossy()),
            None => "This drawing has been modified".to_owned(),
        };
        let prompt = Modal::new("unsaved".into()).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                let visuals = ui.visuals().selection;
                let text = egui::RichText::new("Save").color(visuals.stroke.color);
                let save = ui.add(egui::Button::new(text).fill(visuals.bg_fill));
                // So that Return saves, which loses nothing.
                if ui.memory(|memory| memory.focused().is_none()) {
                    save.request_focus();
                }
                if save.clicked() {
                    self.unsaved_prompt = None;
                    self.after_saving = Some(leaving.clone());
                    self.save_as(ui.ctx());
                }
                if ui.button("Discard").clicked() {
                    self.unsaved_prompt = None;
                    self.leave(ui.ctx(), leaving.clone());
                }
                if ui.button("Cancel").clicked() {
                    self.unsaved_prompt = None;
                }
            });
        });
        if prompt.should_close() {
            self.unsaved_prompt = None;
        }
        if self.unsaved_prompt.is_none() {
            release_keys(ctx);
        }
    }

    /// Asks before replacing what another program saved. `!Draw` does not notice.
    pub(super) fn changed_prompt(&mut self, ctx: &egui::Context) {
        if !self.changed_prompt {
            return;
        }
        let path = self.loaded_path.clone().unwrap_or_default();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (mut save_as, mut replace, mut cancel) = (false, false, false);
        let prompt = Modal::new("changed".into()).show(ctx, |ui| {
            ui.label(format!(
                "Another program has changed '{name}' since it was opened or saved here"
            ));
            ui.horizontal(|ui| {
                let button = ui.button("Save as");
                // So that Return loses nothing.
                if ui.memory(|memory| memory.focused().is_none()) {
                    button.request_focus();
                }
                save_as = button.clicked();
                replace = ui.button("Replace").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        cancel |= prompt.should_close();
        if !(save_as || replace || cancel) {
            return;
        }
        self.changed_prompt = false;
        release_keys(ctx);
        if save_as {
            self.save_as(ctx);
        } else if replace {
            self.save_and_leave(ctx, &path);
        } else {
            self.after_saving = None;
        }
        ctx.request_repaint();
    }

    /// Shows something that did not work.
    pub(super) fn failure_prompt(&mut self, ctx: &egui::Context) {
        let Some(failure) = &self.failure else {
            return;
        };
        let prompt = Modal::new("failure".into()).show(ctx, |ui| {
            ui.set_max_width(TEXT_WINDOW_WIDTH);
            ui.label(failure);
            let button = ui.button("OK");
            if ui.memory(|memory| memory.focused().is_none()) {
                button.request_focus();
            }
            button.clicked()
        });
        if prompt.inner || prompt.should_close() {
            self.failure = None;
            release_keys(ctx);
            ctx.request_repaint();
        }
    }

    /// Whether a window is open that the user has to answer first.
    pub(super) fn has_prompt(&self) -> bool {
        self.backup.found.is_some()
            || self.unsaved_prompt.is_some()
            || self.changed_prompt
            || self.failure.is_some()
            || self.coordinate.is_some()
            || self.edited_text.is_some()
    }

    /// Whether a prompt would be in this window, which is the one where it was opened.
    pub(super) fn prompt_is_here(&mut self) -> bool {
        if !self.has_prompt() {
            self.prompt_in = None;
            return true;
        }
        *self.prompt_in.get_or_insert(self.window.id) == self.window.id
    }

    /// Keeps the user from changing the drawing here while another window has a prompt about it.
    pub(super) fn wait_for_prompt(&self, ctx: &egui::Context) {
        let Some(window) = self.prompt_in else {
            return;
        };
        let id = egui::Id::new(("waiting", ctx.viewport_id()));
        let waiting = Modal::new(id).show(ctx, |ui| {
            ui.label("Another window of this drawing has a question");
            ui.button("Show it").clicked()
        });
        if waiting.inner {
            ctx.send_viewport_cmd_to(viewport_id(window), ViewportCommand::Focus);
        }
    }

    /// `!Draw`'s `NumPoint` window, for the position of the point that was picked.
    pub(super) fn coordinate_prompt(&mut self, ctx: &egui::Context) {
        let Some(entry) = &mut self.coordinate else {
            return;
        };
        let (mut accept, mut close) = (false, false);
        let prompt = Modal::new("coordinate".into()).show(ctx, |ui| {
            for (name, text) in [("X", &mut entry.x), ("Y", &mut entry.y)] {
                ui.horizontal(|ui| {
                    ui.label(name);
                    let response = ui.text_edit_singleline(text);
                    if name == "X" && ui.memory(|memory| memory.focused().is_none()) {
                        response.request_focus();
                    }
                });
            }
            ui.horizontal(|ui| {
                for (name, unit) in [("Inches", GridUnit::Inch), ("cm", GridUnit::Centimetre)] {
                    if ui.radio(entry.unit == unit, name).clicked() && entry.unit != unit {
                        match entry.typed() {
                            Ok(at) => *entry = CoordinateEntry::new(at, unit),
                            Err(_) => entry.unit = unit,
                        }
                    }
                }
            });
            if !entry.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, entry.error);
            }
            ui.horizontal(|ui| {
                accept = ui.button("OK").clicked();
                close = ui.button("Cancel").clicked();
            });
            accept |= ui.input(|input| input.key_pressed(Key::Enter));
        });
        if prompt.should_close() || close {
            self.coordinate = None;
        } else if accept {
            match entry.typed() {
                Ok(to) => {
                    self.coordinate = None;
                    if let (Some(points), Some(document)) = (&mut self.points, &mut self.document) {
                        points.move_to(&mut document.objects, to);
                        self.redraw();
                    }
                }
                Err(error) => entry.error = error,
            }
        }
        if self.coordinate.is_none() {
            release_keys(ctx);
            ctx.request_repaint();
        }
    }

    /// `!Draw`'s window for changing text. As there, nothing typed deletes the object.
    pub(super) fn text_prompt(&mut self, ctx: &egui::Context) {
        let Some(text) = &mut self.edited_text else {
            return;
        };
        let (mut accept, mut close) = (false, false);
        let prompt = Modal::new("text".into()).show(ctx, |ui| {
            ui.label("Text");
            let line = egui::TextEdit::singleline(text)
                .char_limit(MAX_EDITED_LEN)
                .desired_width(TEXT_WINDOW_WIDTH);
            let mut line = line.show(ui);
            if ui.memory(|memory| memory.focused().is_none()) {
                line.response.request_focus();
                let end = egui::text::CCursor::new(text.chars().count());
                let end = egui::text::CCursorRange::one(end);
                line.state.cursor.set_char_range(Some(end));
                line.state.store(ui.ctx(), line.response.id);
            }
            // A DrawFile cannot hold others, so the user should see that they are left out.
            text.retain(is_storable);
            ui.horizontal(|ui| {
                accept = ui.button("OK").clicked();
                close = ui.button("Cancel").clicked();
            });
            accept |= ui.input(|input| input.key_pressed(Key::Enter)) && !close;
        });
        if prompt.should_close() || close {
            self.edited_text = None;
        } else if accept && let Some(text) = self.edited_text.take() {
            self.arrange(|doc, selection, fonts| {
                edit_text(doc, selection, &text, fonts);
            });
        }
        if self.edited_text.is_none() {
            release_keys(ctx);
            ctx.request_repaint();
        }
    }
}

/// Gives the keys back to the drawing when a window closes.
fn release_keys(ctx: &egui::Context) {
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
}
