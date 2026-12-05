//! Saves clipboard history on a background thread so the UI never waits on
//! disk. Bursts of saves are coalesced to the latest snapshot.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;

use crate::clipboard_history::{self, ClipEntry};

pub struct HistoryWriter {
    sender: Sender<Vec<ClipEntry>>,
}

impl HistoryWriter {
    /// Starts the writer thread for `path`.
    pub fn spawn(path: PathBuf) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Vec<ClipEntry>>();
        thread::Builder::new().name("history-writer".into()).spawn(move || {
            while let Ok(first) = receiver.recv() {
                let latest = receiver.try_iter().last().unwrap_or(first);
                if let Err(e) = clipboard_history::save_entries(&path, &latest) {
                    eprintln!("クリップボード履歴を保存できません ({}): {e}", path.display());
                }
            }
        })?;
        Ok(Self { sender })
    }

    /// Queues a snapshot for saving. Entries share their text, so this is cheap.
    pub fn save(&self, entries: &[ClipEntry]) {
        if self.sender.send(entries.to_vec()).is_err() {
            eprintln!("クリップボード履歴の保存スレッドが停止しています");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard_history::ClipboardHistory;
    use crate::test_support::TempDir;
    use std::time::{Duration, Instant};

    #[test]
    fn writes_latest_snapshot_to_disk() {
        let dir = TempDir::new("writer");
        let path = dir.path().join("history.json");
        let writer = HistoryWriter::spawn(path.clone()).unwrap();
        let first = ClipboardHistory::new(10).with_copied("one", 1).unwrap();
        let second = first.with_copied("two", 2).unwrap();

        writer.save(first.entries());
        writer.save(second.entries());

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if clipboard_history::load_entries(&path).ok().as_deref() == Some(second.entries()) {
                break;
            }
            assert!(Instant::now() < deadline, "history was not written");
            thread::sleep(Duration::from_millis(10));
        }
    }
}
