//! [`SessionManager`]: a session plus an alert dispatcher thread, the equivalent of jlibtorrent's `SessionManager`
//! (its listeners, `download`, `fetchMagnet` and statistics; the session calls live on [`crate::Session`]).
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
use crate::ed25519::{PublicKey, SecretKey};
use crate::entry::Entry;
use crate::enum_net::parse_addr;
use crate::enums::SocketType;
use crate::error::{Error, Result};
use crate::flags::{RemoveFlags, TorrentFlags};
use crate::hash::Sha1Hash;
use crate::info_hash::InfoHash;
use crate::session::Session;
use crate::settings::SettingsPack;
use crate::stats;
use crate::torrent_handle::TorrentHandle;
use std::hash::{BuildHasher, RandomState};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU64, Ordering};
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

#[derive(Clone, Copy)]
struct Indexes {
    recv: usize,
    sent: usize,
    recv_payload: usize,
    sent_payload: usize,
    dht_nodes: usize,
}

type Listeners = Mutex<Vec<Arc<dyn AlertListener>>>;

/// Network facts the dispatcher learns from alerts.
struct NetState {
    firewalled: AtomicBool,
    external_address: Mutex<Option<String>>,
    ipv4_port: AtomicU16,
    ipv6_port: AtomicU16,
    endpoints: Mutex<std::collections::BTreeMap<IpAddr, String>>,
    last_listener_panic: Mutex<Option<String>>,
    last_loop_failure: Mutex<Option<String>>,
    loop_failures: AtomicU64,
}

fn peer_endpoint(ip: IpAddr, port: u16) -> Option<SocketAddr> {
    let link_local = match ip {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unicast_link_local(),
    };
    if port == 0 || ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || link_local {
        return None;
    }
    Some(SocketAddr::new(ip, port))
}

impl NetState {
    fn new() -> Self {
        NetState {
            firewalled: AtomicBool::new(true),
            external_address: Mutex::new(None),
            ipv4_port: AtomicU16::new(0),
            ipv6_port: AtomicU16::new(0),
            endpoints: Mutex::new(std::collections::BTreeMap::new()),
            last_listener_panic: Mutex::new(None),
            last_loop_failure: Mutex::new(None),
            loop_failures: AtomicU64::new(0),
        }
    }

    fn external_port(&self, ip: IpAddr) -> &AtomicU16 {
        match ip {
            IpAddr::V4(_) => &self.ipv4_port,
            IpAddr::V6(_) => &self.ipv6_port,
        }
    }

    fn external_endpoint(&self) -> Option<SocketAddr> {
        let ip = parse_addr(plock(&self.external_address).as_deref()?).ok()?;
        peer_endpoint(ip, self.external_port(ip).load(Ordering::Relaxed))
    }

    fn magnet_peers(&self) -> String {
        let mut out = String::new();
        if let Some(peer) = self.external_endpoint() {
            out.push_str(&format!("&x.pe={peer}"));
        }
        for endpoint in plock(&self.endpoints).values() {
            out.push_str("&x.pe=");
            out.push_str(endpoint);
        }
        out
    }

    fn observe(&self, alert: &Alert) {
        match &alert.kind {
            AlertKind::ExternalIp { address } => {
                *plock(&self.external_address) = Some(address.clone())
            }
            AlertKind::ListenSucceeded {
                address,
                port,
                socket_type,
            } => {
                // Magnet x.pe parameters cannot signal TLS.
                if matches!(
                    SocketType::from_raw(*socket_type),
                    Some(SocketType::TcpSsl | SocketType::UtpSsl)
                ) {
                    return;
                }
                let Ok(ip) = parse_addr(address) else { return };
                // Even a loopback listener can supply the external address's port.
                self.external_port(ip).store(*port, Ordering::Relaxed);
                if let Some(peer) = peer_endpoint(ip, *port) {
                    plock(&self.endpoints).insert(ip, peer.to_string());
                }
            }
            AlertKind::Other { name, .. } if name == "portmap" => {
                self.firewalled.store(false, Ordering::Relaxed)
            }
            AlertKind::Other { name, .. } if name == "portmap_error" => {
                self.firewalled.store(true, Ordering::Relaxed)
            }
            _ => {}
        }
    }
}

fn plock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct TemporaryTorrent {
    handle: TorrentHandle,
    dir: PathBuf,
    users: usize,
}

fn create_magnet_dir(dir: &Path) -> Result<()> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Cleanup removes the whole directory, so only accept one we created.
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    Ok(())
}

/// A session with an alert dispatcher thread, listeners, torrent conveniences and statistics.
pub struct SessionManager {
    session: Arc<Session>,
    // Serializes registration, replacement and cleanup. Never held across a metadata wait.
    temporary: Mutex<Vec<TemporaryTorrent>>,
    listeners: Arc<Listeners>,
    stop: Arc<AtomicBool>,
    counters: Arc<Counters>,
    net: Arc<NetState>,
    idx: Indexes,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl SessionManager {
    /// The peer id prefix for a client name, such as `-FW2130-` for `"FW"` (jlibtorrent
    /// `SessionManager.peerFingerprint`): `-`, the two letters, the four version digits of the linked
    /// libtorrent (the last one modulo 10), `-`. Use it as the `peer_fingerprint` setting.
    ///
    /// ```
    /// let f = rlibtorrent::SessionManager::peer_fingerprint("FW");
    /// assert_eq!(f.len(), 8);
    /// assert!(f.starts_with("-FW") && f.ends_with('-'));
    /// ```
    pub fn peer_fingerprint(prefix: &str) -> String {
        let version = crate::libtorrent_version();
        let mut v = [0u32; 4];
        for (slot, part) in v.iter_mut().zip(version.split('.')) {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            *slot = digits.parse().unwrap_or(0);
        }
        generate_fingerprint(prefix, v[0], v[1], v[2], v[3] % 10)
    }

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
        let net = Arc::new(NetState::new());
        let idx = Indexes {
            recv: stats::find_idx("net.recv_bytes").unwrap_or(0),
            sent: stats::find_idx("net.sent_bytes").unwrap_or(0),
            recv_payload: stats::find_idx("net.recv_payload_bytes").unwrap_or(0),
            sent_payload: stats::find_idx("net.sent_payload_bytes").unwrap_or(0),
            dht_nodes: stats::find_idx("dht.dht_nodes").unwrap_or(0),
        };
        let worker = spawn_dispatch_thread(
            Arc::clone(&session),
            Arc::clone(&listeners),
            Arc::clone(&stop),
            Arc::clone(&counters),
            Arc::clone(&net),
            idx,
        )?;
        Ok(SessionManager {
            temporary: Mutex::new(Vec::new()),
            session,
            listeners,
            stop,
            counters,
            net,
            idx,
            worker: Mutex::new(Some(worker)),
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

    /// Unregisters the most recent registration of `listener` (matched by identity, mirroring
    /// jlibtorrent's `AlertMulticaster` removal semantics).
    pub fn remove_listener(&self, listener: &Arc<dyn AlertListener>) {
        let mut list = lock(&self.listeners);
        if let Some(pos) = list.iter().rposition(|l| Arc::ptr_eq(l, listener)) {
            list.remove(pos);
        }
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

    /// True until a port mapping (UPnP, NAT-PMP) succeeded; false after a `Portmap` alert, true again
    /// after a `PortmapError`.
    pub fn is_firewalled(&self) -> bool {
        self.net.firewalled.load(Ordering::Relaxed)
    }

    /// Our external address as reported by the swarm or the router, once known.
    pub fn external_address(&self) -> Option<String> {
        plock(&self.net.external_address).clone()
    }

    /// Plain listeners as `ip:port` or `[ipv6]:port`, excluding loopback, unspecified,
    /// multicast and link-local addresses.
    pub fn listen_endpoints(&self) -> Vec<String> {
        plock(&self.net.endpoints).values().cloned().collect()
    }

    /// The `&x.pe=` parameters that add this client's addresses to a magnet link as initial peers.
    /// An external address requires a plain listener of the same IP version.
    pub fn magnet_peers(&self) -> String {
        self.net.magnet_peers()
    }

    /// The message of the last panic of an [`AlertListener`], if one panicked.
    pub fn last_alert_error(&self) -> Option<String> {
        plock(&self.net.last_listener_panic).clone()
    }

    /// True while the background thread that drains and dispatches libtorrent alerts is still running
    /// (jlibtorrent `SessionManager.isAlertsLoopAlive`).
    pub fn is_alerts_loop_alive(&self) -> bool {
        plock(&self.worker)
            .as_ref()
            .is_some_and(|w| !w.is_finished())
    }

    /// Starts a new alerts dispatcher thread if the session is still running and the previous thread
    /// is no longer alive (jlibtorrent `SessionManager.restartAlertsLoop`).
    ///
    /// Returns `Ok(true)` when a new dispatcher thread was spawned, or `Ok(false)` when the current
    /// thread is already alive or the manager is stopping.
    pub fn restart_alerts_loop(&self) -> Result<bool> {
        let mut guard = plock(&self.worker);
        if self.stop.load(Ordering::SeqCst) || guard.as_ref().is_some_and(|w| !w.is_finished()) {
            return Ok(false);
        }
        if let Some(old) = guard.take() {
            let _ = old.join();
        }
        let worker = spawn_dispatch_thread(
            Arc::clone(&self.session),
            Arc::clone(&self.listeners),
            Arc::clone(&self.stop),
            Arc::clone(&self.counters),
            Arc::clone(&self.net),
            self.idx,
        )?;
        *guard = Some(worker);
        Ok(true)
    }

    /// The message of the last panic survived by the alerts loop iteration guard, if any
    /// (jlibtorrent `SessionManager.lastAlertsLoopFailure`).
    pub fn last_alerts_loop_failure(&self) -> Option<String> {
        plock(&self.net.last_loop_failure).clone()
    }

    /// How many panics the alerts loop survived across iterations
    /// (jlibtorrent `SessionManager.alertsLoopFailures`).
    pub fn alerts_loop_failures(&self) -> u64 {
        self.net.loop_failures.load(Ordering::Acquire)
    }

    /// The `max_peerlist_size` setting.
    pub fn max_peers(&self) -> Result<i64> {
        self.session
            .settings()?
            .get_int(crate::settings::ints::MAX_PEERLIST_SIZE)
    }

    /// Sets `max_peerlist_size`.
    pub fn set_max_peers(&self, limit: i64) -> Result<()> {
        let mut pack = SettingsPack::empty();
        pack.set_int(crate::settings::ints::MAX_PEERLIST_SIZE, limit)?;
        self.session.apply_settings(&pack)
    }

    /// Moves the files of every torrent to `dir` (each torrent's progress arrives as storage alerts).
    pub fn move_storage(&self, dir: impl AsRef<Path>) -> Result<()> {
        let dir = dir.as_ref().to_string_lossy().into_owned();
        for t in self.session.torrents() {
            t.move_storage(&dir, 0)?;
        }
        Ok(())
    }

    /// Adds a torrent that downloads into `save_dir`.
    pub fn download(
        &self,
        params: &AddTorrentParams,
        save_dir: impl AsRef<Path>,
    ) -> Result<TorrentHandle> {
        let mut p = params.clone();
        p.set_save_path(&save_dir.as_ref().to_string_lossy())?;
        let mut temporary = plock(&self.temporary);
        if let Some(i) = self
            .find_magnet(p.info_hash())
            .and_then(|handle| temporary.iter().position(|t| t.handle == handle))
        {
            self.remove_temporary(temporary.swap_remove(i))?;
        }
        self.session.add_torrent(&p)
    }

    // The native lookup prefers v2. A hybrid magnet can also name a v1-only torrent.
    fn find_magnet(&self, hash: InfoHash) -> Option<TorrentHandle> {
        self.find(hash).or_else(|| match (hash.v1(), hash.v2()) {
            (Some(v1), Some(_)) => self.find(InfoHash::from_v1(*v1)),
            _ => None,
        })
    }

    fn remove_temporary(&self, torrent: TemporaryTorrent) -> Result<()> {
        let result = self
            .session
            .remove_torrent(&torrent.handle, RemoveFlags::NONE);
        let _ = std::fs::remove_dir_all(torrent.dir);
        result
    }

    fn acquire_magnet(&self, mut params: AddTorrentParams) -> Result<TorrentHandle> {
        let mut temporary = plock(&self.temporary);
        let hash = params.info_hash();
        if let Some(handle) = self.find_magnet(hash) {
            if let Some(t) = temporary.iter_mut().find(|t| t.handle == handle) {
                t.users += 1;
            }
            return Ok(handle);
        }

        let nonce = RandomState::new().hash_one(());
        let dir = std::env::temp_dir().join(format!("rlibtorrent-magnet-{nonce:016x}"));
        let save_path = dir
            .to_str()
            .ok_or_else(|| Error::Io("temporary path is not UTF-8".into()))?;
        params.set_save_path(save_path)?;
        params.set_flags(TorrentFlags::UPLOAD_MODE | TorrentFlags::DUPLICATE_IS_ERROR);
        create_magnet_dir(&dir)?;
        match self.session.add_torrent(&params) {
            Ok(handle) => {
                temporary.push(TemporaryTorrent {
                    handle: handle.clone(),
                    dir,
                    users: 1,
                });
                Ok(handle)
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(dir);
                // A direct session add can race the lookup.
                self.find_magnet(hash).ok_or(e)
            }
        }
    }

    /// Resolves a magnet link to the bytes of its `.torrent` file. Supply known peers as (host, port).
    ///
    /// Concurrent fetches share an upload-only torrent until the last fetch ends. Existing downloads
    /// stay in the session. Use [`Self::download`] to replace a temporary torrent during a fetch.
    /// Adds through [`Self::session`] bypass this coordination and may reuse the temporary torrent.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Libtorrent`] on timeout or [`Error::InvalidHandle`] if the torrent disappears.
    /// Returns [`Error::Io`] if the temporary path is not UTF-8, already exists or cannot be created.
    pub fn fetch_magnet(
        &self,
        uri: &str,
        timeout: Duration,
        peers: &[(String, u16)],
    ) -> Result<Vec<u8>> {
        let params = AddTorrentParams::from_magnet(uri)?;
        let hash = params.info_hash();
        let handle = self.acquire_magnet(params)?;
        let (tx, rx) = mpsc::channel();
        let waiter: Arc<dyn AlertListener> = Arc::new(MetadataWaiter {
            hash,
            tx: Mutex::new(tx),
        });
        self.add_listener(Arc::clone(&waiter));
        let result = self.wait_for_metadata(hash, timeout, peers, rx);
        self.remove_listener(&waiter);

        let mut temporary = plock(&self.temporary);
        if let Some(i) = temporary.iter().position(|t| t.handle == handle) {
            temporary[i].users -= 1;
            if temporary[i].users == 0 {
                let _ = self.remove_temporary(temporary.swap_remove(i));
            }
        }
        result
    }

    fn wait_for_metadata(
        &self,
        hash: InfoHash,
        timeout: Duration,
        peers: &[(String, u16)],
        rx: mpsc::Receiver<()>,
    ) -> Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        let mut connected = None;
        loop {
            let info = {
                // A download can replace the handle between polls.
                let _guard = plock(&self.temporary);
                let handle = self.find_magnet(hash).ok_or(Error::InvalidHandle)?;
                let info = handle.torrent_info()?;
                if info.is_none() && connected.as_ref() != Some(&handle) {
                    for (host, port) in peers {
                        handle.connect_peer(host, *port, 0, 0)?;
                    }
                    connected = Some(handle);
                }
                info
            };
            if let Some(info) = info {
                return Ok(info.to_torrent_bytes());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Libtorrent(
                    "timed out waiting for the magnet metadata".into(),
                ));
            }
            if let Err(mpsc::RecvTimeoutError::Disconnected) =
                rx.recv_timeout(left.min(Duration::from_millis(250)))
            {
                return Err(Error::Libtorrent("alert loop stopped".into()));
            }
        }
    }

    /// Stores an immutable item in the DHT and waits until the put finished (jlibtorrent `dhtPutItem(Entry)`
    /// starts it without waiting). Returns the item's target hash and the number of nodes that stored it.
    ///
    /// # Errors
    ///
    /// [`Error::Libtorrent`] when the DHT is not running or the put does not finish within `timeout`.
    pub fn dht_put_item(&self, item: &Entry, timeout: Duration) -> Result<(Sha1Hash, i32)> {
        let target = self.session.dht_put_immutable(item)?;
        let hex = Sha1Hash(target).to_hex();
        let stored = self.wait_for_alert(
            &["dht_put_alert"],
            timeout,
            || Ok(()),
            move |alert| match &alert.kind {
                AlertKind::DhtPut {
                    target: t,
                    num_success,
                    ..
                } if *t == hex => Some(*num_success),
                _ => None,
            },
        )?;
        Ok((Sha1Hash(target), stored))
    }

    /// Stores a signed mutable item (BEP 44) in the DHT and waits until the put finished, returning how many
    /// nodes stored it (jlibtorrent `dhtPutItem(byte[], byte[], Entry, byte[])` starts it without waiting).
    /// A newer value must use a higher `seq` than the one stored.
    ///
    /// # Errors
    ///
    /// [`Error::Libtorrent`] when the DHT is not running or the put does not finish within `timeout`.
    pub fn dht_put_mutable_item(
        &self,
        public: &PublicKey,
        secret: &SecretKey,
        salt: &[u8],
        seq: i64,
        item: &Entry,
        timeout: Duration,
    ) -> Result<i32> {
        let key_hex: String = public.iter().map(|b| format!("{b:02x}")).collect();
        let wanted_salt = salt.to_vec();
        self.wait_for_alert(
            &["dht_put_alert"],
            timeout,
            || {
                self.session
                    .dht_put_mutable(public, secret, salt, seq, item)
            },
            move |alert| match &alert.kind {
                AlertKind::DhtPut {
                    public_key,
                    salt: s,
                    seq: n,
                    num_success,
                    ..
                } if *public_key == key_hex && *s == wanted_salt && *n == seq => Some(*num_success),
                _ => None,
            },
        )
    }

    /// Looks an immutable item up in the DHT and waits for the answer (jlibtorrent
    /// `dhtGetItem(Sha1Hash, int)`). `Ok(None)` means the lookup finished and nobody has the item.
    ///
    /// # Errors
    ///
    /// [`Error::Libtorrent`] when the DHT is not running or no answer arrives within `timeout`.
    ///
    /// ```no_run
    /// use rlibtorrent::{settings, Entry, SessionManager, SettingsPack};
    /// use std::time::Duration;
    ///
    /// let mut pack = SettingsPack::new();
    /// pack.set_bool(settings::bools::ENABLE_DHT, true)?;
    /// let manager = SessionManager::start(&pack)?;
    /// let target = manager.session().dht_put_immutable(&Entry::string("hello"))?;
    /// let item = manager.dht_get_item(&rlibtorrent::Sha1Hash(target), Duration::from_secs(30))?;
    /// println!("{item:?}");
    /// # Ok::<(), rlibtorrent::Error>(())
    /// ```
    pub fn dht_get_item(&self, target: &Sha1Hash, timeout: Duration) -> Result<Option<Entry>> {
        let hex = target.to_hex();
        let found = self.wait_for_alert(
            &["dht_immutable_item_alert"],
            timeout,
            || self.session.dht_get_immutable(&target.0),
            move |alert| match &alert.kind {
                AlertKind::DhtImmutableItem { target: t, item } if *t == hex => Some(item.clone()),
                _ => None,
            },
        )?;
        Ok(found)
    }

    /// Looks a mutable item (BEP 44) up in the DHT and waits for the answer (jlibtorrent
    /// `dhtGetItem(byte[], byte[], int)`). `Ok(None)` means the lookup found none.
    ///
    /// Nodes can hold different versions, so this waits until the lookup ends, which takes longer
    /// when nodes are silent, and returns the version with the highest sequence number. When time
    /// runs out first, it returns the newest one seen. libtorrent does not say which lookup an
    /// answer belongs to: the end of an earlier one for the same key and salt ends this one too.
    ///
    /// # Errors
    ///
    /// [`Error::Libtorrent`] when the DHT is not running or no answer arrives within `timeout`.
    pub fn dht_get_mutable_item(
        &self,
        public: &PublicKey,
        salt: &[u8],
        timeout: Duration,
    ) -> Result<Option<MutableItem>> {
        let key_hex: String = public.iter().map(|b| format!("{b:02x}")).collect();
        let wanted_salt = salt.to_vec();
        self.listen(
            &["dht_mutable_item_alert"],
            || self.session.dht_get_mutable(public, salt),
            move |alert| match &alert.kind {
                AlertKind::DhtMutableItem {
                    key,
                    signature,
                    seq,
                    salt: s,
                    item,
                    authoritative,
                } if *key == key_hex && *s == wanted_salt => {
                    let item = item.clone().map(|item| MutableItem {
                        item,
                        signature: signature.clone(),
                        seq: *seq,
                    });
                    Some((item, *authoritative))
                }
                _ => None,
            },
            |answers| newest_item(answers, timeout),
        )
    }

    /// Asks the DHT for the peers of an info hash and waits for the first reply (jlibtorrent
    /// `dhtGetPeers(Sha1Hash, int)`). The list can be empty.
    ///
    /// # Errors
    ///
    /// [`Error::Libtorrent`] when the DHT is not running or no reply arrives within `timeout`.
    pub fn dht_get_peers(
        &self,
        info_hash: &Sha1Hash,
        timeout: Duration,
    ) -> Result<Vec<(String, u16)>> {
        self.wait_for_alert(
            &["dht_get_peers_reply_alert"],
            timeout,
            || self.session.dht_get_peers(&info_hash.0),
            |alert| match &alert.kind {
                AlertKind::DhtGetPeersReply { peers } => Some(peers.clone()),
                _ => None,
            },
        )
    }

    /// Runs `start`, then waits until `pick` accepts an alert of the classes `names`.
    fn wait_for_alert<T: Send + 'static>(
        &self,
        names: &[&str],
        timeout: Duration,
        start: impl FnOnce() -> Result<()>,
        pick: impl Fn(&Alert) -> Option<T> + Send + Sync + 'static,
    ) -> Result<T> {
        self.listen(names, start, pick, |found| {
            found.recv_timeout(timeout).map_err(|_| dht_timeout())
        })
    }

    /// Runs `start` after registering a listener for the alert classes `names`, then gives `wait` all that
    /// `pick` accepts. The listener is always removed again.
    fn listen<T: Send + 'static, R>(
        &self,
        names: &[&str],
        start: impl FnOnce() -> Result<()>,
        pick: impl Fn(&Alert) -> Option<T> + Send + Sync + 'static,
        wait: impl FnOnce(&mpsc::Receiver<T>) -> Result<R>,
    ) -> Result<R> {
        let (tx, rx) = mpsc::channel();
        let ids = crate::alert::ALERT_TYPES
            .iter()
            .filter(|(_, n)| names.contains(n))
            .map(|(i, _)| *i)
            .collect();
        let waiter: Arc<dyn AlertListener> = Arc::new(PickListener {
            ids,
            pick,
            tx: Mutex::new(tx),
        });
        self.add_listener(Arc::clone(&waiter));
        let outcome = start().and_then(|()| wait(&rx));
        self.remove_listener(&waiter);
        outcome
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
        if let Some(w) = plock(&self.worker).take() {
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

/// A listener that forwards what `pick` extracts from the alerts of the wanted types.
struct PickListener<T, F> {
    ids: Vec<i32>,
    pick: F,
    tx: Mutex<mpsc::Sender<T>>,
}

impl<T: Send, F: Fn(&Alert) -> Option<T> + Send + Sync> AlertListener for PickListener<T, F> {
    fn alert(&self, alert: &Alert) {
        if let Some(v) = (self.pick)(alert) {
            let _ = self.tx.lock().map(|tx| tx.send(v));
        }
    }

    fn types(&self) -> Option<Vec<i32>> {
        Some(self.ids.clone())
    }
}

/// A mutable DHT item as returned by [`SessionManager::dht_get_mutable_item`] (jlibtorrent `MutableItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutableItem {
    /// The stored value.
    pub item: Entry,
    /// The publisher's signature, hex.
    pub signature: String,
    /// The sequence number; a newer value must use a higher one.
    pub seq: i64,
}

fn dht_timeout() -> Error {
    Error::Libtorrent("timed out waiting for the DHT answer".into())
}

/// The newest version among the answers of a lookup, each with whether it is the last one.
fn newest_item(
    answers: &mpsc::Receiver<(Option<MutableItem>, bool)>,
    timeout: Duration,
) -> Result<Option<MutableItem>> {
    let start = Instant::now();
    let mut newest: Option<MutableItem> = None;
    while let Ok((item, last)) = answers.recv_timeout(timeout.saturating_sub(start.elapsed())) {
        newest = newest.into_iter().chain(item).max_by_key(|i| i.seq);
        if last {
            return Ok(newest);
        }
    }
    newest.map(Some).ok_or_else(dht_timeout)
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
                .is_some_and(|h| {
                    (self.hash.v1().is_some() && h.v1() == self.hash.v1())
                        || (self.hash.v2().is_some() && h.v2() == self.hash.v2())
                });
            if same {
                let _ = self.tx.lock().map(|tx| tx.send(()));
            }
        }
    }
}

const ALERTS_LOOP_FAILURE_BACKOFF: Duration = Duration::from_millis(100);

fn spawn_dispatch_thread(
    session: Arc<Session>,
    listeners: Arc<Listeners>,
    stop: Arc<AtomicBool>,
    counters: Arc<Counters>,
    net: Arc<NetState>,
    idx: Indexes,
) -> Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("rlibtorrent-alerts".into())
        .spawn(move || dispatch_loop(&session, &listeners, &stop, &counters, &net, &idx))
        .map_err(|e| Error::Io(e.to_string()))
}

fn panic_message(p: Box<dyn std::any::Any + Send>, default_msg: &str) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| default_msg.to_string())
}

fn dispatch_loop(
    session: &Session,
    listeners: &Listeners,
    stop: &AtomicBool,
    counters: &Counters,
    net: &NetState,
    idx: &Indexes,
) {
    let mut last_stats: Option<Instant> = None;
    let mut last_total = (0i64, 0i64, Instant::now());
    while !stop.load(Ordering::SeqCst) {
        let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if last_stats.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
                let _ = session.post_session_stats();
                last_stats = Some(Instant::now());
            }
            if !session.wait_for_alert(Duration::from_millis(100)) {
                return;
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
                net.observe(&alert);
                for l in &snapshot {
                    if l.types().is_none_or(|t| t.contains(&alert.type_id)) {
                        // A panicking listener must not kill the dispatcher; its message is kept for
                        // `SessionManager::last_alert_error`.
                        if let Err(p) =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                l.alert(&alert)
                            }))
                        {
                            *plock(&net.last_listener_panic) =
                                Some(panic_message(p, "alert listener panicked"));
                        }
                    }
                }
            }
        }));
        if let Err(p) = step {
            *plock(&net.last_loop_failure) = Some(panic_message(p, "alerts loop panicked"));
            net.loop_failures.fetch_add(1, Ordering::Release);
            std::thread::sleep(ALERTS_LOOP_FAILURE_BACKOFF);
        }
    }
}

/// libtorrent's `generate_fingerprint`: `-`, the two letter client name (`--` when it is not two letters),
/// the four version numbers as one character each (`0` to `9`, then `A` upward), `-`.
///
/// ```
/// use rlibtorrent::manager::generate_fingerprint;
///
/// assert_eq!(generate_fingerprint("LT", 2, 1, 3, 0), "-LT2130-");
/// assert_eq!(generate_fingerprint("LT", 1, 11, 0, 0), "-LT1B00-");
/// assert_eq!(generate_fingerprint("long", 1, 0, 0, 0), "---1000-");
/// ```
pub fn generate_fingerprint(name: &str, major: u32, minor: u32, revision: u32, tag: u32) -> String {
    let version_char = |v: u32| match v {
        0..=9 => char::from(b'0' + v as u8),
        _ => char::from_u32(u32::from(b'A') + (v - 10)).unwrap_or('0'),
    };
    let name: Vec<char> = name.chars().collect();
    let (a, b) = if name.len() == 2 {
        (name[0], name[1])
    } else {
        ('-', '-')
    };
    format!(
        "-{a}{b}{}{}{}{}-",
        version_char(major),
        version_char(minor),
        version_char(revision),
        version_char(tag)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;

    fn observe(net: &NetState, kind: AlertKind) {
        net.observe(&Alert {
            kind,
            type_id: 0,
            category: crate::flags::AlertCategory::STATUS,
            timestamp_ms: 0,
            message: String::new(),
            torrent: None,
            fields: Vec::new(),
        });
    }

    fn external_ip(net: &NetState, address: &str) {
        observe(
            net,
            AlertKind::ExternalIp {
                address: address.into(),
            },
        );
    }

    fn listen(net: &NetState, address: &str, port: u16, socket_type: SocketType) {
        observe(
            net,
            AlertKind::ListenSucceeded {
                address: address.into(),
                port,
                socket_type: socket_type as i32,
            },
        );
    }

    /// An external peer needs a plain listener of the same address family.
    #[test]
    fn external_peer_uses_its_own_address_family() {
        let net = NetState::new();
        external_ip(&net, "2001:db8::9");
        listen(&net, "127.0.0.1", 7000, SocketType::Tcp);
        assert_eq!(net.magnet_peers(), "");
        listen(&net, "2001:db8::1", 7001, SocketType::Tcp);
        listen(&net, "127.0.0.1", 7000, SocketType::Tcp);
        assert_eq!(
            net.magnet_peers(),
            "&x.pe=[2001:db8::9]:7001&x.pe=[2001:db8::1]:7001"
        );
    }

    /// TLS listeners cannot replace either plain port in a magnet link.
    #[test]
    fn tls_listeners_preserve_plain_ports() {
        let net = NetState::new();
        external_ip(&net, "203.0.113.9");
        listen(&net, "192.0.2.1", 7000, SocketType::Tcp);
        listen(&net, "192.0.2.1", 7002, SocketType::TcpSsl);
        listen(&net, "192.0.2.1", 7003, SocketType::UtpSsl);
        assert_eq!(
            net.magnet_peers(),
            "&x.pe=203.0.113.9:7000&x.pe=192.0.2.1:7000"
        );
    }

    /// Neither listener nor external IP alerts can advertise these addresses.
    #[test]
    fn unusable_addresses_are_not_advertised() {
        let net = NetState::new();
        for address in [
            "0.0.0.0",
            "::",
            "127.0.0.1",
            "::1",
            "224.0.0.1",
            "ff02::1",
            "169.254.1.2",
            "febf::1%2",
        ] {
            listen(&net, address, 7000, SocketType::Utp);
            external_ip(&net, address);
            assert_eq!(net.magnet_peers(), "", "{address}");
        }
    }

    /// A collision leaves the existing directory, its contents and any link intact.
    #[test]
    fn magnet_dir_refuses_existing_entries() {
        let nonce = RandomState::new().hash_one(());
        let dir = std::env::temp_dir().join(format!("rlt-test-{nonce:016x}"));
        create_magnet_dir(&dir).unwrap();
        let marker = dir.join("marker");
        std::fs::write(&marker, "keep").unwrap();
        assert!(matches!(create_magnet_dir(&dir), Err(Error::Io(_))));
        assert!(matches!(create_magnet_dir(&marker), Err(Error::Io(_))));
        #[cfg(unix)]
        {
            let link = dir.join("link");
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            assert!(matches!(create_magnet_dir(&link), Err(Error::Io(_))));
            assert_eq!(std::fs::read_link(link).unwrap(), dir);
        }
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "keep");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_restart_alerts_loop_recovers_after_dead_worker() {
        let mut cfg = SettingsPack::new();
        cfg.set_str(settings::strings::LISTEN_INTERFACES, "127.0.0.1:0")
            .unwrap();
        cfg.set_bool(settings::bools::ENABLE_DHT, false).unwrap();
        cfg.set_bool(settings::bools::ENABLE_LSD, false).unwrap();
        cfg.set_bool(settings::bools::ENABLE_NATPMP, false).unwrap();
        cfg.set_bool(settings::bools::ENABLE_UPNP, false).unwrap();

        let m = SessionManager::start(&cfg).unwrap();
        assert!(m.is_alerts_loop_alive());
        assert!(!m.restart_alerts_loop().unwrap());

        // Gracefully stop the original worker, swap in an exited JoinHandle to simulate a dead
        // alerts loop while the session stays running, then restart it.
        m.stop.store(true, Ordering::SeqCst);
        if let Some(old) = plock(&m.worker).take() {
            let _ = old.join();
        }
        m.stop.store(false, Ordering::SeqCst);
        let dead = std::thread::spawn(|| {});
        while !dead.is_finished() {
            std::thread::sleep(Duration::from_millis(5));
        }
        *plock(&m.worker) = Some(dead);
        assert!(!m.is_alerts_loop_alive());

        assert!(
            m.restart_alerts_loop().unwrap(),
            "restart_alerts_loop must return Ok(true) when the previous loop exited"
        );
        assert!(m.is_alerts_loop_alive());

        let saw_alert = Arc::new(AtomicBool::new(false));
        struct Watch(Arc<AtomicBool>);
        impl AlertListener for Watch {
            fn alert(&self, _alert: &Alert) {
                self.0.store(true, Ordering::Release);
            }
        }
        m.add_listener(Arc::new(Watch(Arc::clone(&saw_alert))));
        m.session().post_session_stats().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !saw_alert.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            saw_alert.load(Ordering::Acquire),
            "restarted alerts loop must deliver alerts"
        );
    }

    /// What a lookup returns when the DHT answers with these versions, the last one final or not.
    fn lookup(versions: &[Option<i64>], ends: bool) -> Result<Option<i64>> {
        let (tx, rx) = mpsc::channel();
        for (i, seq) in versions.iter().enumerate() {
            let item = seq.map(|seq| MutableItem {
                item: Entry::Int(seq),
                signature: String::new(),
                seq,
            });
            tx.send((item, ends && i + 1 == versions.len())).unwrap();
        }
        let found = newest_item(&rx, Duration::from_millis(1))?;
        Ok(found.map(|i| i.seq))
    }

    #[test]
    fn a_lookup_returns_the_newest_version_not_the_first() {
        assert_eq!(lookup(&[Some(1), Some(2), Some(2)], true).unwrap(), Some(2));
        assert_eq!(lookup(&[Some(3), Some(1)], true).unwrap(), Some(3));
        assert_eq!(lookup(&[None], true).unwrap(), None);
    }

    #[test]
    fn a_lookup_that_runs_out_of_time_returns_the_newest_version_seen() {
        assert_eq!(lookup(&[Some(1), Some(2)], false).unwrap(), Some(2));
        assert!(lookup(&[], false).is_err());
    }
}
