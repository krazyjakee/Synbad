#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! `synbad-gui` — egui-based configuration and status UI for Synbad.

use std::sync::{Arc, Mutex};

use tracing_subscriber::EnvFilter;

mod app;
mod icons;
mod ipc_thread;
mod layout_editor;
mod monitors;
mod single_instance;
mod tray;
mod update;

use app::SynbadApp;

type RepaintFn = Arc<dyn Fn() + Send + Sync>;

fn main() -> eframe::Result<()> {
    // Privileged-helper short-circuit. When the user has the GUI installed
    // alone (no sibling synbadd next to it) and the install dir isn't
    // writable, the updater re-launches *this* binary under elevation with
    // `__apply-update --plan <path>`. Handle it before the single-instance
    // guard so the elevated copy doesn't forward to the running GUI and
    // immediately exit without doing the file moves.
    let mut args = std::env::args_os().skip(1);
    if let Some(plan_path) = synbad_update::parse_apply_update_args(&mut args) {
        match synbad_update::apply_plan(&plan_path) {
            Ok(plan) => {
                eprintln!("synbad-gui: installed {}", plan.tag);
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("synbad-gui: apply-update failed: {e:#}");
                std::process::exit(1);
            }
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Single-instance check happens *before* we install a tray icon, so
    // a second launcher click doesn't even briefly add a second icon to
    // the systray. The repaint hook lives in a Mutex<Option<_>> because
    // we don't have the egui context yet — we install the real callback
    // once eframe gives us the CreationContext.
    let repaint_slot: Arc<Mutex<Option<RepaintFn>>> = Arc::new(Mutex::new(None));
    let repaint_for_instance: RepaintFn = {
        let slot = repaint_slot.clone();
        Arc::new(move || {
            if let Ok(g) = slot.lock() {
                if let Some(r) = g.as_ref() {
                    r();
                }
            }
        })
    };

    let (_guard, show_rx) = match single_instance::acquire(
        single_instance::default_socket_path(),
        repaint_for_instance,
    ) {
        single_instance::AcquireResult::Acquired(guard, rx) => (Some(guard), Some(rx)),
        single_instance::AcquireResult::Forwarded => {
            tracing::info!("another synbad-gui is running — raised existing window");
            return Ok(());
        }
        single_instance::AcquireResult::Unsupported => (None, None),
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Synbad")
            // Match synbad.desktop on Wayland and StartupWMClass on X11.
            .with_app_id("synbad")
            .with_icon(icons::window())
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Synbad",
        options,
        Box::new(move |cc| {
            // Wake the event loop for launcher clicks even while hidden.
            let egui_ctx = cc.egui_ctx.clone();
            let repaint: RepaintFn = Arc::new(move || egui_ctx.request_repaint());
            *repaint_slot.lock().unwrap() = Some(repaint);
            // AppKit status items must be created on the main thread after
            // the event loop starts. Keep the handle with the app.
            let tray = tray::install(cc.egui_ctx.clone());
            Box::new(SynbadApp::new(cc, tray, show_rx))
        }),
    )
}
