//! The session: the engine instance that owns torrents, sockets, the DHT and the alert queue
//! (jlibtorrent `SessionManager` and `SessionHandle`).

use crate::add_torrent_params::AddTorrentParams;
use crate::alert::{self, Alert};
use crate::error::Result;
use crate::ffi_util::{check, check_ptr, take_bytes};
use crate::flags::{RemoveFlags, StatusFlags};
use crate::info_hash::InfoHash;
use crate::settings::SettingsPack;
use crate::torrent_handle::TorrentHandle;
use rlibtorrent_sys as sys;
use std::time::Duration;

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

    /// Serialises the session state (settings, DHT nodes, ...) for [`Session::from_state`].
    pub fn save_state(&self) -> Result<Vec<u8>> {
        // SAFETY: raw is live; take_bytes frees the buffer.
        let v = take_bytes(unsafe { sys::rlt_session_save_state(self.raw, 0xffff_ffff) });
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
