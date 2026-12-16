//! System tray integration.
//!
//! Enabled with `--features tray`. The default build skips tray support
//! because it pulls in GTK + libappindicator (Linux), which not every dev
//! box has installed.
//!
//! Windows and macOS use the main winit loop. On Linux the GTK thread
//! owns both the AppIndicator and its menu. Forward each action to egui
//! and wake the loop even while the window is hidden.

/// Menu-item ID for the "Show Window" action.
pub const MENU_ID_SHOW: &str = "synbad.show";
/// Menu-item ID for the "Check for updates…" action.
pub const MENU_ID_CHECK_UPDATES: &str = "synbad.check-updates";
/// Menu-item ID for the "Quit" action.
pub const MENU_ID_QUIT: &str = "synbad.quit";

pub struct TrayHandle {
    events: crossbeam_channel::Receiver<String>,
    #[cfg(all(feature = "tray", not(target_os = "linux")))]
    _icon: tray_icon::TrayIcon,
}

impl TrayHandle {
    pub fn try_recv_menu_id(&self) -> Option<String> {
        self.events.try_recv().ok()
    }
}

#[cfg(feature = "tray")]
mod imp {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    #[cfg(not(target_os = "linux"))]
    use tray_icon::{TrayIcon, TrayIconBuilder};

    fn build_menu() -> Menu {
        let menu = Menu::new();
        let show = MenuItem::with_id(MENU_ID_SHOW, "Show Synbad", true, None);
        let check = MenuItem::with_id(MENU_ID_CHECK_UPDATES, "Check for updates…", true, None);
        let quit = MenuItem::with_id(MENU_ID_QUIT, "Quit Synbad", true, None);
        // Ignore errors — the only failure mode here is OS-level menu setup
        // and we'd rather have a partially-populated menu than panic at boot.
        let _ = menu.append(&show);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&check);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit);
        menu
    }

    #[cfg(target_os = "linux")]
    fn build_indicator() -> anyhow::Result<(libappindicator::AppIndicator, Menu)> {
        use libappindicator::{AppIndicator, AppIndicatorStatus};
        use tray_icon::menu::ContextMenu;

        gtk::init()?;
        gtk::glib::set_application_name("Synbad");
        let path = crate::icons::indicator_path()?;
        let menu = build_menu();
        // tray-icon 0.13 hardcodes "tray-icon tray app" as the ID for
        // every Linux app. Panels use this ID to remember visibility.
        let mut indicator = AppIndicator::new("synbad", "");
        indicator.set_title("Synbad");
        indicator.set_icon_full(&path.to_string_lossy(), "Synbad");
        indicator.set_menu(&mut menu.gtk_context_menu());
        indicator.set_status(AppIndicatorStatus::Active);
        Ok((indicator, menu))
    }

    #[cfg(not(target_os = "linux"))]
    fn build_tray() -> anyhow::Result<TrayIcon> {
        Ok(TrayIconBuilder::new()
            .with_menu(Box::new(build_menu()))
            .with_icon(crate::icons::tray()?)
            .with_icon_as_template(cfg!(target_os = "macos"))
            .with_tooltip("Synbad")
            .build()?)
    }

    pub fn install(ctx: egui::Context) -> Option<TrayHandle> {
        let (tx, events) = crossbeam_channel::unbounded();
        let dispatch = move |id: String| {
            let _ = tx.send(id);
            ctx.request_repaint();
        };

        // Windows opens the menu on right-click only. A primary click
        // should restore Synbad even when the window is hidden.
        #[cfg(windows)]
        {
            use tray_icon::{ClickType, TrayIconEvent};
            let show = dispatch.clone();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if event.click_type == ClickType::Left {
                    show(MENU_ID_SHOW.into());
                }
            }));
        }
        MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
            dispatch(ev.id.as_ref().to_owned());
        }));

        #[cfg(target_os = "linux")]
        {
            // Channel so we can surface init failures back to the caller.
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
            std::thread::Builder::new()
                .name("synbad-tray-gtk".into())
                .spawn(move || match build_indicator() {
                    Ok(_tray) => {
                        if ready_tx.send(Ok(())).is_ok() {
                            gtk::main();
                        }
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("tray build failed: {e}")));
                    }
                })
                .ok()?;

            match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(Ok(())) => Some(TrayHandle { events }),
                Ok(Err(e)) => {
                    tracing::warn!("tray disabled: {e}");
                    None
                }
                Err(_) => {
                    tracing::warn!("tray init timed out");
                    None
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            match build_tray() {
                Ok(icon) => Some(TrayHandle {
                    events,
                    _icon: icon,
                }),
                Err(e) => {
                    tracing::warn!("tray disabled: {e}");
                    None
                }
            }
        }
    }
}

#[cfg(feature = "tray")]
pub use imp::install;

#[cfg(not(feature = "tray"))]
pub fn install(_ctx: egui::Context) -> Option<TrayHandle> {
    None
}
