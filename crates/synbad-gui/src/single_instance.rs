//! Per-user single-instance guard for the GUI process.
//!
//! Without this guard, every launch (clicking the launcher icon, autostart
//! firing, `cargo run` while one is already up) spawns a fresh `synbad-gui`
//! process. Each process installs its own tray icon, and the second tray
//! icon's Quit only kills its own process — the original stays running,
//! and the user sees "Quit doesn't work" because the icon they expected
//! to disappear is owned by the other process.
//!
//! The guard binds a Unix socket at a stable per-user path. If the bind
//! succeeds, we own the lock; a background thread listens for `SHOW`
//! pings from later launches and raises the existing window. If the bind
//! fails with `AddrInUse` and connecting to that socket succeeds, another
//! instance is alive — we forward the SHOW and exit. A stale socket
//! (bind fails, connect fails) is removed and retried.
//!
//! Windows uses a session-local auto-reset event. Opening an existing
//! event signals the original GUI to restore its window.

use std::path::PathBuf;

/// Outcome of [`acquire`].
pub enum AcquireResult {
    /// We're the only running instance. The guard must outlive the GUI —
    /// dropping it removes the socket.
    Acquired(Guard, crossbeam_channel::Receiver<()>),
    /// Another instance is already running and we forwarded a SHOW ping
    /// to it. The caller should exit cleanly.
    Forwarded,
    /// Single-instance enforcement isn't available on this platform or
    /// the lock socket couldn't be set up. Caller proceeds as if there
    /// were no guard (the previous behaviour).
    Unsupported,
}

pub struct Guard {
    #[cfg(unix)]
    socket_path: PathBuf,
}

#[cfg(unix)]
impl Drop for Guard {
    fn drop(&mut self) {
        // Best-effort cleanup. If we crash without dropping, the next
        // launch will find the socket, fail to connect, and reclaim it.
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

#[cfg(unix)]
pub fn acquire(
    socket_path: PathBuf,
    repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
) -> AcquireResult {
    use std::io::Write;
    use std::os::unix::net::{UnixListener, UnixStream};

    if let Some(parent) = socket_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // We try at most twice: if the first bind reports AddrInUse and the
    // existing socket turns out to be stale (no one is accept()ing), we
    // remove the file and try again. A second AddrInUse means a real race
    // lost to another launcher — treat it as forwarded.
    for attempt in 0..2 {
        match UnixListener::bind(&socket_path) {
            Ok(listener) => {
                let (tx, rx) = crossbeam_channel::unbounded::<()>();
                let path_clone = socket_path.clone();
                std::thread::Builder::new()
                    .name("synbad-instance".into())
                    .spawn(move || listen(listener, tx, repaint))
                    .expect("spawn single-instance thread");
                return AcquireResult::Acquired(
                    Guard {
                        socket_path: path_clone,
                    },
                    rx,
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                // Probe the existing socket. A live peer accept()s and
                // we send SHOW; a stale socket file (previous instance
                // crashed without cleanup) refuses the connection and
                // we reclaim it.
                match UnixStream::connect(&socket_path) {
                    Ok(mut s) => {
                        let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(1)));
                        let _ = s.write_all(b"SHOW\n");
                        let _ = s.flush();
                        return AcquireResult::Forwarded;
                    }
                    Err(e) if attempt == 0 && e.kind() == std::io::ErrorKind::ConnectionRefused => {
                        tracing::info!(?socket_path, "removing stale single-instance socket");
                        let _ = std::fs::remove_file(&socket_path);
                        continue;
                    }
                    Err(e) => {
                        tracing::warn!(?e, "could not contact existing instance");
                        return AcquireResult::Unsupported;
                    }
                }
            }
            Err(e) => {
                tracing::warn!(?e, ?socket_path, "single-instance bind failed");
                return AcquireResult::Unsupported;
            }
        }
    }
    AcquireResult::Unsupported
}

#[cfg(unix)]
fn listen(
    listener: std::os::unix::net::UnixListener,
    show_tx: crossbeam_channel::Sender<()>,
    repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
) {
    use std::io::Read;
    for stream in listener.incoming() {
        let Ok(mut s) = stream else {
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        };
        if s.set_read_timeout(Some(std::time::Duration::from_secs(1)))
            .is_err()
        {
            continue;
        }
        let mut buf = [0u8; 4];
        if s.read_exact(&mut buf).is_ok() && &buf == b"SHOW" {
            let _ = show_tx.send(());
            repaint();
        }
    }
}

#[cfg(windows)]
pub fn acquire(
    _socket_path: PathBuf,
    repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
) -> AcquireResult {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, SetEvent, WaitForSingleObject, INFINITE,
    };

    // SAFETY: The name is static and NUL-terminated. The returned event
    // handle is owned by this process, including when it already existed.
    let raw = unsafe {
        CreateEventW(
            std::ptr::null(),
            0,
            0,
            windows_sys::w!("Local\\dev.synbad.synbad.Show"),
        )
    };
    if raw.is_null() {
        tracing::warn!(
            "cannot create Synbad window event: {}",
            std::io::Error::last_os_error()
        );
        return AcquireResult::Unsupported;
    }
    // SAFETY: Capture the status before any other Windows call and adopt
    // the valid handle exactly once. The listener owns it until exit.
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    if existing {
        // SAFETY: event remains open until after SetEvent returns.
        return if unsafe { SetEvent(event.as_raw_handle()) } != 0 {
            AcquireResult::Forwarded
        } else {
            AcquireResult::Unsupported
        };
    }

    let (tx, rx) = crossbeam_channel::unbounded();
    std::thread::spawn(move || {
        // SAFETY: This thread owns the event for the entire wait.
        while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
            if tx.send(()).is_err() {
                break;
            }
            repaint();
        }
    });
    AcquireResult::Acquired(Guard {}, rx)
}

/// Default path for the GUI's single-instance socket. Per-user via
/// `state_dir`, so concurrent users on a shared machine don't collide.
pub fn default_socket_path() -> PathBuf {
    synbad_config::paths::state_dir().join("synbad-gui.sock")
}
