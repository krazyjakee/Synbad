//! Coalesce a save without occupying the supervisor's IPC loop.
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tokio::time::{sleep_until, Instant};

const SAVE_WINDOW: Duration = Duration::from_millis(100);

pub(super) struct ConfigWatch {
    _watcher: RecommendedWatcher,
    changes: Changes,
}

fn affects_config(event: &Event, config: &Path) -> bool {
    // The non-recursive watch covers just this directory. Match either
    // endpoint of a rename, including saves that replace the original.
    event.need_rescan()
        || (matches!(
            event.kind,
            EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_) | EventKind::Any
        ) && (event.paths.is_empty()
            || event
                .paths
                .iter()
                .any(|p| p.file_name() == config.file_name())))
}

impl ConfigWatch {
    pub(super) fn new(path: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::channel(1);
        let config = path.to_owned();
        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<Event>| match res {
                Ok(event) if affects_config(&event, &config) => {
                    let _ = tx.try_send(());
                }
                Err(error) => tracing::warn!(%error, "config watch failed"),
                _ => {}
            })
            .context("creating file watcher")?;
        let parent = path.parent().context("missing config directory")?;
        std::fs::create_dir_all(parent)?;
        watcher
            .watch(parent, RecursiveMode::NonRecursive)
            .with_context(|| format!("watching {:?}", parent))?;
        Ok(Self {
            _watcher: watcher,
            changes: Changes { rx, deadline: None },
        })
    }

    pub(super) async fn changed(&mut self) -> Option<()> {
        self.changes.next().await
    }
}

struct Changes {
    rx: mpsc::Receiver<()>,
    deadline: Option<Instant>,
}

impl Changes {
    async fn next(&mut self) -> Option<()> {
        // select! drops this future whenever another branch wins. Keep the
        // first deadline across polls so even continuous writes get a turn.
        let deadline = match self.deadline {
            Some(t) => t,
            None => {
                self.rx.recv().await?;
                *self.deadline.insert(Instant::now() + SAVE_WINDOW)
            }
        };
        sleep_until(deadline).await;
        self.deadline = None;
        // Capacity one. The upcoming reload includes all edits so far.
        let _ = self.rx.try_recv();
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{ModifyKind, RenameMode};
    use synbad_ipc::Request;

    #[test]
    fn only_config_or_replacement_triggers_reload() {
        let file = Path::new("config.toml");
        let sidecar =
            Event::new(EventKind::Modify(ModifyKind::Any)).add_path("config.versions.json".into());
        assert!(!affects_config(&sidecar, file));
        let rename = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path("config.tmp".into())
            .add_path(file.to_owned());
        assert!(affects_config(&rename, file));
        assert!(affects_config(
            &Event::new(EventKind::Remove(notify::event::RemoveKind::File))
                .add_path(file.to_owned()),
            file
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn ipc_runs_during_save_and_sustained_edits_cannot_starve_reload() {
        let (tx, rx) = mpsc::channel(1);
        let mut changes = Changes { rx, deadline: None };
        let (ipc, mut requests) = mpsc::channel(1);
        let start = Instant::now();
        tx.send(()).await.unwrap();
        for _ in 0..9 {
            ipc.send(Request::GetStatus).await.unwrap();
            tokio::select! {
                biased;
                _ = changes.next() => panic!("reloaded too early"),
                Some(Request::GetStatus) = requests.recv() => {}
            }
            tokio::time::advance(Duration::from_millis(10)).await;
            let _ = tx.try_send(());
        }
        assert_eq!(changes.next().await, Some(()));
        assert_eq!(Instant::now() - start, SAVE_WINDOW);
        assert!(changes.rx.is_empty());
    }
}
