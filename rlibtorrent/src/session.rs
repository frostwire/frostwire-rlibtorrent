//! The session: the engine instance that owns torrents, sockets, the DHT and the alert queue
//! (jlibtorrent `SessionManager` and `SessionHandle`).

use crate::add_torrent_params::AddTorrentParams;
use crate::alert::{self, Alert};
use crate::ed25519::{PublicKey, SecretKey};
use crate::entry::Entry;
use crate::error::Result;
use crate::ffi_util::{check, check_ptr, cstring, take_bytes};
use crate::flags::{RemoveFlags, SaveStateFlags, StatusFlags};
use crate::info_hash::InfoHash;
use crate::settings::SettingsPack;
use crate::torrent_handle::TorrentHandle;
use rlibtorrent_sys as sys;
use std::time::Duration;

/// The disk I/O backend of a session (jlibtorrent `SessionParams.setDefaultDiskIO` and friends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskIo {
    /// libtorrent's default for the platform.
    Default = 0,
    /// Plain POSIX read/write calls.
    Posix = 1,
    /// `pread`/`pwrite` with a thread pool.
    Pread = 2,
    /// Memory-mapped files.
    Mmap = 3,
    /// Discards writes and reads zeros (for benchmarks).
    Disabled = 4,
}

/// `dht_announce` flag: announce as a seed.
pub const DHT_ANNOUNCE_SEED: u8 = 1;
/// `dht_announce` flag: use the implied port (the port the announce came from).
pub const DHT_ANNOUNCE_IMPLIED_PORT: u8 = 2;
/// `dht_announce` flag: the announce is for an SSL torrent.
pub const DHT_ANNOUNCE_SSL_TORRENT: u8 = 4;

/// Settings of a peer class: a group of peers that share rate limits and priorities
/// (libtorrent `peer_class_info`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerClassInfo {
    /// Peers of this class do not count against the unchoke slots.
    pub ignore_unchoke_slots: bool,
    /// Percentage by which the class scales the connection limit (100 is neutral).
    pub connection_limit_factor: i32,
    /// A label for debugging.
    pub label: String,
    /// Upload limit in bytes/s shared by the class (0 unlimited).
    pub upload_limit: i32,
    /// Download limit in bytes/s shared by the class (0 unlimited).
    pub download_limit: i32,
    /// Upload priority (1 to 255).
    pub upload_priority: i32,
    /// Download priority (1 to 255).
    pub download_priority: i32,
}

/// The kind of connection a peer class can be attached to by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerClassSocket {
    /// Plain TCP.
    Tcp = 0,
    /// TLS over TCP.
    TcpSsl = 1,
    /// uTP.
    Utp = 2,
    /// TLS over uTP.
    UtpSsl = 3,
    /// I2P.
    I2p = 4,
    /// WebRTC.
    Rtc = 5,
}

/// The protocol of a port mapping request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortmapProtocol {
    /// No protocol (libtorrent default).
    None = 0,
    /// TCP.
    Tcp = 1,
    /// UDP.
    Udp = 2,
}

/// A libtorrent session.
///
/// `Session` is `Send + Sync`: libtorrent posts every call to its own io thread, so sharing `&Session`
/// between threads is sound. Dropping the session shuts the engine down and blocks until it has stopped.
///
/// ```no_run
/// use rlibtorrent::{settings, Session, SettingsPack};
///
/// let mut pack = SettingsPack::new();
/// pack.set_str(settings::strings::LISTEN_INTERFACES, "127.0.0.1:0")?
///     .set_bool(settings::bools::ENABLE_DHT, false)?;
/// let session = Session::new(&pack)?;
/// assert!(!session.is_paused());
/// # Ok::<(), rlibtorrent::Error>(())
/// ```
pub struct Session {
    raw: *mut sys::rlt_session,
}

// SAFETY: lt::session is documented thread safe: all member functions post to the session's io thread.
unsafe impl Send for Session {}
// SAFETY: see above; every method takes &self and only calls thread safe libtorrent entry points.
unsafe impl Sync for Session {}

impl Session {
    /// Starts a session with the given settings.
    pub fn new(settings: &SettingsPack) -> Result<Self> {
        // SAFETY: settings is live for the call; the shim copies it.
        check_ptr(unsafe { sys::rlt_session_new(settings.as_ptr()) }).map(|raw| Session { raw })
    }

    /// Starts a session with a specific disk I/O backend.
    pub fn with_disk_io(settings: &SettingsPack, disk_io: DiskIo) -> Result<Self> {
        // SAFETY: settings is live for the call; the shim copies it.
        check_ptr(unsafe { sys::rlt_session_new_ex(settings.as_ptr(), disk_io as i32) })
            .map(|raw| Session { raw })
    }

    /// Restores a session from bytes produced by [`Session::save_state`]. `overrides`, when given, replaces
    /// the saved settings.
    pub fn from_state(state: &[u8], overrides: Option<&SettingsPack>) -> Result<Self> {
        let o = overrides.map_or(std::ptr::null(), SettingsPack::as_ptr);
        // SAFETY: state is a valid slice; o is null or a live pack, for the call.
        check_ptr(unsafe { sys::rlt_session_new_from_state(state.as_ptr(), state.len(), o) })
            .map(|raw| Session { raw })
    }

    /// Applies new settings to the running session.
    pub fn apply_settings(&self, settings: &SettingsPack) -> Result<()> {
        // SAFETY: raw is live; settings is valid for the call.
        check(unsafe { sys::rlt_session_apply_settings(self.raw, settings.as_ptr()) })
    }

    /// The session's current settings.
    pub fn settings(&self) -> Result<SettingsPack> {
        // SAFETY: raw is live.
        SettingsPack::from_raw(unsafe { sys::rlt_session_get_settings(self.raw) })
    }

    /// Adds a torrent and returns its handle. Adding a torrent that exists returns the existing handle
    /// unless the params carry `DUPLICATE_IS_ERROR`.
    pub fn add_torrent(&self, params: &AddTorrentParams) -> Result<TorrentHandle> {
        // SAFETY: raw is live; params is valid for the call (copied by the shim).
        TorrentHandle::from_raw(unsafe { sys::rlt_session_add_torrent(self.raw, params.as_ptr()) })
    }

    /// Adds a torrent without blocking; the result arrives as an `AddTorrent` alert.
    pub fn async_add_torrent(&self, params: &AddTorrentParams) -> Result<()> {
        // SAFETY: raw is live; params is valid for the call.
        check(unsafe { sys::rlt_session_async_add_torrent(self.raw, params.as_ptr()) })
    }

    /// Removes a torrent. Its handles become invalid; a `TorrentRemoved` alert follows.
    pub fn remove_torrent(&self, handle: &TorrentHandle, flags: RemoveFlags) -> Result<()> {
        // SAFETY: raw and the handle are live.
        check(unsafe { sys::rlt_session_remove_torrent(self.raw, handle.as_ptr(), flags.bits()) })
    }

    /// Finds a torrent by info hash.
    pub fn find_torrent(&self, hash: InfoHash) -> Option<TorrentHandle> {
        let raw = hash.to_raw();
        // SAFETY: raw (the session) is live; the hash struct is valid for the call.
        let p = unsafe { sys::rlt_session_find_torrent(self.raw, &raw) };
        TorrentHandle::from_raw(p).ok()
    }

    /// Handles of all torrents.
    pub fn torrents(&self) -> Vec<TorrentHandle> {
        let mut arr: *mut *mut sys::rlt_torrent = std::ptr::null_mut();
        // SAFETY: raw is live; arr receives a malloc'd array of n owned handles (or stays null).
        let n = unsafe { sys::rlt_session_torrents(self.raw, &mut arr) };
        if arr.is_null() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            // SAFETY: i < n, so the slot holds a live handle; we take ownership of it and null the slot so
            // the array free below does not free it twice.
            let h = unsafe {
                let h = *arr.add(i);
                *arr.add(i) = std::ptr::null_mut();
                h
            };
            if let Ok(handle) = TorrentHandle::from_raw(h) {
                out.push(handle);
            }
        }
        // SAFETY: arr and n came from rlt_session_torrents; all slots are now null, which the free skips.
        unsafe { sys::rlt_torrent_array_free(arr, n) };
        out
    }

    /// Pauses all torrents.
    pub fn pause(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_pause(self.raw) })
    }

    /// Resumes the session.
    pub fn resume(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_resume(self.raw) })
    }

    /// True while the session is paused.
    pub fn is_paused(&self) -> bool {
        // SAFETY: raw is live.
        unsafe { sys::rlt_session_is_paused(self.raw) > 0 }
    }

    /// True while the DHT is running.
    pub fn is_dht_running(&self) -> bool {
        // SAFETY: raw is live.
        unsafe { sys::rlt_session_is_dht_running(self.raw) > 0 }
    }

    /// The TCP/uTP port the session listens on (0 when it does not listen).
    pub fn listen_port(&self) -> u16 {
        // SAFETY: raw is live.
        u16::try_from(unsafe { sys::rlt_session_listen_port(self.raw) }).unwrap_or(0)
    }

    /// The SSL port the session listens on (0 when it does not listen).
    pub fn ssl_listen_port(&self) -> u16 {
        // SAFETY: raw is live.
        u16::try_from(unsafe { sys::rlt_session_ssl_listen_port(self.raw) }).unwrap_or(0)
    }

    /// Blocks up to `timeout` for alerts; true when some are waiting.
    pub fn wait_for_alert(&self, timeout: Duration) -> bool {
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: raw is live.
        unsafe { sys::rlt_session_wait_for_alert(self.raw, ms) > 0 }
    }

    /// Takes every alert currently queued, in order. One FFI call plus the conversion; alerts are owned.
    pub fn pop_alerts(&self) -> Vec<Alert> {
        // SAFETY: raw is live; the returned batch (or null on failure) is freed below.
        let batch = unsafe { sys::rlt_session_pop_alerts(self.raw) };
        if batch.is_null() {
            return Vec::new();
        }
        // SAFETY: batch is live until freed; each index below the length yields a valid alert whose
        // pointers stay valid until the batch is freed, and decode copies everything it keeps.
        let alerts = unsafe {
            let n = sys::rlt_alerts_len(batch);
            (0..n)
                .filter_map(|i| sys::rlt_alerts_at(batch, i).as_ref())
                .map(|a| alert::decode(a))
                .collect()
        };
        // SAFETY: batch is owned by us and freed exactly once.
        unsafe { sys::rlt_alerts_free(batch) };
        alerts
    }

    /// Asks for a `StateUpdate` alert with the torrents that changed since the last call.
    pub fn post_torrent_updates(&self, flags: StatusFlags) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_post_torrent_updates(self.raw, flags.bits()) })
    }

    /// Asks for a `SessionStats` alert.
    pub fn post_session_stats(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_post_session_stats(self.raw) })
    }

    /// Asks for a DHT stats alert.
    pub fn post_dht_stats(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_post_dht_stats(self.raw) })
    }

    /// Adds a DHT node (host and port) to bootstrap from.
    pub fn add_dht_node(&self, host: &str, port: u16) -> Result<()> {
        let h = cstring(host)?;
        // SAFETY: raw is live; h is valid for the call.
        check(unsafe { sys::rlt_session_add_dht_node(self.raw, h.as_ptr(), i32::from(port)) })
    }

    /// Looks up peers for an info hash in the DHT; results arrive as `DhtGetPeersReply` alerts.
    pub fn dht_get_peers(&self, info_hash: &[u8; 20]) -> Result<()> {
        // SAFETY: raw is live; the hash is 20 readable bytes.
        check(unsafe { sys::rlt_session_dht_get_peers(self.raw, info_hash.as_ptr()) })
    }

    /// Announces an info hash to the DHT (`port` 0 uses the listen port). `flags` are libtorrent's
    /// announce flags (1 seed, 2 implied port, 4 SSL torrent).
    pub fn dht_announce(&self, info_hash: &[u8; 20], port: u16, flags: u8) -> Result<()> {
        // SAFETY: raw is live; the hash is 20 readable bytes.
        check(unsafe {
            sys::rlt_session_dht_announce(self.raw, info_hash.as_ptr(), i32::from(port), flags)
        })
    }

    /// Asks for the live DHT nodes near a node id (`DhtLiveNodes` alert).
    pub fn dht_live_nodes(&self, node_id: &[u8; 20]) -> Result<()> {
        // SAFETY: raw is live; the id is 20 readable bytes.
        check(unsafe { sys::rlt_session_dht_live_nodes(self.raw, node_id.as_ptr()) })
    }

    /// Samples info hashes from a DHT node (BEP 51); the answer is a `DhtSampleInfohashes` alert.
    pub fn dht_sample_infohashes(&self, host: &str, port: u16, target: &[u8; 20]) -> Result<()> {
        let h = cstring(host)?;
        // SAFETY: raw is live; h and the target are valid for the call.
        check(unsafe {
            sys::rlt_session_dht_sample_infohashes(
                self.raw,
                h.as_ptr(),
                i32::from(port),
                target.as_ptr(),
            )
        })
    }

    /// Sends a custom DHT query (a bencoded dictionary) to a node; the reply is a `DhtDirectResponse` alert.
    pub fn dht_direct_request(&self, host: &str, port: u16, request: &Entry) -> Result<()> {
        let h = cstring(host)?;
        let b = request.encode();
        // SAFETY: raw is live; h and b are valid for the call (the shim decodes and copies).
        check(unsafe {
            sys::rlt_session_dht_direct_request(
                self.raw,
                h.as_ptr(),
                i32::from(port),
                b.as_ptr(),
                b.len(),
            )
        })
    }

    /// Stores an immutable item (BEP 44) and returns its target hash (SHA-1 of the bencoded value).
    pub fn dht_put_immutable(&self, value: &Entry) -> Result<[u8; 20]> {
        let b = value.encode();
        // SAFETY: raw is live; b is valid for the call; take_bytes frees the result.
        let v = take_bytes(unsafe {
            sys::rlt_session_dht_put_immutable(self.raw, b.as_ptr(), b.len())
        });
        v.try_into().map_err(|_| crate::ffi_util::lt_error())
    }

    /// Requests an immutable item; it arrives as a `DhtImmutableItem` alert.
    pub fn dht_get_immutable(&self, target: &[u8; 20]) -> Result<()> {
        // SAFETY: raw is live; the target is 20 readable bytes.
        check(unsafe { sys::rlt_session_dht_get_immutable(self.raw, target.as_ptr()) })
    }

    /// Stores a signed mutable item (BEP 44) under `public` and `salt` with sequence number `seq`
    /// (BEP 46 torrent pointers use the same call). A `DhtPut` alert reports the outcome.
    pub fn dht_put_mutable(
        &self,
        public: &PublicKey,
        secret: &SecretKey,
        salt: &[u8],
        seq: i64,
        value: &Entry,
    ) -> Result<()> {
        let b = value.encode();
        // SAFETY: raw is live; every pointer is valid for the call and copied by the shim.
        check(unsafe {
            sys::rlt_session_dht_put_mutable(
                self.raw,
                public.as_ptr(),
                secret.as_ptr(),
                salt.as_ptr(),
                salt.len(),
                seq,
                b.as_ptr(),
                b.len(),
            )
        })
    }

    /// Requests a mutable item; it arrives as a `DhtMutableItem` alert.
    pub fn dht_get_mutable(&self, public: &PublicKey, salt: &[u8]) -> Result<()> {
        // SAFETY: raw is live; the key and salt are valid for the call.
        check(unsafe {
            sys::rlt_session_dht_get_mutable(self.raw, public.as_ptr(), salt.as_ptr(), salt.len())
        })
    }

    /// Blocks the address range `first..=last` (flags: 1 blocks, 0 allows) for every torrent that applies
    /// the IP filter.
    pub fn ip_filter_add_rule(&self, first: &str, last: &str, flags: u32) -> Result<()> {
        let (a, b) = (cstring(first)?, cstring(last)?);
        // SAFETY: raw is live; a and b are valid for the call.
        check(unsafe { sys::rlt_session_ip_filter_add(self.raw, a.as_ptr(), b.as_ptr(), flags) })
    }

    /// Removes every IP filter rule.
    pub fn ip_filter_clear(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_ip_filter_clear(self.raw) })
    }

    /// The access flags the IP filter assigns to an address (1 means blocked).
    pub fn ip_filter_access(&self, address: &str) -> Result<u32> {
        let a = cstring(address)?;
        // SAFETY: raw is live; a is valid for the call.
        match unsafe { sys::rlt_session_ip_filter_access(self.raw, a.as_ptr()) } {
            -1 => Err(crate::ffi_util::lt_error()),
            v => Ok(v as u32),
        }
    }

    /// Blocks connections to a port range (flags: 1 blocks).
    pub fn port_filter_add_rule(&self, first: u16, last: u16, flags: u32) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe {
            sys::rlt_session_port_filter_add(self.raw, i32::from(first), i32::from(last), flags)
        })
    }

    /// Removes every port filter rule.
    pub fn port_filter_clear(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_port_filter_clear(self.raw) })
    }

    /// Asks the router (UPnP, NAT-PMP) for a port mapping; returns the mapping handles (one per
    /// transport). Success or failure arrives as `Portmap` / `PortmapError` alerts.
    pub fn add_port_mapping(
        &self,
        protocol: PortmapProtocol,
        external_port: u16,
        local_port: u16,
    ) -> Result<Vec<i32>> {
        let mut out = [0i32; 8];
        // SAFETY: raw is live; out has room for the 8 handles we offer.
        let n = unsafe {
            sys::rlt_session_add_port_mapping(
                self.raw,
                protocol as i32,
                i32::from(external_port),
                i32::from(local_port),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        if n < 0 {
            return Err(crate::ffi_util::lt_error());
        }
        Ok(out[..(n as usize).min(out.len())].to_vec())
    }

    /// Removes a port mapping by handle.
    pub fn delete_port_mapping(&self, handle: i32) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_delete_port_mapping(self.raw, handle) })
    }

    /// Rebinds the listen sockets (after the network changed) and, with `map_ports`, redoes port mapping.
    pub fn reopen_network_sockets(&self, map_ports: bool) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_reopen_network_sockets(self.raw, u8::from(map_ports)) })
    }

    /// True when the session listens on at least one socket.
    pub fn is_listening(&self) -> bool {
        // SAFETY: raw is live.
        unsafe { sys::rlt_session_is_listening(self.raw) > 0 }
    }

    /// Creates a peer class (a bandwidth group) and returns its id (0 to 31).
    pub fn create_peer_class(&self, name: &str) -> Result<i32> {
        let n = cstring(name)?;
        // SAFETY: raw is live; n is valid for the call.
        match unsafe { sys::rlt_session_create_peer_class(self.raw, n.as_ptr()) } {
            -1 => Err(crate::ffi_util::lt_error()),
            id => Ok(id),
        }
    }

    /// Deletes a peer class.
    pub fn delete_peer_class(&self, id: i32) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_delete_peer_class(self.raw, id) })
    }

    /// Reads the settings of a peer class.
    pub fn peer_class(&self, id: i32) -> Result<PeerClassInfo> {
        // SAFETY: zeroed is a valid bit pattern for the plain-data info (null label, zero numbers).
        let mut info: sys::rlt_peer_class_info = unsafe { std::mem::zeroed() };
        // SAFETY: raw is live; info is a valid destination; the label is cleared after the copy.
        check(unsafe { sys::rlt_session_get_peer_class(self.raw, id, &mut info) })?;
        let out = PeerClassInfo {
            ignore_unchoke_slots: info.ignore_unchoke_slots != 0,
            connection_limit_factor: info.connection_limit_factor,
            // SAFETY: label is null or a valid string until cleared.
            label: unsafe { crate::ffi_util::borrow_string(info.label) },
            upload_limit: info.upload_limit,
            download_limit: info.download_limit,
            upload_priority: info.upload_priority,
            download_priority: info.download_priority,
        };
        // SAFETY: the label was allocated by the shim and is freed exactly once.
        unsafe { sys::rlt_peer_class_info_clear(&mut info) };
        Ok(out)
    }

    /// Changes the settings of a peer class (limits take effect immediately).
    pub fn set_peer_class(&self, id: i32, info: &PeerClassInfo) -> Result<()> {
        let label = cstring(&info.label)?;
        let raw = sys::rlt_peer_class_info {
            ignore_unchoke_slots: i32::from(info.ignore_unchoke_slots),
            connection_limit_factor: info.connection_limit_factor,
            label: label.as_ptr().cast_mut(),
            upload_limit: info.upload_limit,
            download_limit: info.download_limit,
            upload_priority: info.upload_priority,
            download_priority: info.download_priority,
        };
        // SAFETY: raw_session is live; `raw` and its label are valid for the call (the shim only reads the
        // label and copies it).
        check(unsafe { sys::rlt_session_set_peer_class(self.raw, id, &raw) })
    }

    /// Puts peers whose address is in `first..=last` into the peer classes of `class_mask` (bit n is
    /// class n).
    pub fn peer_class_filter_add(&self, first: &str, last: &str, class_mask: u32) -> Result<()> {
        let (a, b) = (cstring(first)?, cstring(last)?);
        // SAFETY: raw is live; a and b are valid for the call.
        check(unsafe {
            sys::rlt_session_peer_class_filter_add(self.raw, a.as_ptr(), b.as_ptr(), class_mask)
        })
    }

    /// Removes every peer class filter rule.
    pub fn peer_class_filter_clear(&self) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_peer_class_filter_clear(self.raw) })
    }

    /// Puts every connection of a kind into a peer class.
    pub fn peer_class_type_add(&self, kind: PeerClassSocket, class_id: i32) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_peer_class_type_add(self.raw, kind as i32, class_id) })
    }

    /// Takes a connection kind out of a peer class.
    pub fn peer_class_type_remove(&self, kind: PeerClassSocket, class_id: i32) -> Result<()> {
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_session_peer_class_type_remove(self.raw, kind as i32, class_id) })
    }

    /// Serialises the whole session state (settings, DHT nodes, IP filter, ...) for [`Session::from_state`].
    pub fn save_state(&self) -> Result<Vec<u8>> {
        self.save_state_with(SaveStateFlags::ALL)
    }

    /// Serialises the parts of the session state selected by `flags`.
    pub fn save_state_with(&self, flags: SaveStateFlags) -> Result<Vec<u8>> {
        // SAFETY: raw is live; take_bytes frees the buffer.
        let v = take_bytes(unsafe { sys::rlt_session_save_state(self.raw, flags.bits()) });
        if v.is_empty() {
            Err(crate::ffi_util::lt_error())
        } else {
            Ok(v)
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: raw is owned by self and freed exactly once; the shim destroys the session, which joins
        // libtorrent's threads.
        unsafe { sys::rlt_session_free(self.raw) }
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("listen_port", &self.listen_port())
            .finish()
    }
}
