//! Coalescing worker; only the latest query is pending.
use super::*;
pub(super) struct Worker {
    pub(super) id: Arc<AtomicU64>,
    pending: Arc<Mutex<Option<Request>>>,
    send: mpsc::SyncSender<()>,
    pub(super) receive: mpsc::Receiver<Reply>,
}
impl Worker {
    pub(super) fn new(wake: crate::Wake) -> Self {
        let id = Arc::new(AtomicU64::new(0));
        let pending: Arc<Mutex<Option<Request>>> = Arc::new(Mutex::new(None));
        let (send, queue) = mpsc::sync_channel(1);
        let (done, receive) = mpsc::channel();
        let generation = id.clone();
        let request = pending.clone();
        std::thread::spawn(move || {
            while queue.recv().is_ok() {
                let Some(req) = request.lock().unwrap().take() else {
                    continue;
                };
                let cancelled = || generation.load(Ordering::Relaxed) != req.id;
                let result = match req.work {
                    Work::List {
                        query,
                        before,
                        append,
                    } => {
                        if query.is_empty() {
                            journal::list_entries_cancelled(
                                &req.root,
                                before.as_deref(),
                                500,
                                &cancelled,
                            )
                            .map(|page| ResultSet::Rows {
                                rows: page
                                    .entries
                                    .into_iter()
                                    .map(|entry| Row { entry, hit: None })
                                    .collect(),
                                next: page.next_before,
                                append,
                                skipped: 0,
                            })
                        } else {
                            journal::search_entries_cancelled(
                                &req.root,
                                &query,
                                before.as_deref(),
                                100,
                                &cancelled,
                            )
                            .map(|page| ResultSet::Rows {
                                rows: page
                                    .hits
                                    .into_iter()
                                    .map(|hit| Row {
                                        entry: hit.entry.clone(),
                                        hit: Some(hit),
                                    })
                                    .collect(),
                                next: page.next_before,
                                append,
                                skipped: page.skipped,
                            })
                        }
                    }
                    Work::Adjacent { day, direction } => {
                        journal::adjacent_entry_cancelled(&req.root, &day, direction, &cancelled)
                            .map(ResultSet::Adjacent)
                    }
                };
                if !cancelled() {
                    if done.send(Reply { id: req.id, result }).is_err() {
                        break;
                    }
                    (wake)();
                }
            }
        });
        Self {
            id,
            pending,
            send,
            receive,
        }
    }
    pub(super) fn cancel(&self) {
        self.id.fetch_add(1, Ordering::Relaxed);
        *self.pending.lock().unwrap() = None;
    }
    pub(super) fn request(&self, root: PathBuf, work: Work) {
        let id = self.id.fetch_add(1, Ordering::Relaxed) + 1;
        *self.pending.lock().unwrap() = Some(Request { id, root, work });
        let _ = self.send.try_send(());
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}
