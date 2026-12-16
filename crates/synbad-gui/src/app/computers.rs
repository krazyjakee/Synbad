//! Discovery and trust decisions. Only the front request can be answered.
use super::{theme::*, Cmd, SynbadApp, Tab};
use egui::{Align2, Button, Key, Modifiers, RichText, Ui, Vec2, Window};
use std::time::Instant;
use synbad_config::NodeRole;

impl SynbadApp {
    pub(super) fn keyboard_name(&self) -> String {
        let address = self.saved.remote_address();
        self.discovered_peers
            .values()
            .find(|p| Some(synbad_config::host_port(&p.host, p.core_port)) == address)
            .map(|p| p.display_name.clone())
            .or_else(|| self.saved.server_address.clone())
            .unwrap_or_else(|| "No keyboard selected".into())
    }

    pub(super) fn computers(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        let can_switch =
            self.connected && !self.dirty() && !self.busy() && self.pending_remote_config.is_none();
        let local = self.saved.role == NodeRole::Server;
        surface(ui, |ui| {
            title(ui, &self.saved.server_name);
            note(
                ui,
                if local {
                    "This computer · keyboard and mouse source"
                } else {
                    "This computer · receives input"
                },
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Rename in Settings").clicked() {
                    self.tab = Tab::Settings;
                }
                if !local
                    && ui
                        .add_enabled(can_switch, action("Use this keyboard"))
                        .clicked()
                {
                    self.use_keyboard(None);
                }
                if ui.button("Arrange screens").clicked() {
                    self.tab = Tab::Layout;
                }
            });
            ui.collapsing("This computer’s identity", |ui| {
                if let Some(id) = &self.local_machine_id {
                    ui.monospace(format!("ID  {id}"));
                }
                if let Some(fp) = &self.local_fingerprint {
                    ui.monospace(format!("Fingerprint  {fp}"));
                }
            });
        });
        if self.dirty() {
            note(ui, "Save or discard your edits before switching keyboards.");
        }
        if self.trusted_peers.is_empty() {
            note(
                ui,
                "Open Synbad on the other computer, then pair and compare codes on both screens.",
            );
        } else {
            note(ui, "Choose the computer with the keyboard you want to use. Switching starts sharing here.");
        }
        ui.horizontal_wrapped(|ui| {
            title(ui, "On your network");
            if ui
                .add_enabled(self.connected, Button::new("Refresh"))
                .clicked()
            {
                self.send(Cmd::RefreshPeers);
            }
        });
        if self.discovered_peers.is_empty() && self.connected {
            surface(ui, |ui| {
                title(ui, "Looking for computers");
                note(
                    ui,
                    "Check that both computers are awake and on the same network. A VPN or guest network may prevent discovery.",
                );
            });
        }
        if self
            .pairing_wait
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs() > 60)
        {
            self.pairing_wait = None;
        }
        let mut pair = None;
        let mut keyboard = None;
        let mut forget = None;
        for (id, p) in &self.discovered_peers {
            let trusted = self.trusted_peers.contains_key(id);
            let selected = !local
                && self.saved.remote_address()
                    == Some(synbad_config::host_port(&p.host, p.core_port));
            let collision = p.display_name == self.saved.server_name;
            let waiting = self.pairing_wait.as_ref().is_some_and(|(key, _)| key == id);
            ui.push_id(id, |ui| {
                surface(ui, |ui| {
                    title(ui, &p.display_name);
                    badge(
                        ui,
                        if selected && trusted {
                            "Paired · selected keyboard"
                        } else if trusted {
                            "Paired"
                        } else {
                            "Nearby · unverified"
                        },
                        if trusted { c.ok } else { c.muted },
                    );
                    if collision {
                        ui.colored_label(c.warn, "Both computers have the same name. Rename one in Settings before pairing or arranging screens.");
                    }
                    if trusted && !selected && p.core_port == 0 {
                        note(ui, "Start sharing on this computer before choosing its keyboard.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        if trusted {
                            if !selected && ui.add_enabled(can_switch && p.core_port != 0 && !collision, action("Use its keyboard")).clicked() {
                                keyboard = Some(p.clone());
                            }
                            if ui.button("Forget…").clicked() {
                                forget = Some(id.clone());
                            }
                        } else if waiting {
                            ui.spinner();
                            ui.label("Waiting for the other computer");
                        } else if ui.add_enabled(self.connected && self.pairing_wait.is_none() && !collision, action("Pair")).clicked() {
                            pair = Some(id.clone());
                        }
                    });
                    ui.collapsing("Connection details", |ui| {
                        ui.monospace(format!(
                            "Host  {}\nService  {}     Core  {}\nFingerprint  {}\nID  {}",
                            p.host, p.service_port, p.core_port, p.fingerprint, id
                        ));
                        if let Some(sync) = self.sync_results.get(id) {
                            ui.colored_label(if sync.ok { c.ok } else { c.error }, &sync.message);
                        }
                    });
                })
            });
        }
        for (id, p) in &self.trusted_peers {
            if self.discovered_peers.contains_key(id) {
                continue;
            }
            ui.push_id(id, |ui| {
                surface(ui, |ui| {
                    title(ui, &p.display_name);
                    badge(ui, "Paired · offline", c.muted);
                    ui.collapsing("Identity", |ui| {
                        ui.monospace(format!("Fingerprint  {}\nID  {id}", p.fingerprint));
                    });
                    if ui
                        .add_enabled(self.connected, Button::new("Forget…"))
                        .clicked()
                    {
                        forget = Some(id.clone());
                    }
                })
            });
        }
        if let Some(machine_id) = pair {
            self.pairing_wait = Some((machine_id.clone(), Instant::now()));
            self.send(Cmd::StartPairing { machine_id });
        }
        if let Some(p) = keyboard {
            self.use_keyboard(Some(&p));
        }
        if forget.is_some() {
            self.confirm_forget = forget;
        }
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.confirm_exit || self.confirm_forget.is_some() || !self.pending_pairings.is_empty()
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if !self.has_dialog() {
            return;
        }
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let window = |name: &str| {
            Window::new(name.to_owned())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(410.)
                .max_width((ctx.screen_rect().width() - 60.).max(160.))
                .max_height((ctx.screen_rect().height() - 100.).max(100.))
                .vscroll(true)
        };
        if let Some(p) = self.pending_pairings.first().cloned() {
            let mut decision = escape.then_some(false);
            window("Verify computer").id(egui::Id::new(("verify", &p.session_id))).show(ctx, |ui| {
                title(ui, &p.peer_display_name);
                note(ui, "Compare this code on both computers. Accept on both only if the codes match.");
                ui.label(RichText::new(&p.verification_code).monospace().size(23.).color(colors(ui).accent));
                ui.collapsing("Identity details", |ui| {
                    ui.monospace(format!("{}\n{}", p.peer_machine_id, p.peer_fingerprint));
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Decline").clicked() {
                        decision = Some(false);
                    }
                    // Never accept via a default Enter key action.
                    if ui.add(action("Codes match · Accept")).clicked() && !escape {
                        decision = Some(true);
                    }
                });
                note(ui, "Esc declines this request.");
                if self.pending_pairings.len() > 1 {
                    note(ui, format!("{} more waiting", self.pending_pairings.len() - 1));
                }
            });
            if let Some(accept) = decision {
                self.pending_pairings.remove(0);
                if accept {
                    self.pairing_wait = Some((p.peer_machine_id, Instant::now()));
                }
                self.send(Cmd::ConfirmPairing {
                    session_id: p.session_id,
                    accept,
                });
            }
        } else if let Some(id) = self.confirm_forget.clone() {
            window("Forget computer?").show(ctx, |ui| {
                title(ui, &self.peer_label(&id));
                note(ui, "This removes trust for sync and audio. Pair again to use them. Remove its screen separately in Layout.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Cancel").clicked() || escape {
                        self.confirm_forget = None;
                    }
                    if ui
                        .add_enabled(self.connected, Button::new(RichText::new("Forget computer").color(colors(ui).error)))
                        .clicked()
                        && !escape
                    {
                        self.send(Cmd::RevokeTrust { machine_id: id });
                        self.confirm_forget = None;
                    }
                });
            });
        } else {
            window("Quit Synbad?").show(ctx, |ui| {
                note(
                    ui,
                    if self.busy() {
                        "Waiting for changes to finish saving."
                    } else {
                        "Quitting stops sharing. Unsaved edits will be discarded."
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Keep editing").clicked() || escape {
                        self.confirm_exit = false;
                    }
                    if ui
                        .add_enabled(!self.busy(), Button::new("Quit without saving"))
                        .clicked()
                        && !escape
                    {
                        self.discard();
                        self.confirm_exit = false;
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        }
    }
}
