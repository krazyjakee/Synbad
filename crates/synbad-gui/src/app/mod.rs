//! Desktop navigation, shared state and IPC event handling.
mod changes;
mod computers;
mod layout;
mod preferences;
pub(crate) mod theme;
mod views;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use eframe::CreationContext;

use synbad_config::{paths, AudioConfig, Config, MonitorInfo, Screen};
use synbad_ipc::{
    AudioDeviceInfo, DaemonState, DiscoveredPeer, PeerAudioStatus, SyncDirection, TrustedPeer,
};

use crate::ipc_thread::{self, Cmd, IpcHandle, Update};
use crate::layout_editor::LayoutEditor;
use crate::monitors;
use crate::single_instance;
use crate::tray;
use crate::update::{self, UpdateState};

/// How often the GUI re-checks for monitor changes and unmapped trusted
/// peers. Cheap to run — display-info is a couple of syscalls and the
/// peer pass is O(trusted_peers). Picked to be responsive to a user
/// plugging/unplugging a monitor without flooding the daemon with
/// SetConfig calls.
const RECONCILE_INTERVAL_SECS: u64 = 5;

pub(super) const LOG_CAP: usize = 1000;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Tab {
    Status,
    Layout,
    Peers,
    Audio,
    Settings,
    Activity,
}

/// One pending pairing session waiting for the user's accept/decline.
#[derive(Debug, Clone)]
pub struct PendingPairing {
    pub session_id: String,
    pub peer_machine_id: String,
    pub peer_display_name: String,
    pub peer_fingerprint: String,
    pub verification_code: String,
}

pub struct SynbadApp {
    pub(super) ipc: IpcHandle,
    pub(super) tab: Tab,

    pub(super) connected: bool,
    pub(super) last_error: Option<String>,
    /// Soft "we're booting synbadd right now" status. Set by the IPC
    /// thread between firing off a spawn and the socket becoming
    /// reachable. Rendered in a neutral colour so the user doesn't see
    /// a red "could not connect" while the daemon is still coming up.
    pub(super) launching_status: Option<String>,
    pub(super) state: DaemonState,
    pub(super) log: VecDeque<String>,

    // Live audio has a separate acknowledgement from staged settings.
    config: Config,
    saved: Config,
    saving: Option<Config>,
    audio_write: Option<AudioConfig>,
    adjusting_gain: bool,
    start_after_save: bool,
    pending_remote_config: Option<Config>,
    client_link: bool,
    confirm_forget: Option<String>,
    pairing_wait: Option<(String, Instant)>,
    confirm_exit: bool,
    rename_draft: Option<String>,
    log_filter: String,
    start_requested: Option<Instant>,

    pub(super) layout: LayoutEditor,
    pub(super) new_screen_name: String,

    /// Names of remote screens currently handshake-confirmed by the Core.
    /// Derived from log-line parsing in the daemon — not authoritative.
    pub(super) connected_peers: BTreeSet<String>,
    /// Name of the screen the cursor is currently on (server role).
    pub(super) active_screen: Option<String>,

    /// LAN-discovered peers from mDNS, keyed by machine_id (sorted via
    /// BTreeMap so the GUI renders in a stable order).
    pub(super) discovered_peers: BTreeMap<String, DiscoveredPeer>,
    /// Peers the user has paired with, keyed by machine_id.
    pub(super) trusted_peers: BTreeMap<String, TrustedPeer>,
    /// Pairing requests are presented in arrival order, one at a time.
    pub(super) pending_pairings: Vec<PendingPairing>,
    /// Local machine UUID and short fingerprint for the "this is us"
    /// header in the Peers tab.
    pub(super) local_machine_id: Option<String>,
    pub(super) local_fingerprint: Option<String>,

    /// Tray installed → close button minimizes to tray instead of exiting.
    tray: Option<tray::TrayHandle>,
    sidebar_icon: Option<egui::TextureHandle>,
    /// User explicitly chose Quit (via tray or future menu item). Lets us
    /// distinguish a real exit from a close-to-tray click.
    pub(super) quitting: bool,
    /// Set once we've told the daemon to shut down, so a multi-frame close
    /// (tray Quit queues a Close that lands next frame) doesn't fire the
    /// blocking shutdown request more than once.
    pub(super) daemon_shutdown_sent: bool,
    /// Receiver fed by the single-instance listener thread. A second
    /// launcher click ping arrives here; we react by raising and focusing
    /// the window, same as the tray's "Show Synbad".
    pub(super) show_rx: Option<crossbeam_channel::Receiver<()>>,

    /// Peers we currently have an open sync session with, keyed by
    /// machine_id with their direction so the UI can show "syncing"
    /// while the session is in flight.
    pub(super) active_syncs: BTreeMap<String, SyncDirection>,
    /// Keep failures until a successful sync with that same computer.
    sync_results: BTreeMap<String, SyncStatus>,

    /// Whether the Updates modal is currently visible. Toggled by the tray
    /// menu's "Check for updates…" entry and the Settings tab button.
    pub(super) show_update_dialog: bool,
    /// State machine for the in-progress update flow (check or install).
    /// `None` means we haven't opened the dialog yet this session.
    pub(super) update_state: Option<UpdateState>,

    /// Snapshot of locally-attached monitors, refreshed periodically.
    /// Mirrored into `config.screens[server_name].monitors` whenever a
    /// difference is detected so the layout reflects real hardware.
    pub(super) local_monitors: Vec<MonitorInfo>,
    /// Wall-clock of the most recent monitor / auto-populate pass. Drives
    /// the [`RECONCILE_INTERVAL_SECS`] tick from inside `update`.
    pub(super) last_reconcile: Option<Instant>,

    /// Cached audio device list, refreshed on entering the Audio tab and
    /// when the daemon reports a `DevicesChanged` event.
    pub(super) audio_input_devices: Vec<AudioDeviceInfo>,
    pub(super) audio_output_devices: Vec<AudioDeviceInfo>,
    /// Per-peer audio session status, keyed by machine_id.
    pub(super) audio_peer_status: BTreeMap<String, PeerAudioStatus>,
    /// Sticky audio error from the daemon, dismissable in the Audio tab.
    pub(super) audio_last_error: Option<String>,
    /// True once we've fetched the device list at least once. Lets the
    /// tab show "loading…" until the daemon replies.
    pub(super) audio_devices_loaded: bool,
}

#[derive(Debug, Clone)]
struct SyncStatus {
    message: String,
    ok: bool,
    at: Instant,
}

// Bootstrap an already-running client from the most recent connection
// evidence. If the log has rolled over, wait for fresh evidence.
fn state_is_linked(state: &DaemonState, tail: &[String]) -> bool {
    matches!(state, DaemonState::Running { .. })
        && tail
            .iter()
            .rev()
            .find_map(|line| {
                if synbad_ipc::log_parse::is_client_connected(line) {
                    Some(true)
                } else if synbad_ipc::log_parse::is_client_server_disconnect(line) {
                    Some(false)
                } else {
                    None
                }
            })
            .unwrap_or(false)
}

impl SynbadApp {
    pub fn new(
        cc: &CreationContext<'_>,
        tray: Option<tray::TrayHandle>,
        show_rx: Option<crossbeam_channel::Receiver<()>>,
    ) -> Self {
        let egui_ctx = cc.egui_ctx.clone();
        theme::install(&egui_ctx, egui_ctx.style().visuals.dark_mode);
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || egui_ctx.request_repaint());
        let ipc = ipc_thread::spawn(paths::ipc_socket(), repaint);

        Self::with_ipc(ipc, tray, show_rx, monitors::enumerate())
    }

    fn with_ipc(
        ipc: IpcHandle,
        tray: Option<tray::TrayHandle>,
        show_rx: Option<crossbeam_channel::Receiver<()>>,
        local_monitors: Vec<MonitorInfo>,
    ) -> Self {
        SynbadApp {
            ipc,
            tab: Tab::Status,
            connected: false,
            last_error: None,
            launching_status: None,
            state: DaemonState::Stopped,
            log: VecDeque::with_capacity(LOG_CAP),
            config: Config::default(),
            saved: Config::default(),
            saving: None,
            audio_write: None,
            adjusting_gain: false,
            start_after_save: false,
            client_link: false,
            confirm_forget: None,
            pairing_wait: None,
            confirm_exit: false,
            rename_draft: None,
            log_filter: String::new(),
            start_requested: None,
            pending_remote_config: None,
            layout: LayoutEditor::default(),
            new_screen_name: String::new(),
            connected_peers: BTreeSet::new(),
            active_screen: None,
            discovered_peers: BTreeMap::new(),
            trusted_peers: BTreeMap::new(),
            pending_pairings: Vec::new(),
            local_machine_id: None,
            local_fingerprint: None,
            tray,
            sidebar_icon: None,
            quitting: false,
            daemon_shutdown_sent: false,
            show_rx,
            active_syncs: BTreeMap::new(),
            sync_results: BTreeMap::new(),
            show_update_dialog: false,
            update_state: None,
            local_monitors,
            last_reconcile: None,
            audio_input_devices: Vec::new(),
            audio_output_devices: Vec::new(),
            audio_peer_status: BTreeMap::new(),
            audio_last_error: None,
            audio_devices_loaded: false,
        }
    }

    // Match winit's default Linux backend selection, including nested
    // compositors whose display names don't contain the word "wayland".
    fn uses_wayland() -> bool {
        cfg!(target_os = "linux")
            && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
                .iter()
                .any(|name| std::env::var_os(name).is_some_and(|s| !s.is_empty()))
    }

    fn show_window(ctx: &egui::Context) {
        if Self::uses_wayland() {
            // Wayland leaves activation to the compositor. winit uses
            // xdg-activation for attention requests and ignores Focus.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    /// Drain SHOW pings from the single-instance listener and raise the
    /// window for each one. Always called in the update loop so a second
    /// launcher click immediately surfaces this process.
    fn drain_show_requests(&self, ctx: &egui::Context) {
        let Some(rx) = self.show_rx.as_ref() else {
            return;
        };
        let mut raised = false;
        while let Ok(()) = rx.try_recv() {
            raised = true;
        }
        if raised {
            Self::show_window(ctx);
        }
    }

    fn drain_tray(&mut self, ctx: &egui::Context) {
        while let Some(id) = self
            .tray
            .as_ref()
            .and_then(tray::TrayHandle::try_recv_menu_id)
        {
            match id.as_str() {
                tray::MENU_ID_SHOW => {
                    Self::show_window(ctx);
                }
                tray::MENU_ID_CHECK_UPDATES => {
                    // Bring the window forward so the user sees the modal
                    // even if they clicked from a hidden/minimized state.
                    Self::show_window(ctx);
                    self.open_update_dialog(ctx);
                }
                tray::MENU_ID_QUIT => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }
    }

    /// Open the Updates modal and auto-kick a check if we don't already
    /// have a result on screen. Re-clicking while the modal is open is a
    /// no-op other than ensuring it's visible.
    pub(super) fn open_update_dialog(&mut self, ctx: &egui::Context) {
        self.show_update_dialog = true;
        let needs_check = matches!(
            self.update_state,
            None | Some(UpdateState::CheckFailed(_)) | Some(UpdateState::InstallFailed(_))
        );
        if needs_check {
            self.update_state = Some(update::spawn_check(ctx));
        }
    }

    /// Intercept the window close to minimize-to-tray, unless the user
    /// explicitly chose Quit. Tray-less builds get default close behavior.
    /// On a real exit (no tray, or Quit chosen) we take the daemon down
    /// with us so a GUI-spawned `synbadd` doesn't linger.
    fn handle_close(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if self.tray.is_some() && !self.quitting {
            if close_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                // Wayland ignores Visible(false). Minimize so the user
                // can also restore the window from the desktop switcher.
                ctx.send_viewport_cmd(if Self::uses_wayland() {
                    egui::ViewportCommand::Minimized(true)
                } else {
                    egui::ViewportCommand::Visible(false)
                });
            }
            return;
        }
        if close_requested || self.quitting {
            if self.dirty() || self.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                Self::show_window(ctx);
                self.confirm_exit = true;
                self.quitting = false;
                return;
            }
            self.shutdown_daemon_once();
        }
    }

    /// Tell the daemon to exit, at most once per process. Blocking but
    /// bounded (see [`ipc_thread::shutdown_daemon`]); only ever called on
    /// the way out. Always runs — `synbadd` is GUI-only, so when the GUI
    /// closes the daemon should go with it regardless of the autostart
    /// setting (which controls *startup*, not shutdown).
    fn shutdown_daemon_once(&mut self) {
        if self.daemon_shutdown_sent {
            return;
        }
        self.daemon_shutdown_sent = true;
        ipc_thread::shutdown_daemon(paths::ipc_socket());
    }

    fn drain_ipc(&mut self) {
        while let Ok(upd) = self.ipc.update_rx.try_recv() {
            match upd {
                Update::Connected => {
                    self.connected = true;
                    self.start_requested = None;
                    self.last_error = None;
                    self.launching_status = None;
                }
                Update::Disconnected(msg) => {
                    self.connected = false;
                    self.connected_peers.clear();
                    self.active_screen = None;
                    self.active_syncs.clear();
                    self.pending_pairings.clear();
                    self.discovered_peers.clear();
                    self.audio_peer_status.clear();
                    self.client_link = false;
                    self.audio_devices_loaded = false;
                    self.pairing_wait = None;
                    if self.wanted() {
                        self.last_error = Some(msg);
                    }
                    self.launching_status = None;
                }
                Update::Launching(msg) => {
                    // The IPC thread only emits Launching when its most
                    // recent spawn attempt succeeded, so any pinned
                    // launch-failure error is now stale — clear it.
                    self.connected = false;
                    self.launching_status = Some(msg);
                    self.last_error = None;
                }
                Update::Status {
                    state,
                    recent_log,
                    connected_peers,
                    active_screen,
                } => {
                    self.state = state;
                    self.client_link = state_is_linked(&self.state, &recent_log);
                    self.connected_peers = connected_peers.into_iter().collect();
                    self.active_screen = active_screen;
                    self.log.clear();
                    for l in recent_log {
                        self.push_log(l);
                    }
                }
                Update::Config(c) => self.receive_config(c),
                Update::WriteFinished { audio, error } => self.finish_write(audio, error),
                Update::ClientLink(connected) => self.client_link = connected,
                Update::StateChanged(s) => {
                    // The Core is gone — peers can't survive that.
                    if !matches!(s, DaemonState::Running { .. }) {
                        self.connected_peers.clear();
                        self.active_screen = None;
                        self.client_link = false;
                    }
                    self.state = s;
                }
                Update::Error(e) => {
                    self.last_error = Some(e);
                    self.pairing_wait = None;
                    self.start_requested = None;
                }
                Update::PeerConnected(name) => {
                    self.connected_peers.insert(name);
                }
                Update::PeerDisconnected(name) => {
                    self.connected_peers.remove(&name);
                }
                Update::ActiveScreen(name) => {
                    self.active_screen = Some(name);
                }
                Update::PeerDiscovered(peer) => {
                    self.discovered_peers.insert(peer.machine_id.clone(), peer);
                }
                Update::PeerLost(id) => {
                    self.discovered_peers.remove(&id);
                }
                Update::PeerSnapshot(peers) => {
                    self.discovered_peers.clear();
                    for p in peers {
                        self.discovered_peers.insert(p.machine_id.clone(), p);
                    }
                }
                Update::LocalIdentity {
                    machine_id,
                    fingerprint,
                } => {
                    self.local_machine_id = Some(machine_id);
                    self.local_fingerprint = Some(fingerprint);
                }
                Update::PairingProposed {
                    session_id,
                    peer_machine_id,
                    peer_display_name,
                    peer_fingerprint,
                    verification_code,
                } => {
                    self.pairing_wait = None;
                    self.pending_pairings.push(PendingPairing {
                        session_id,
                        peer_machine_id,
                        peer_display_name,
                        peer_fingerprint,
                        verification_code,
                    });
                }
                Update::PairingCompleted(peer) => {
                    self.pairing_wait = None;
                    self.tab = Tab::Peers;
                    // Drop any pending dialog for this peer (the
                    // confirmation it represented just succeeded).
                    self.pending_pairings
                        .retain(|p| p.peer_machine_id != peer.machine_id);
                    self.trusted_peers.insert(peer.machine_id.clone(), peer);
                    // Force the next `update` frame to reconcile instead
                    // of waiting out the interval — the user expects the
                    // peer to slot into their layout immediately.
                    self.last_reconcile = None;
                }
                Update::PairingFailed { session_id, reason } => {
                    self.pending_pairings.retain(|p| p.session_id != session_id);
                    self.pairing_wait = None;
                    self.last_error = Some(format!("Pairing failed. {}", reason));
                }
                Update::TrustedSnapshot(peers) => {
                    self.trusted_peers.clear();
                    for p in peers {
                        self.trusted_peers.insert(p.machine_id.clone(), p);
                    }
                }
                Update::TrustRevoked(id) => {
                    self.trusted_peers.remove(&id);
                    self.sync_results.remove(&id);
                    self.audio_peer_status.remove(&id);
                    self.active_syncs.remove(&id);
                }
                Update::SyncStarted {
                    peer_machine_id,
                    direction,
                } => {
                    self.active_syncs.insert(peer_machine_id, direction);
                }
                Update::SyncCompleted {
                    peer_machine_id,
                    direction,
                    updated,
                } => {
                    self.active_syncs.remove(&peer_machine_id);
                    let name = self.peer_label(&peer_machine_id);
                    let verb = match direction {
                        SyncDirection::Outbound => "pushed to",
                        SyncDirection::Inbound => "received from",
                    };
                    let detail = if updated { "merged" } else { "no changes" };
                    self.sync_results.insert(
                        peer_machine_id,
                        SyncStatus {
                            message: format!("config {} {} ({})", verb, name, detail),
                            ok: true,
                            at: Instant::now(),
                        },
                    );
                }
                Update::SyncFailed {
                    peer_machine_id,
                    direction,
                    reason,
                } => {
                    self.active_syncs.remove(&peer_machine_id);
                    let name = self.peer_label(&peer_machine_id);
                    let dir = match direction {
                        SyncDirection::Outbound => "to",
                        SyncDirection::Inbound => "from",
                    };
                    self.sync_results.insert(
                        peer_machine_id,
                        SyncStatus {
                            message: format!("config sync {} {} failed: {}", dir, name, reason),
                            ok: false,
                            at: Instant::now(),
                        },
                    );
                }
                Update::AudioDevices { input, output } => {
                    self.audio_input_devices = input;
                    self.audio_output_devices = output;
                    self.audio_devices_loaded = true;
                }
                Update::AudioDevicesChanged => {
                    // Eagerly refresh — the daemon's heads-up doesn't carry
                    // the new list, and a stale dropdown is worse than a
                    // small extra IPC call.
                    self.send(Cmd::ListAudioDevices);
                }
                Update::AudioPeerStatus(status) => {
                    self.audio_peer_status
                        .insert(status.machine_id.clone(), status);
                }
                Update::AudioPeerRemoved(machine_id) => {
                    self.audio_peer_status.remove(&machine_id);
                }
                Update::AudioStatusSnapshot(peers) => {
                    self.audio_peer_status.clear();
                    for p in peers {
                        self.audio_peer_status.insert(p.machine_id.clone(), p);
                    }
                }
                Update::AudioError { peer, message } => {
                    self.audio_last_error = Some(match peer {
                        Some(p) => format!("{}: {}", self.peer_label(&p), message),
                        None => message,
                    });
                }
            }
        }
    }

    /// Display label for a peer, preferring the trusted/discovered display
    /// name and falling back to the raw machine_id if we have no metadata.
    pub(super) fn peer_label(&self, machine_id: &str) -> String {
        if let Some(p) = self.trusted_peers.get(machine_id) {
            return p.display_name.clone();
        }
        if let Some(p) = self.discovered_peers.get(machine_id) {
            return p.display_name.clone();
        }
        machine_id.to_string()
    }

    /// Never persist an unfinished edit as part of a monitor or pairing update.
    fn reconcile(&mut self) {
        if !self.connected {
            return;
        }
        if self.dirty() || self.busy() || self.pending_remote_config.is_some() {
            // Don't fight a banner we haven't resolved yet.
            return;
        }
        if self.layout.is_dragging() {
            return;
        }

        let mut changed = false;

        // Refresh local monitors. Re-enumeration is cheap; the diff lets
        // us avoid pointless SetConfig round-trips.
        let fresh = monitors::enumerate();
        if fresh != self.local_monitors {
            self.local_monitors = fresh;
        }

        if let Some(screen) = self
            .config
            .screens
            .iter_mut()
            .find(|s| s.name == self.config.server_name)
        {
            if screen.monitors != self.local_monitors {
                screen.monitors = self.local_monitors.clone();
                changed = true;
            }
        }

        // Auto-populate paired peers as screens. Server-driven: we only
        // append peers we've already paired with. The peer's own GUI is
        // responsible for filling in *its* monitors on its own pass — sync
        // delivers that update to us, and the per-field LWW resolves any
        // race.
        let mut known: BTreeSet<&str> = self
            .config
            .screens
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        let mut to_add: Vec<String> = Vec::new();
        for peer in self.trusted_peers.values() {
            if peer.display_name == self.config.server_name {
                // The peer happens to share our name — skip rather than
                // collide. The user can rename either side.
                continue;
            }
            if known.insert(peer.display_name.as_str()) {
                to_add.push(peer.display_name.clone());
            }
        }
        if !to_add.is_empty() {
            for name in to_add {
                let idx = self.config.screens.len() as i32;
                self.config.screens.push(Screen {
                    name,
                    aliases: vec![],
                    position: synbad_config::GridPosition {
                        x: (idx % 3) * 200,
                        y: (idx / 3) * 160,
                        w: 160,
                        h: 120,
                    },
                    monitors: vec![],
                });
            }
            changed = true;
        }

        if changed {
            // Push immediately rather than waiting for the user to hit
            // Apply: monitor info and auto-added peers are infra-level,
            // not creative edits, and persisting them is what makes the
            // sync visible on the other side.
            self.save(false);
        }
    }

    fn push_log(&mut self, line: String) {
        ipc_thread::append_log(&mut self.log, line);
    }

    pub(super) fn send(&self, cmd: Cmd) {
        let _ = self.ipc.cmd_tx.send(cmd);
    }
}

impl eframe::App for SynbadApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_ipc();
        // Log-only IPC traffic never schedules a redraw. When watching the
        // tail, take batches at a human-readable cadence.
        if self.tab == Tab::Activity && ctx.input(|input| input.viewport().minimized != Some(true))
        {
            let lines = std::mem::take(&mut *self.ipc.logs.lock().unwrap());
            for line in lines {
                self.push_log(line);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        self.drain_tray(ctx);
        self.drain_show_requests(ctx);
        self.handle_close(ctx);
        update::poll(&mut self.update_state);

        // Periodic reconcile pass — monitor enumeration + paired-peer
        // backfill. Cheap, so the cadence is short.
        let should_reconcile = match self.last_reconcile {
            None => true,
            Some(t) => t.elapsed().as_secs() >= RECONCILE_INTERVAL_SECS,
        };
        if should_reconcile {
            self.last_reconcile = Some(Instant::now());
            self.reconcile();
        }
        // Keep ticking even when the user isn't interacting so monitor
        // changes (plug/unplug) and newly-paired peers show up without
        // requiring a click.
        ctx.request_repaint_after(std::time::Duration::from_secs(RECONCILE_INTERVAL_SECS));
        // While a worker is running, ask egui to repaint at ~30 Hz so the
        // progress bar moves on its own without depending on user input.
        if update::in_flight(&self.update_state) {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }

        if self.adjusting_gain
            && (self.tab != Tab::Audio || self.confirm_exit || !ctx.input(|i| i.focused))
        {
            self.adjusting_gain = false;
            self.save_audio();
        }
        self.shell(ctx);
        self.dialogs(ctx);

        // Updates modal — same layering reason, plus it has its own state
        // machine so we always poll/draw it even when the user is on the
        // Status tab.
        if self.show_update_dialog && !self.has_dialog() {
            let action = update::draw_modal(
                ctx,
                &mut self.show_update_dialog,
                &self.update_state,
                env!("CARGO_PKG_VERSION"),
            );
            match action {
                update::Action::None => {}
                update::Action::Close => {
                    self.show_update_dialog = false;
                }
                update::Action::Check => {
                    self.update_state = Some(update::spawn_check(ctx));
                }
                update::Action::Install(info) => {
                    self.update_state = Some(update::spawn_install(ctx, info));
                }
                update::Action::Relaunch { exe } => {
                    if self.dirty() || self.busy() {
                        self.show_update_dialog = false;
                        self.last_error=Some("Save or discard changes before relaunching. Open Updates again when ready.".into());
                    } else {
                        self.relaunch_after_update(&exe);
                    }
                }
            }
        }
    }
}

impl SynbadApp {
    /// Bounce the daemon supervisor, spawn a fresh GUI from `exe`, and exit
    /// this process. Called from the post-install dialog so the user picks
    /// up the new binary without manually quitting + reopening (which on
    /// Linux/macOS would just forward to this still-running process via the
    /// single-instance socket).
    ///
    /// The single-instance socket is unlinked first so the freshly-spawned
    /// process can bind cleanly. Daemon restart errors are logged but don't
    /// block the relaunch — a missing supervisor (e.g. `cargo run` builds
    /// with no systemd unit installed) shouldn't trap the user inside the
    /// old binary.
    fn relaunch_after_update(&mut self, exe: &std::path::Path) {
        let _ = std::fs::remove_file(single_instance::default_socket_path());

        // Send the running daemon a Shutdown over IPC before bouncing the
        // supervisor. The GUI typically spawns `synbadd` directly as a
        // detached child (see ipc_thread::spawn_daemon), in which case the
        // supervisor call below is a no-op and skipping this leaves an
        // orphaned old-binary daemon clinging to the IPC socket. For
        // supervisor-managed installs the daemon exits and the supervisor
        // restarts it on the new binary — `restart_daemon` then either
        // succeeds again or fails harmlessly.
        self.shutdown_daemon_once();

        if let Err(e) = synbad_update::restart_daemon() {
            tracing::warn!(
                error = ?e,
                "failed to restart daemon supervisor; new binary will take effect on next manual restart",
            );
        }

        match synbad_update::spawn_self(exe) {
            Ok(()) => {
                tracing::info!(?exe, "spawned replacement synbad-gui; exiting");
                // Hard exit: skipping eframe's normal shutdown is fine here
                // because the new GUI will install its own tray + bind its
                // own IPC socket and the daemon was already shut down above.
                std::process::exit(0);
            }
            Err(e) => {
                tracing::error!(
                    error = ?e,
                    "failed to spawn replacement GUI; staying in the old binary",
                );
                self.last_error = Some(format!("relaunch failed: {e:#}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::{unbounded, Receiver};
    use std::sync::atomic::AtomicBool;

    fn fixture() -> (SynbadApp, Receiver<Cmd>) {
        let (cmd_tx, commands) = unbounded();
        let ipc = IpcHandle {
            cmd_tx,
            update_rx: unbounded().1,
            wake: unbounded().0,
            logs: Default::default(),
            daemon_wanted: Arc::new(AtomicBool::new(true)),
        };
        let mut app = SynbadApp::with_ipc(ipc, None, None, vec![]);
        app.connected = true;
        (app, commands)
    }

    #[test]
    fn discard_and_reconcile_never_publish_a_draft() {
        let (mut app, commands) = fixture();
        app.config.autostart = false;
        app.config.clipboard_sharing = false;
        app.rename_draft = Some("Studio".into());
        app.reconcile();
        app.discard();
        assert!(commands.is_empty());
        assert!(app.wanted());
        assert!(!app.dirty());
        assert_eq!(app.config, Config::default());
    }

    #[test]
    fn rejected_save_is_retryable_and_rename_preserves_links() {
        let (mut app, commands) = fixture();
        let mut other = app.config.screens[0].clone();
        other.name = "Other".into();
        app.config.screens.push(other);
        app.config.links.push(synbad_config::Link {
            from: app.config.server_name.clone(),
            side: synbad_config::Side::Left,
            to: "Other".into(),
        });
        app.rename_draft = Some("Studio".into());
        app.save(false);
        assert!(matches!(commands.try_recv(), Ok(Cmd::SetConfig(_))));
        app.finish_write(false, Some("Rejected".into()));
        assert!(app.dirty());
        assert_eq!(app.config.links[0].from, "Studio");
        app.save(false);
        app.finish_write(false, None);
        assert!(!app.dirty());
        app.saved.validate().unwrap();
    }

    #[test]
    fn audio_acknowledgement_keeps_unrelated_draft() {
        let (mut app, commands) = fixture();
        app.config.clipboard_sharing = false;
        app.adjusting_gain = true;
        for n in 1..=45 {
            app.config.audio.input_gain = 1. + n as f32 / 50.;
            app.save_audio();
        }
        assert!(commands.is_empty());
        app.adjusting_gain = false;
        app.save_audio();
        let Cmd::SetAudioConfig(audio) = commands.try_recv().unwrap() else {
            panic!("expected audio write")
        };
        let mut incoming = app.saved.clone();
        incoming.audio = audio.clone();
        app.receive_config(incoming);
        app.finish_write(true, None);
        assert!(app.dirty() && app.pending_remote_config.is_none());
        app.discard();
        assert_eq!(app.config.audio, audio);
        assert!(app.config.clipboard_sharing);
        assert!(commands.is_empty());
    }

    #[test]
    fn remote_update_waits_for_discard() {
        let (mut app, _commands) = fixture();
        app.config.clipboard_sharing = false;
        let mut incoming = app.saved.clone();
        incoming.port = 12345;
        app.receive_config(incoming.clone());
        assert_ne!(app.config, incoming);
        app.discard();
        assert_eq!(app.config, incoming);
    }

    #[test]
    fn save_acknowledgement_does_not_hide_a_newer_remote_edit() {
        let (mut app, _) = fixture();
        app.config.clipboard_sharing = false;
        app.save(false);
        let mut remote = app.config.clone();
        remote.port = 12345;
        app.receive_config(remote.clone());
        app.finish_write(false, None);
        assert_eq!(app.pending_remote_config.as_ref(), Some(&remote));
        app.discard();
        assert_eq!(app.config, remote);
    }

    #[test]
    fn rejected_overwrite_can_still_load_the_remote_edit() {
        let (mut app, _) = fixture();
        app.config.clipboard_sharing = false;
        let mut remote = app.saved.clone();
        remote.port = 12345;
        app.receive_config(remote.clone());
        app.save(false);
        app.finish_write(false, Some("Not saved".into()));
        assert!(app.dirty());
        app.discard();
        assert_eq!(app.config, remote);
    }

    #[test]
    fn client_needs_connection_evidence_and_loses_it_on_disconnect() {
        let (mut app, _) = fixture();
        app.state = DaemonState::Running { pid: 1 };
        app.saved.role = synbad_config::NodeRole::Client;
        app.connected_peers.insert("stale".into());
        assert!(!app.status().2);
        let mut tail = vec!["NOTE: connected to server".into()];
        app.client_link = state_is_linked(&app.state, &tail);
        assert!(app.status().2);
        tail.push("NOTE: disconnected from server".into());
        app.client_link = state_is_linked(&app.state, &tail);
        assert!(!app.status().2);
        app.connected = false;
        assert!(!app.status().2);
    }

    #[test]
    fn sync_timeout_survives_repaint_and_another_computers_success() {
        let (mut app, _) = fixture();
        let (updates, rx) = unbounded();
        app.ipc.update_rx = rx;
        updates
            .send(Update::SyncFailed {
                peer_machine_id: "a".into(),
                direction: SyncDirection::Outbound,
                reason: "timeout".into(),
            })
            .unwrap();
        app.drain_ipc();
        app.sync_results.get_mut("a").unwrap().at -= std::time::Duration::from_secs(7);
        let success = |id: &str| Update::SyncCompleted {
            peer_machine_id: id.into(),
            direction: SyncDirection::Inbound,
            updated: true,
        };
        updates.send(success("b")).unwrap();
        app.drain_ipc();
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| app.shell(ctx));
        assert!(!app.sync_results["a"].ok);
        assert!(app.sync_results["b"].ok);
        updates.send(success("a")).unwrap();
        app.drain_ipc();
        assert!(app.sync_results["a"].ok);
    }

    #[test]
    fn log_limit_counts_lines_in_multiline_events() {
        let (mut app, _) = fixture();
        for i in 0..LOG_CAP {
            app.push_log(i.to_string());
        }
        app.push_log("last but one\nlast".into());
        assert_eq!(app.log.len(), LOG_CAP);
        assert_eq!(app.log[0], "2");
        assert_eq!(app.log[LOG_CAP - 1], "last");
    }

    #[test]
    fn every_page_renders_in_both_window_layouts() {
        let (mut app, _commands) = fixture();
        let ctx = egui::Context::default();
        for (width, height, dark) in [
            (640., 420., true),
            (640., 420., false),
            (900., 600., true),
            (900., 600., false),
            (1040., 720., true),
            (1040., 720., false),
        ] {
            theme::install(&ctx, dark);
            for tab in [
                Tab::Status,
                Tab::Peers,
                Tab::Layout,
                Tab::Audio,
                Tab::Settings,
                Tab::Activity,
            ] {
                app.tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| app.shell(ctx));
                assert!(!output.shapes.is_empty());
            }
        }
    }
}
