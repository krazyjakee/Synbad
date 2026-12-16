use super::{theme::*, SynbadApp, Tab};
use egui::{Button, ComboBox, TextEdit, Ui};
use synbad_config::{GridPosition, Screen, Side};

impl SynbadApp {
    pub(super) fn draw_layout(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        note(ui, "Drag screens together. A mint edge shows where the pointer can cross. Drag empty space to pan.");
        surface(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Fit screens").clicked() {
                    self.layout.reset_view();
                }
                if ui.button("Zoom out").clicked() {
                    self.layout.zoom(0.8);
                }
                if ui.button("Zoom in").clicked() {
                    self.layout.zoom(1.25);
                }
                if ui.button("Add computer").clicked() {
                    self.tab = Tab::Peers;
                }
            });
            ui.add_enabled_ui(self.connected && self.saving.is_none(), |ui| {
                self.layout.show(ui, &mut self.config);
                let count = self.config.screens.len();
                let selected = self.layout.selection(count);
                if count > 0 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Move");
                        let mut index = selected;
                        ComboBox::from_id_source("tile")
                            .selected_text(&self.config.screens[selected].name)
                            .width(165.)
                            .wrap(true)
                            .show_ui(ui, |ui| {
                                for (i, s) in self.config.screens.iter().enumerate() {
                                    ui.selectable_value(&mut index, i, &s.name);
                                }
                            });
                        self.layout.select(index);
                        if count > 1 {
                            ui.label("next to");
                            let mut anchor = self.layout.anchor(count);
                            ComboBox::from_id_source("anchor")
                                .selected_text(&self.config.screens[anchor].name)
                                .width(165.)
                                .wrap(true)
                                .show_ui(ui, |ui| {
                                    for (i, s) in self.config.screens.iter().enumerate() {
                                        if i != index {
                                            ui.selectable_value(&mut anchor, i, &s.name);
                                        }
                                    }
                                });
                            self.layout.set_anchor(anchor);
                        }
                    });
                    if count > 1 {
                        ui.horizontal_wrapped(|ui| {
                            for (side, label) in [(Side::Left, "Left"), (Side::Right, "Right"), (Side::Up, "Above"), (Side::Down, "Below")] {
                                if ui.button(label).clicked() {
                                    self.layout.place(&mut self.config, side);
                                }
                            }
                            let i = self.layout.selection(count);
                            let name = &self.config.screens[i].name;
                            if name != &self.config.server_name && ui.button("Remove screen").clicked() {
                                self.layout.remove(&mut self.config, i);
                            }
                        });
                        if self.config.screens.iter().any(|s| !self.config.links.iter().any(|l| l.from == s.name || l.to == s.name)) {
                            ui.colored_label(c.warn, "Some screens have no linked edge. Place them beside a connected screen.");
                        }
                    }
                }
            });
        });
        surface(ui, |ui| {
            ui.collapsing("Manual screens", |ui| {
                note(
                    ui,
                    "Paired computers appear automatically. Forget a paired computer before removing its screen permanently.",
                );
                ui.add_enabled_ui(self.connected && self.saving.is_none(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(TextEdit::singleline(&mut self.new_screen_name).hint_text("Screen name"));
                        let name = self.new_screen_name.trim();
                        let valid = !name.is_empty() && !self.config.screens.iter().any(|s| s.name == name);
                        if ui.add_enabled(valid, Button::new("Add screen")).clicked() {
                            let i = self.config.screens.len();
                            self.config.screens.push(Screen {
                                name: name.into(),
                                aliases: vec![],
                                monitors: vec![],
                                position: GridPosition {
                                    x: (i as i32 % 3) * 200,
                                    y: (i as i32 / 3) * 160,
                                    w: 160,
                                    h: 120,
                                },
                            });
                            self.new_screen_name.clear();
                            self.layout.select(i);
                            self.layout.reset_view();
                        }
                    });
                });
            });
        });
    }
}
