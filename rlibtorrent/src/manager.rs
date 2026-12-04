//! [`SessionManager`]: a session plus an alert dispatcher thread (jlibtorrent `SessionManager`).
//!
//! libtorrent's alert queue has one consumer: whoever pops an alert removes it for everybody else. The
//! manager owns that consumer, a thread that pops alerts and hands each one to every registered
//! [`AlertListener`], so several components (a UI, a stats collector, [`SessionManager::fetch_magnet`])
//! can watch the same session.
//!
//! ```no_run
//! use rlibtorrent::manager::{AlertListener, SessionManager};
//! use rlibtorrent::{Alert, AlertKind, SettingsPack};
//! use std::sync::Arc;
//!
//! struct Printer;
//! impl AlertListener for Printer {
//!     fn alert(&self, alert: &Alert) {
//!         if matches!(alert.kind, AlertKind::TorrentFinished) {
//!             println!("finished: {}", alert.message);
//!         }
//!     }
//! }
//!
//! let manager = SessionManager::start(&SettingsPack::new())?;
//! manager.add_listener(Arc::new(Printer));
//! # Ok::<(), rlibtorrent::Error>(())
//! ```

use crate::add_torrent_params::AddTorrentParams;
use crate::alert::{Alert, AlertKind};
use crate::error::{Error, Result};
use crate::flags::{RemoveFlags, TorrentFlags};
use crate::info_hash::InfoHash;
use crate::session::Session;
use crate::settings::SettingsPack;
use crate::stats;
use crate::torrent_handle::TorrentHandle;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Receives every alert of a [`SessionManager`], on the manager's dispatcher thread. Keep `alert` quick:
/// it blocks delivery to the other listeners.
pub trait AlertListener: Send + Sync {
    /// Called once per alert, in order.
    fn alert(&self, alert: &Alert);

    /// The libtorrent alert type ids this listener wants (see [`crate::alert::ALERT_TYPES`]); `None`
    /// (the default) means every alert.
    fn types(&self) -> Option<Vec<i32>> {
        None
    }
}

#[derive(Default)]
struct Counters {
    recv: AtomicI64,
    sent: AtomicI64,
    recv_payload: AtomicI64,
    sent_payload: AtomicI64,
    download_rate: AtomicI64,
    upload_rate: AtomicI64,
    dht_nodes: AtomicI64,
}

/// Session-wide transfer statistics, refreshed by the manager about once a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionStats {
    /// Total bytes received.
    pub total_download: i64,
    /// Total bytes sent.
    pub total_upload: i64,
    /// Total payload bytes received.
    pub total_payload_download: i64,
    /// Total payload bytes sent.
    pub total_payload_upload: i64,
    /// Current download rate, bytes/s.
    pub download_rate: i64,
    /// Current upload rate, bytes/s.
    pub upload_rate: i64,
    /// Nodes in the DHT routing table.
    pub dht_nodes: i64,
}

struct Indexes {
    recv: usize,
    sent: usize,
    recv_payload: usize,
    sent_payload: usize,
    dht_nodes: usize,
}

type Listeners = Mutex<Vec<Arc<dyn AlertListener>>>;

/// A session with an alert dispatcher thread, listeners, torrent conveniences and statistics.
pub struct SessionManager {
    session: Arc<Session>,
    listeners: Arc<Listeners>,
    stop: Arc<AtomicBool>,
    counters: Arc<Counters>,
    worker: Option<JoinHandle<()>>,
}

impl SessionManager {
    /// Starts a session with `settings` and its dispatcher thread.
    pub fn start(settings: &SettingsPack) -> Result<Self> {
        Self::from_session(Session::new(settings)?)
    }

    /// Wraps an existing session (for example one restored with [`Session::from_state`]).
    pub fn from_session(session: Session) -> Result<Self> {
        let session = Arc::new(session);
        let listeners: Arc<Listeners> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Counters::default());
        let idx = Indexes {
            recv: stats::find_idx("net.recv_bytes").unwrap_or(0),
            sent: stats::find_idx("net.sent_bytes").unwrap_or(0),
            recv_payload: stats::find_idx("net.recv_payload_bytes").unwrap_or(0),
            sent_payload: stats::find_idx("net.sent_payload_bytes").unwrap_or(0),
            dht_nodes: stats::find_idx("dht.dht_nodes").unwrap_or(0),
        };
        let worker = {
            let (session, listeners, stop, counters) = (
                Arc::clone(&session),
                Arc::clone(&listeners),
                Arc::clone(&stop),
                Arc::clone(&counters),
            );
            std::thread::Builder::new()
                .name("rlibtorrent-alerts".into())
                .spawn(move || dispatch_loop(&session, &listeners, &stop, &counters, &idx))
                .map_err(|e| Error::Io(e.to_string()))?
        };
        Ok(SessionManager {
            session,
            listeners,
            stop,
            counters,
            worker: Some(worker),
        })
    }

    /// The underlying session, for everything the manager does not wrap. Do not call
    /// `Session::pop_alerts` on it: the dispatcher thread owns the alert queue.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Registers a listener; it sees alerts posted from now on.
    pub fn add_listener(&self, listener: Arc<dyn AlertListener>) {
        lock(&self.listeners).push(listener);
    }

    /// Unregisters a listener (matched by identity).
    pub fn remove_listener(&self, listener: &Arc<dyn AlertListener>) {
        lock(&self.listeners).retain(|l| !Arc::ptr_eq(l, listener));
    }

    /// Transfer statistics (updated about once a second).
    pub fn stats(&self) -> SessionStats {
        let c = &self.counters;
        SessionStats {
            total_download: c.recv.load(Ordering::Relaxed),
            total_upload: c.sent.load(Ordering::Relaxed),
            total_payload_download: c.recv_payload.load(Ordering::Relaxed),
            total_payload_upload: c.sent_payload.load(Ordering::Relaxed),
            download_rate: c.download_rate.load(Ordering::Relaxed),
            upload_rate: c.upload_rate.load(Ordering::Relaxed),
            dht_nodes: c.dht_nodes.load(Ordering::Relaxed),
        }
    }

    /// Adds a torrent that downloads into `save_dir`.
    pub fn download(
        &self,
        params: &AddTorrentParams,
        save_dir: impl AsRef<Path>,
    ) -> Result<TorrentHandle> {
        let mut p = params.clone();
        p.set_save_path(&save_dir.as_ref().to_string_lossy())?;
        self.session.add_torrent(&p)
    }

    /// Resolves a magnet link to the bytes of its `.torrent` file by joining the swarm in upload-only,
    /// paused-for-data mode, then removes the torrent again. Fails with [`Error::Libtorrent`] on timeout.
    /// Peers can be supplied with `peers` (host, port), useful on a private network or in tests.
    pub fn fetch_magnet(
        &self,
        uri: &str,
        timeout: Duration,
        peers: &[(String, u16)],
    ) -> Result<Vec<u8>> {
        let mut params = AddTorrentParams::from_magnet(uri)?;
        let tmp = std::env::temp_dir().join(format!("rlibtorrent-magnet-{}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        params.set_save_path(&tmp.to_string_lossy())?;
        params.set_flags(TorrentFlags::UPLOAD_MODE | TorrentFlags::DUPLICATE_IS_ERROR);
        let hash = params.info_hash();
        let (tx, rx) = mpsc::channel();
        let waiter: Arc<dyn AlertListener> = Arc::new(MetadataWaiter {
            hash,
            tx: Mutex::new(tx),
        });
        self.add_listener(Arc::clone(&waiter));
        let handle = self.session.add_torrent(&params);
        let result = handle.and_then(|h| {
            for (host, port) in peers {
                h.connect_peer(host, *port, 0, 0)?;
            }
            let deadline = Instant::now() + timeout;
            let out =
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break Err(Error::Libtorrent(
                            "timed out waiting for the magnet metadata".into(),
                        ));
                    }
                    match rx.recv_timeout(left.min(Duration::from_millis(250))) {
                        Ok(()) => {
                            break h.torrent_info()?.map(|i| i.to_torrent_bytes()).ok_or_else(
                                || Error::Libtorrent("metadata alert without metadata".into()),
                            );
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Ok(Some(info)) = h.torrent_info() {
                                break Ok(info.to_torrent_bytes());
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break Err(Error::Libtorrent("alert loop stopped".into()))
                        }
                    }
                };
            let _ = self.session.remove_torrent(&h, RemoveFlags::NONE);
            out
        });
        self.remove_listener(&waiter);
        let _ = std::fs::remove_dir_all(&tmp);
        result
    }

    /// Finds a torrent by info hash.
    pub fn find(&self, hash: InfoHash) -> Option<TorrentHandle> {
        self.session.find_torrent(hash)
    }

    /// Stops the dispatcher thread and shuts the session down (also what dropping the manager does).
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl Drop for SessionManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionManager")
            .field("session", &self.session)
            .finish()
    }
}

fn lock(l: &Listeners) -> std::sync::MutexGuard<'_, Vec<Arc<dyn AlertListener>>> {
    l.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct MetadataWaiter {
    hash: InfoHash,
    tx: Mutex<mpsc::Sender<()>>,
}

impl AlertListener for MetadataWaiter {
    fn alert(&self, alert: &Alert) {
        if matches!(alert.kind, AlertKind::MetadataReceived) {
            let same = alert
                .torrent
                .as_ref()
                .and_then(|t| t.info_hash().ok())
                .is_some_and(|h| h.v1() == self.hash.v1());
            if same {
                let _ = self.tx.lock().map(|tx| tx.send(()));
            }
        }
    }
}

fn dispatch_loop(
    session: &Session,
    listeners: &Listeners,
    stop: &AtomicBool,
    counters: &Counters,
    idx: &Indexes,
) {
    let mut last_stats = Instant::now() - Duration::from_secs(10);
    let mut last_total = (0i64, 0i64, Instant::now());
    while !stop.load(Ordering::SeqCst) {
        if last_stats.elapsed() >= Duration::from_secs(1) {
            let _ = session.post_session_stats();
            last_stats = Instant::now();
        }
        if !session.wait_for_alert(Duration::from_millis(100)) {
            continue;
        }
        let snapshot: Vec<Arc<dyn AlertListener>> = lock(listeners).clone();
        for alert in session.pop_alerts() {
            if let AlertKind::SessionStats { counters: c } = &alert.kind {
                let get = |i: usize| c.get(i).copied().unwrap_or(0);
                let (recv, sent) = (get(idx.recv), get(idx.sent));
                let dt = last_total.2.elapsed().as_secs_f64().max(0.001);
                counters.download_rate.store(
                    ((recv - last_total.0) as f64 / dt) as i64,
                    Ordering::Relaxed,
                );
                counters.upload_rate.store(
                    ((sent - last_total.1) as f64 / dt) as i64,
                    Ordering::Relaxed,
                );
                last_total = (recv, sent, Instant::now());
                counters.recv.store(recv, Ordering::Relaxed);
                counters.sent.store(sent, Ordering::Relaxed);
                counters
                    .recv_payload
                    .store(get(idx.recv_payload), Ordering::Relaxed);
                counters
                    .sent_payload
                    .store(get(idx.sent_payload), Ordering::Relaxed);
                counters
                    .dht_nodes
                    .store(get(idx.dht_nodes), Ordering::Relaxed);
            }
            for l in &snapshot {
                if l.types().is_none_or(|t| t.contains(&alert.type_id)) {
                    l.alert(&alert);
                }
            }
        }
    }
}
