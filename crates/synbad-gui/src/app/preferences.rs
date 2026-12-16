//! Staged preferences and the immediate audio controls have separate
//! persistence paths. Advanced controls remain reachable in compact windows.
use super::{changes::rename, theme::*, Cmd, SynbadApp, Tab};
use egui::{Button, ComboBox, DragValue, RichText, Slider, TextEdit, Ui};
use synbad_config::{paths, NodeRole, PeerAudioRouting};
use synbad_ipc::AudioDeviceInfo;

impl SynbadApp {
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        let editable = self.connected && self.saving.is_none();
        surface(ui, |ui| {
            title(ui, "This computer");
            ui.add_enabled_ui(editable, |ui| {
                let label = ui.label("Computer name");
                let mut name = self.rename_draft.clone().unwrap_or_else(|| self.config.server_name.clone());
                let resp = ui.add(TextEdit::singleline(&mut name).desired_width(310.).hint_text("e.g. Studio")).labelled_by(label.id);
                if resp.changed() {
                    self.rename_draft = (name != self.config.server_name).then_some(name.clone());
                }
                if self.rename_draft.is_some() {
                    if let Err(msg) = rename(&mut self.config.clone(), &name) {
                        ui.colored_label(c.error, msg);
                    } else if self.trusted_peers.values().any(|p| p.display_name == name.trim()) {
                        ui.colored_label(c.error, "A paired computer already has this name.");
                    }
                }
                note(ui, "Use a different name on each computer. Renaming keeps your screen connections.");
                ui.separator();
                ui.checkbox(&mut self.config.clipboard_sharing, "Share clipboard");
                ui.checkbox(&mut self.config.autostart, "Start the sharing service when Synbad opens");
            });
            note(
                ui,
                if self.tray.is_none() {
                    "Closing this window quits Synbad and stops sharing."
                } else if cfg!(target_os = "macos") {
                    "Closing this window keeps Synbad in the menu bar. Choose Quit Synbad to stop sharing."
                } else {
                    "Closing this window keeps Synbad in the tray. Choose Quit Synbad to stop sharing."
                },
            );
        });
        surface(ui, |ui| {
            title(ui, "Keyboard and mouse");
            note(
                ui,
                if self.saved.role == NodeRole::Server {
                    "This computer provides input.".into()
                } else {
                    format!("Receiving input from {}", self.keyboard_name())
                },
            );
            if ui.button("Choose a computer").clicked() {
                self.tab = Tab::Peers;
            }
        });
        surface(ui, |ui| {
            title(ui, "Appearance and updates");
            let dark = ui.visuals().dark_mode;
            ui.horizontal_wrapped(|ui| {
                ui.label("Window theme");
                for (is_dark, label) in [(false, "Light"), (true, "Dark")] {
                    if ui
                        .add(if dark == is_dark {
                            action(label)
                        } else {
                            Button::new(label)
                        })
                        .clicked()
                    {
                        install(ui.ctx(), is_dark);
                    }
                }
            });
            note(ui, "Theme changes apply to this session.");
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Synbad {}", env!("CARGO_PKG_VERSION")));
                if ui.button("Check for updates…").clicked() {
                    self.open_update_dialog(ui.ctx());
                }
            });
        });
        surface(ui, |ui| {
            ui.collapsing("Advanced settings", |ui| {
                ui.add_enabled_ui(editable, |ui| {
                    title(ui, "Manual connection");
                    let cfg = &mut self.config;
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(&mut cfg.role, NodeRole::Server, "Server · send input");
                        ui.radio_value(&mut cfg.role, NodeRole::Client, "Client · receive input");
                    });
                    if cfg.role == NodeRole::Client {
                        let label = ui.label("Server address");
                        let mut host = cfg.server_address.clone().unwrap_or_default();
                        if ui
                            .add(TextEdit::singleline(&mut host).hint_text("Host or host:port"))
                            .labelled_by(label.id)
                            .changed()
                        {
                            cfg.server_address =
                                (!host.trim().is_empty()).then(|| host.trim().to_owned());
                        }
                        if cfg.server_address.is_none() {
                            ui.colored_label(c.warn, "Enter a server address before saving.");
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label("Core port");
                        ui.add(DragValue::new(&mut cfg.port).clamp_range(1..=65535))
                            .labelled_by(label.id);
                    });
                    let label = ui.label("Deskflow Core executable");
                    let mut path = cfg
                        .binaries
                        .core
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    if ui
                        .add(
                            TextEdit::singleline(&mut path)
                                .desired_width(f32::INFINITY)
                                .hint_text("Leave blank for automatic selection"),
                        )
                        .labelled_by(label.id)
                        .changed()
                    {
                        cfg.binaries.core = (!path.trim().is_empty()).then(|| path.trim().into());
                    }
                });
                ui.collapsing("Generated synergy.conf", |ui| {
                    preview(ui, self.config.generate_synergy_conf())
                });
                ui.collapsing("Generated deskflow.ini", |ui| {
                    preview(
                        ui,
                        self.config
                            .generate_deskflow_settings(&paths::generated_conf()),
                    )
                });
                if ui.button("Open Activity and logs").clicked() {
                    self.tab = Tab::Activity;
                }
            });
        });
    }

    pub(super) fn audio(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        if self.connected && !self.audio_devices_loaded {
            self.send(Cmd::ListAudioDevices);
            self.send(Cmd::GetAudioStatus);
            self.audio_devices_loaded = true;
        }
        if let Some(error) = self.audio_last_error.clone() {
            surface(ui, |ui| {
                ui.colored_label(c.error, &error);
                if error.contains("loopback capture not available")
                    || error.contains("virtual audio device")
                {
                    ui.hyperlink_to(
                        "Install BlackHole for macOS",
                        "https://existential.audio/blackhole/",
                    );
                }
                if ui.button("Dismiss").clicked() {
                    self.audio_last_error = None;
                }
            });
        }
        let editable = self.connected && self.saving.is_none() && self.audio_write.is_none();
        let mut audio = self.config.audio.clone();
        let mut dragging = false;
        surface(ui, |ui| {
            title(ui, "Share audio");
            note(
                ui,
                "When enabled on both computers, Synbad sends your selected input, usually the microphone, and plays incoming audio. Paired computers are included by default.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(editable, |ui| {
                    ui.checkbox(&mut audio.enabled, "Enable audio sharing");
                });
                if self.audio_write.is_some() {
                    ui.spinner();
                    ui.label("Saving…");
                }
            });
            note(
                ui,
                "Audio changes save automatically. Volume saves when you release the slider.",
            );
            if audio.enabled && matches!(self.state, synbad_ipc::DaemonState::Stopped) {
                ui.colored_label(c.warn, "Sharing is paused. Resume sharing to start audio.");
            }
        });
        if audio.enabled {
            ui.add_enabled_ui(editable, |ui| {
                surface(ui, |ui| {
                    title(ui, "Send · microphone or system audio");
                    note(
                        ui,
                        "Choose a monitor or loopback device to send system sound.",
                    );
                    device(
                        ui,
                        "send",
                        &self.audio_input_devices,
                        &mut audio.input_device,
                    );
                    dragging |= gain(ui, "Input volume", &mut audio.input_gain);
                    ui.separator();
                    title(ui, "Receive · speakers or headphones");
                    device(
                        ui,
                        "receive",
                        &self.audio_output_devices,
                        &mut audio.output_device,
                    );
                    dragging |= gain(ui, "Output volume", &mut audio.output_gain);
                    if ui.button("Refresh devices").clicked() {
                        self.send(Cmd::ListAudioDevices);
                        self.send(Cmd::GetAudioStatus);
                    }
                });
            });
        }
        surface(ui, |ui| {
            title(ui, "Computer access");
            note(
                ui,
                "Choose directions before enabling audio. Turn both off to exclude a computer.",
            );
            if self.trusted_peers.is_empty() {
                note(ui, "No computers paired yet.");
                if ui.button("Add computer").clicked() {
                    self.tab = Tab::Peers;
                }
            }
            for (id, peer) in &self.trusted_peers {
                ui.push_id(id, |ui| {
                    ui.separator();
                    ui.strong(&peer.display_name);
                    let route = audio.per_peer.get(id);
                    let mut send = route.is_none_or(|p| p.enabled && p.send_to_peer);
                    let mut receive = route.is_none_or(|p| p.enabled && p.receive_from_peer);
                    ui.add_enabled_ui(editable, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let a = ui.checkbox(&mut send, "Send audio").changed();
                            let b = ui.checkbox(&mut receive, "Receive audio").changed();
                            if a || b {
                                audio.per_peer.insert(
                                    id.clone(),
                                    PeerAudioRouting {
                                        enabled: send || receive,
                                        send_to_peer: send,
                                        receive_from_peer: receive,
                                    },
                                );
                            }
                        });
                    });
                    if let Some(status) = self.audio_peer_status.get(id) {
                        if let Some(e) = &status.last_error {
                            ui.colored_label(c.error, e);
                        } else {
                            badge(
                                ui,
                                match (status.sending_to_peer, status.receiving_from_peer) {
                                    (true, true) => "Sending and receiving",
                                    (true, false) => "Sending",
                                    (false, true) => "Receiving",
                                    (false, false) => "Connecting",
                                },
                                c.ok,
                            );
                        }
                    } else {
                        note(
                            ui,
                            if !audio.enabled {
                                "Audio off"
                            } else if !send && !receive {
                                "Excluded"
                            } else {
                                "No active stream"
                            },
                        );
                    }
                });
            }
        });
        surface(ui, |ui| {
            ui.collapsing("Advanced audio", |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Signaling port");
                    ui.add_enabled(
                        editable,
                        DragValue::new(&mut audio.signal_port).clamp_range(1..=65535),
                    )
                    .labelled_by(label.id);
                });
                if !audio.enabled
                    && ui
                        .add_enabled(self.connected, Button::new("Refresh devices"))
                        .clicked()
                {
                    self.send(Cmd::ListAudioDevices);
                }
            });
        });
        self.config.audio = audio;
        dragging &= ui.input(|i| i.focused && i.pointer.primary_down());
        self.adjusting_gain = dragging;
        if editable && !dragging {
            self.save_audio();
        }
    }
}

fn preview(ui: &mut Ui, content: String) {
    if ui.button("Copy preview").clicked() {
        ui.output_mut(|o| o.copied_text = content.clone());
    }
    ui.add(
        TextEdit::multiline(&mut content.as_str())
            .font(egui::TextStyle::Monospace)
            .desired_width(f32::INFINITY),
    );
}

fn gain(ui: &mut Ui, label: &str, value: &mut f32) -> bool {
    ui.horizontal_wrapped(|ui| {
        let volume = ui.label(label);
        let width = (ui.available_width() - 160.).clamp(100., 320.);
        ui.spacing_mut().slider_width = width;
        let response = ui
            .add(
                Slider::new(value, 0.0..=2.0)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
                    .custom_parser(|s| {
                        s.trim_end_matches('%')
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .map(|n| n / 100.)
                    }),
            )
            .labelled_by(volume.id);
        if ui.button("Reset").clicked() {
            *value = 1.0;
        }
        response.dragged() || response.is_pointer_button_down_on()
    })
    .inner
}

fn device(ui: &mut Ui, id: &str, devices: &[AudioDeviceInfo], selected: &mut Option<String>) {
    let selected_text = selected.as_deref().unwrap_or("System default");
    if selected.is_some() && !devices.iter().any(|d| d.name == selected_text) {
        ui.colored_label(
            colors(ui).warn,
            "Selected device unavailable. Choose another device or refresh.",
        );
    }
    let label = ui.label(if id == "send" {
        "Input device"
    } else {
        "Output device"
    });
    ComboBox::from_id_source(id)
        .selected_text(selected_text)
        .width(ui.available_width().min(420.))
        .wrap(true)
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, None, "System default");
            for d in devices {
                let mut name = d.name.clone();
                if d.is_loopback {
                    name.push_str(" · loopback");
                }
                if d.is_default {
                    name.push_str(" · default");
                }
                ui.selectable_value(selected, Some(d.name.clone()), RichText::new(name));
            }
        })
        .response
        .labelled_by(label.id);
}
