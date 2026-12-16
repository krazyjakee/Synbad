//! Separate the confirmed configuration from the editable copy. Writes
//! are serialized so a whole-config save never races a live audio edit.
use super::{Cmd, Config, SynbadApp};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use synbad_config::NodeRole;
use synbad_ipc::DiscoveredPeer;

impl SynbadApp {
    pub(super) fn wanted(&self) -> bool {
        self.ipc.daemon_wanted.load(Ordering::Relaxed)
    }

    pub(super) fn start(&mut self) {
        if !self.connected {
            if self
                .start_requested
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
            {
                return;
            }
            self.start_requested = Some(Instant::now());
            self.ipc.daemon_wanted.store(true, Ordering::Relaxed);
            let _ = self.ipc.wake.try_send(());
        }
        self.last_error = None;
        self.send(Cmd::Start);
    }

    pub(super) fn busy(&self) -> bool {
        self.saving.is_some() || self.audio_write.is_some() || self.adjusting_gain
    }

    pub(super) fn dirty(&self) -> bool {
        self.rename_draft.is_some()
            || self.config != self.saved && {
                let mut draft = self.config.clone();
                draft.audio = self.saved.audio.clone();
                draft != self.saved
            }
    }

    pub(super) fn receive_config(&mut self, mut incoming: Config) {
        // An audio echo must neither discard a layout draft nor create
        // a spurious remote-edit conflict.
        if self.audio_write.is_some() || self.adjusting_gain {
            incoming.audio = self.saved.audio.clone();
        } else {
            self.config.audio = incoming.audio.clone();
            self.saved.audio = incoming.audio.clone();
        }
        if self.saving.as_ref() == Some(&incoming) {
            self.pending_remote_config = None;
            return;
        }
        if self.dirty() || self.saving.is_some() || self.layout.is_dragging() {
            self.pending_remote_config = (incoming != self.saved).then_some(incoming);
        } else {
            self.saved = incoming.clone();
            self.config = incoming;
            self.pending_remote_config = None;
        }
    }

    pub(super) fn discard(&mut self) {
        if let Some(c) = self.pending_remote_config.take() {
            self.saved = c;
        }
        self.rename_draft = None;
        self.config = self.saved.clone();
        self.layout.reset_view();
        self.last_error = None;
        self.last_reconcile = None;
    }

    pub(super) fn save(&mut self, start: bool) {
        if self.busy() || !self.connected {
            return;
        }
        if let Some(name) = self.rename_draft.as_deref() {
            let result = if self
                .trusted_peers
                .values()
                .any(|p| p.display_name == name.trim())
            {
                Err("A paired computer already has this name.")
            } else {
                rename(&mut self.config, name)
            };
            if let Err(e) = result {
                self.last_error = Some(e.into());
                return;
            }
            self.rename_draft = None;
        }
        if let Err(err) = self.config.validate() {
            self.last_error = Some(err.to_string());
            return;
        }
        self.last_error = None;
        self.start_after_save = start;
        // When explicitly overwriting, the latest remote version becomes
        // the discard target if the write fails. A newer update arriving
        // during this request must still be shown after acknowledgement.
        if let Some(remote) = self.pending_remote_config.take() {
            self.saved = remote;
        }
        self.saving = Some(self.config.clone());
        self.send(Cmd::SetConfig(self.config.clone()));
    }

    pub(super) fn save_audio(&mut self) {
        if !self.connected || self.busy() || self.config.audio == self.saved.audio {
            return;
        }
        self.audio_write = Some(self.config.audio.clone());
        self.send(Cmd::SetAudioConfig(self.config.audio.clone()));
    }

    pub(super) fn finish_write(&mut self, audio: bool, error: Option<String>) {
        if audio {
            if let Some(sent) = self.audio_write.take() {
                if let Some(e) = error {
                    self.config.audio = self.saved.audio.clone();
                    self.audio_last_error = Some(format!("Audio settings could not be saved. {e}"));
                } else {
                    self.saved.audio = sent;
                    if let Some(remote) = &mut self.pending_remote_config {
                        remote.audio = self.saved.audio.clone();
                    }
                }
            }
            return;
        }
        let Some(sent) = self.saving.take() else {
            return;
        };
        let start = std::mem::take(&mut self.start_after_save);
        if let Some(e) = error {
            self.last_error = Some(format!("Changes could not be saved. {e}"));
            return;
        }
        if sent.autostart != self.saved.autostart {
            self.ipc
                .daemon_wanted
                .store(sent.autostart, Ordering::Relaxed);
        }
        self.saved = sent;
        self.last_reconcile = None;
        if start {
            self.start();
        }
    }

    pub(super) fn use_keyboard(&mut self, peer: Option<&DiscoveredPeer>) {
        if self.dirty() || self.busy() || !self.connected || self.pending_remote_config.is_some() {
            return;
        }
        if let Some(p) = peer {
            self.config.role = NodeRole::Client;
            self.config.server_address = Some(synbad_config::host_port(&p.host, p.core_port));
        } else {
            self.config.role = NodeRole::Server;
            self.config.server_address = None;
        }
        self.save(true);
    }
}

/// Rename the local screen and its edges as a single draft edit.
pub(super) fn rename(cfg: &mut Config, name: &str) -> Result<(), &'static str> {
    let name = name.trim();
    if name.len() > 63 || name.contains('.') {
        return Err("Use a shorter name without periods so nearby computers see the same name.");
    }
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, ':' | '#' | '='))
    {
        return Err("Use a name without spaces, colons, # or =.");
    }
    if name == cfg.server_name {
        return Ok(());
    }
    if cfg.screens.iter().any(|s| s.name == name) {
        return Err("That name already belongs to another screen.");
    }
    let old = &cfg.server_name;
    let screen = cfg
        .screens
        .iter_mut()
        .find(|s| s.name == *old)
        .ok_or("Local screen missing.")?;
    screen.name = name.into();
    for link in &mut cfg.links {
        if link.from == *old {
            link.from = name.into();
        }
        if link.to == *old {
            link.to = name.into();
        }
    }
    cfg.server_name = name.into();
    Ok(())
}
