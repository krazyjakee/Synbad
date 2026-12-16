//! Navigation and the two views of live state: Overview and Activity.
use super::{theme::*, Cmd, SynbadApp, Tab};
use egui::{vec2, Align, Button, Color32 as C, Frame, Layout, Margin, RichText, ScrollArea, Ui};
use std::time::Duration;
use synbad_config::NodeRole;
use synbad_ipc::DaemonState;

const NAV: [(Tab, &str); 6] = [
    (Tab::Status, "Overview"),
    (Tab::Peers, "Computers"),
    (Tab::Layout, "Layout"),
    (Tab::Audio, "Audio"),
    (Tab::Settings, "Settings"),
    (Tab::Activity, "Activity"),
];

impl SynbadApp {
    pub(super) fn shell(&mut self, ctx: &egui::Context) {
        let modal = self.has_dialog() || self.show_update_dialog;
        let wide = ctx.screen_rect().width() >= 820. && ctx.screen_rect().height() >= 510.;
        if wide {
            egui::SidePanel::left("rail")
                .resizable(false)
                .exact_width(168.)
                .frame(
                    Frame::none()
                        .fill(RAIL)
                        .inner_margin(Margin::symmetric(13., 22.)),
                )
                .show(ctx, |ui| {
                    ui.set_enabled(!modal);
                    ui.horizontal(|ui| {
                        ui.add_space(6.);
                        let icon = self
                            .sidebar_icon
                            .get_or_insert_with(|| crate::icons::sidebar(ctx));
                        ui.image((icon.id(), vec2(32., 32.)));
                        ui.label(RichText::new("Synbad").size(23.).strong().color(C::WHITE));
                    });
                    ui.add_space(22.);
                    for (t, label) in NAV {
                        if t == Tab::Settings {
                            ui.add_space(9.);
                            ui.separator();
                            ui.add_space(9.);
                        }
                        if nav_item(ui, t, label, self.tab == t).clicked() {
                            self.tab = t;
                        }
                    }
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        ui.label(
                            RichText::new(format!("Synbad  {}", env!("CARGO_PKG_VERSION")))
                                .color(LILAC)
                                .size(13.),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.saved.server_name).color(C::WHITE),
                            )
                            .truncate(true),
                        );
                    });
                });
        } else {
            egui::TopBottomPanel::top("compact")
                .frame(Frame::none().fill(RAIL).inner_margin(8.))
                .show(ctx, |ui| {
                    ui.set_enabled(!modal);
                    ui.spacing_mut().button_padding.x = 8.;
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.horizontal_wrapped(|ui| {
                        for (tab, label) in NAV {
                            let b = Button::new(RichText::new(label).color(C::WHITE))
                                .fill(if self.tab == tab { BRAND } else { RAIL });
                            if ui.add(b).clicked() {
                                self.tab = tab;
                            }
                        }
                    });
                });
        }
        if self.dirty() || self.saving.is_some() || self.pending_remote_config.is_some() {
            egui::TopBottomPanel::bottom("draft")
                .frame(Frame::none().fill(ctx.style().visuals.window_fill).inner_margin(12.))
                .show(ctx, |ui| {
                    ui.set_enabled(!modal);
                    if self.saving.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Saving changes…");
                        });
                        return;
                    }
                    let conflict = self.pending_remote_config.is_some();
                    if conflict {
                        ui.colored_label(colors(ui).warn, "Settings changed elsewhere. Overwriting replaces the newer settings with your draft.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Unsaved changes");
                        if ui.add_enabled(!self.busy(), Button::new(if conflict { "Load latest" } else { "Discard" })).clicked() {
                            self.discard();
                        }
                        if ui
                            .add_enabled(self.connected && !self.busy(), action(if conflict { "Overwrite" } else { "Save changes" }))
                            .clicked()
                        {
                            self.save(false);
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(if wide { 24. } else { 14. }))
            .show(ctx, |ui| {
                ui.set_enabled(!modal);
                let current = self.tab;
                let heading = NAV.iter().find(|(t, _)| *t == current).unwrap().1;
                ui.horizontal_wrapped(|ui| {
                    ui.heading(heading);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.sharing_control(ui);
                    });
                });
                ui.add_space(5.);
                ScrollArea::vertical().id_source(("page", current)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.push_id(current, |ui| {
                        if let Some(e) = self.last_error.clone() {
                            surface(ui, |ui| {
                                ui.colored_label(
                                    colors(ui).error,
                                    if self.connected {
                                        "Action could not be completed"
                                    } else {
                                        "Could not reach the sharing service"
                                    },
                                );
                                if current != Tab::Activity {
                                    ui.add(egui::Label::new(&e).truncate(true)).on_hover_text(&e);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if current!=Tab::Activity && ui.button("View details").clicked() {
                                        self.tab = Tab::Activity;
                                    }
                                    if ui.button("Dismiss").clicked() {
                                        self.last_error = None;
                                    }
                                });
                            });
                        }
                        if !self.connected && !matches!(current, Tab::Status | Tab::Activity) {
                            note(ui, "Start sharing to connect to the service and load this computer’s settings.");
                        }
                        match current {
                            Tab::Status => self.overview(ui),
                            Tab::Peers => self.computers(ui),
                            Tab::Layout => self.draw_layout(ui),
                            Tab::Audio => self.audio(ui),
                            Tab::Settings => self.settings(ui),
                            Tab::Activity => self.activity(ui),
                        }
                        ui.add_space(8.);
                    });
                });
            });
    }

    fn sharing_control(&mut self, ui: &mut Ui) {
        if !self.connected || matches!(self.state, DaemonState::Stopped) {
            let pending = self
                .start_requested
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
            if ui
                .add_enabled(
                    !pending,
                    action(if pending {
                        "Starting…"
                    } else if self.connected {
                        "Resume sharing"
                    } else {
                        "Start sharing"
                    }),
                )
                .clicked()
            {
                self.start();
            }
        } else {
            if ui
                .button("Pause sharing")
                .on_hover_text("Stops input and audio until you resume.")
                .clicked()
            {
                self.send(Cmd::Stop);
            }
            if matches!(
                self.state,
                DaemonState::Reconnecting { .. } | DaemonState::Crashed { .. }
            ) && ui.button("Retry now").clicked()
            {
                self.start();
            }
        }
    }

    pub(super) fn status(&self) -> (&'static str, &'static str, bool) {
        if !self.connected {
            return if self.launching_status.is_some()
                || self
                    .start_requested
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
            {
                (
                    "Starting Synbad",
                    "Connecting to the local sharing service.",
                    false,
                )
            } else if self.wanted() {
                (
                    "Service unavailable",
                    "Synbad will keep trying. Check Activity for details.",
                    false,
                )
            } else {
                (
                    "Ready to start",
                    "Start sharing to find computers on this network.",
                    false,
                )
            };
        }
        match self.state {
            DaemonState::Starting => ("Starting sharing", "Waiting for the input service.", false),
            DaemonState::Stopped => (
                "Sharing paused",
                "Input and audio are paused. Your computers stay paired.",
                false,
            ),
            DaemonState::Crashed { .. } => (
                "Restarting sharing",
                "Recovery is automatic. See Activity for the last error.",
                false,
            ),
            DaemonState::Reconnecting { .. } => (
                "Reconnecting",
                "Check that the other computer is awake and sharing.",
                false,
            ),
            DaemonState::Running { .. }
                if self.saved.role == NodeRole::Client && self.client_link =>
            {
                (
                    "Receiving input",
                    "Use the keyboard and mouse on the other computer.",
                    true,
                )
            }
            DaemonState::Running { .. }
                if self.saved.role == NodeRole::Server && !self.connected_peers.is_empty() =>
            {
                (
                    "Sharing input",
                    "Move the pointer across a linked edge to switch computers.",
                    true,
                )
            }
            DaemonState::Running { .. }
                if self.trusted_peers.is_empty() && self.saved.role == NodeRole::Server =>
            {
                (
                    "Connect your first computer",
                    "Open Synbad on both computers on the same network.",
                    false,
                )
            }
            DaemonState::Running { .. } if self.saved.role == NodeRole::Client => (
                "Waiting for input",
                "Waiting for a confirmed link to the selected keyboard.",
                false,
            ),
            DaemonState::Running { .. } => (
                "Waiting for a computer",
                "Choose this keyboard on the other computer, then arrange your screens.",
                false,
            ),
        }
    }

    fn overview(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        let (headline, help, live) = self.status();
        let first_run = self.connected
            && !live
            && self.trusted_peers.is_empty()
            && self.saved.screens.len() == 1
            && self.saved.role == NodeRole::Server
            && matches!(self.state, DaemonState::Running { .. });
        let needs_name = (self.saved.server_name == "this-machine" && first_run)
            || self
                .trusted_peers
                .values()
                .any(|p| p.display_name == self.saved.server_name)
            || self
                .discovered_peers
                .values()
                .any(|p| p.display_name == self.saved.server_name);
        surface(ui, |ui| {
            if first_run && needs_name {
                title(ui, "Name this computer");
                note(
                    ui,
                    "Choose a different name on each computer, then pair them on the same network.",
                );
            } else {
                badge(ui, headline, if live { c.ok } else { c.accent });
                note(ui, help);
            }
            crate::layout_editor::preview(ui, &self.saved, self.active_screen.as_deref());
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.connected,
                        action(if first_run && needs_name {
                            "Choose a name"
                        } else if self.trusted_peers.is_empty() {
                            "Add computer"
                        } else {
                            "Manage computers"
                        }),
                    )
                    .clicked()
                {
                    self.tab = if first_run && needs_name {
                        Tab::Settings
                    } else {
                        Tab::Peers
                    };
                }
                if first_run && needs_name && ui.button("Add computer").clicked() {
                    self.tab = Tab::Peers;
                }
                if !first_run && ui.button("Arrange screens").clicked() {
                    self.tab = Tab::Layout;
                }
                if let Some(name) = &self.active_screen {
                    note(ui, format!("Pointer on {name}"));
                }
            });
        });
        if self.connected && !live && self.saved.role == NodeRole::Server {
            surface(ui, |ui| {
                title(ui, "Set up your desk");
                if first_run {
                    note(
                        ui,
                        if needs_name {
                            "1. Choose a name in Settings and save it."
                        } else {
                            "1. Computer named. Open Synbad on the other computer."
                        },
                    );
                    note(
                        ui,
                        "2. Open Computers and pair the other computer. Check both codes.",
                    );
                    note(
                        ui,
                        "3. Choose a keyboard and arrange your screens in Layout.",
                    );
                } else if needs_name {
                    note(ui,"Give each computer a different name so you can tell them apart during pairing.");
                    if ui.button("Name this computer").clicked() {
                        self.tab = Tab::Settings;
                    }
                } else {
                    note(ui,"On the computer receiving input, choose Use its keyboard next to the source computer.");
                    if self.saved.links.is_empty() {
                        ui.colored_label(
                            c.warn,
                            "Open Layout and place the screens together to link their edges.",
                        );
                    }
                }
            });
        } else if self.saved.screens.len() > 1 && self.saved.links.is_empty() && self.connected {
            ui.colored_label(
                c.warn,
                "No screen edges are linked. Open Layout to place your computers together.",
            );
        }
        if first_run {
            return;
        }
        let online = self
            .trusted_peers
            .keys()
            .filter(|id| self.discovered_peers.contains_key(*id))
            .count();
        let audio = self
            .audio_peer_status
            .values()
            .filter(|p| p.sending_to_peer || p.receiving_from_peer)
            .count();
        let failed = self.sync_results.values().filter(|s| !s.ok).count();
        let items = [
            (
                "Computers",
                format!("{online} nearby · {} paired", self.trusted_peers.len()),
                Tab::Peers,
            ),
            (
                "Audio",
                if self.audio_last_error.is_some() && self.saved.audio.enabled {
                    "Needs attention".into()
                } else if self.saved.audio.enabled {
                    format!(
                        "{audio} active session{}",
                        if audio == 1 { "" } else { "s" }
                    )
                } else {
                    "Off".into()
                },
                Tab::Audio,
            ),
            (
                "Layout sync",
                if failed > 0 {
                    format!("{failed} failed")
                } else if !self.active_syncs.is_empty() {
                    "Syncing…".into()
                } else if !self.sync_results.is_empty() {
                    "Last sync succeeded".into()
                } else {
                    "No recent activity".into()
                },
                Tab::Activity,
            ),
        ];
        ui.columns(3, |cols| {
            for (col, (name, detail, to)) in cols.iter_mut().zip(items) {
                surface(col, |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(name).size(16.).color(c.accent))
                                .frame(false),
                        )
                        .clicked()
                    {
                        self.tab = to;
                    }
                    if to == Tab::Activity && failed > 0 {
                        ui.colored_label(c.error, detail);
                    } else {
                        note(ui, detail);
                    }
                });
            }
        });
        surface(ui, |ui| {
            title(ui, "Keyboard and mouse");
            if self.saved.role == NodeRole::Server {
                ui.label(format!("From {} · this computer", self.saved.server_name));
            } else {
                ui.label(format!("From {}", self.keyboard_name()));
            }
            if !self.connected_peers.is_empty() {
                note(
                    ui,
                    format!(
                        "Linked to {}",
                        self.connected_peers
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
            note(
                ui,
                if self.saved.clipboard_sharing {
                    "Clipboard sharing enabled"
                } else {
                    "Clipboard sharing disabled"
                },
            );
            if ui.button("Sharing settings").clicked() {
                self.tab = Tab::Settings;
            }
        });
    }

    fn activity(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        surface(ui, |ui| {
            title(ui, "Sharing service");
            badge(
                ui,
                self.status().0,
                if self.status().2 { c.ok } else { c.muted },
            );
            if self.connected {
                let detail = match self.state {
                    DaemonState::Running { pid } => format!("Core running · process {pid}"),
                    DaemonState::Starting => "Core starting".into(),
                    DaemonState::Stopped => "Core stopped".into(),
                    DaemonState::Crashed { exit_code } => {
                        format!("Core stopped unexpectedly · exit {exit_code:?}")
                    }
                    DaemonState::Reconnecting {
                        attempt,
                        next_retry_secs,
                    } => format!("Attempt {attempt} · retry interval {next_retry_secs} s"),
                };
                note(ui, detail);
                if ui.button("Restart sharing").clicked() {
                    self.send(Cmd::Restart);
                }
            }
            if let Some(e) = &self.last_error {
                ui.colored_label(c.error, e);
            }
        });
        surface(ui, |ui| {
            title(ui, "Layout sync");
            if self.active_syncs.is_empty() && self.sync_results.is_empty() {
                note(ui, "No sync results yet this session.");
            }
            for (id, dir) in &self.active_syncs {
                ui.label(format!("{} · {dir:?} sync", self.peer_label(id)));
            }
            for result in self.sync_results.values() {
                ui.colored_label(
                    if result.ok { c.ok } else { c.error },
                    format!(
                        "{} · {} s ago",
                        result.message,
                        result.at.elapsed().as_secs()
                    ),
                );
            }
        });
        surface(ui, |ui| {
            title(ui, "Core log");
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Filter");
                ui.add(
                    egui::TextEdit::singleline(&mut self.log_filter)
                        .hint_text("Filter messages")
                        .desired_width(220.),
                )
                .labelled_by(label.id);
                if ui.button("Copy filtered log").clicked() {
                    ui.output_mut(|o| {
                        o.copied_text = self
                            .log
                            .iter()
                            .filter(|s| s.contains(&self.log_filter))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n")
                    });
                }
            });
            note(
                ui,
                "Logs may contain device names and network addresses. Review before sharing.",
            );
            let lines: Vec<_> = self
                .log
                .iter()
                .filter(|s| s.contains(&self.log_filter))
                .map(String::as_str)
                .collect();
            if lines.is_empty() {
                note(ui, "No matching messages.");
                return;
            }
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            ui.spacing_mut().item_spacing.y = 3.;
            ScrollArea::both()
                .id_source("logs")
                .max_height(250.)
                .stick_to_bottom(true)
                .show_rows(ui, height, lines.len(), |ui, range| {
                    for i in range {
                        ui.add(
                            egui::Label::new(RichText::new(lines[i]).monospace())
                                .wrap(false)
                                .selectable(true),
                        );
                    }
                });
        });
    }
}
