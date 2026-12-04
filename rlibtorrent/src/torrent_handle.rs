//! A handle to a torrent inside a session (jlibtorrent `TorrentHandle`).

use crate::error::{Error, Result};
use crate::ffi_util::{check, check_ptr, cstring, take_bytes, take_string};
use crate::flags::{PauseFlags, ResumeDataFlags, StatusFlags, TorrentFlags};
use crate::info_hash::InfoHash;
use crate::torrent_info::{TorrentInfo, Tracker};
use crate::torrent_status::TorrentStatus;
use rlibtorrent_sys as sys;

/// `force_reannounce_with` flag: announce even if the tracker's minimum interval has not passed.
pub const REANNOUNCE_IGNORE_MIN_INTERVAL: u8 = 1;
/// `force_reannounce_with` flag: announce with high priority, skipping the announce queue.
pub const REANNOUNCE_HIGH_PRIORITY: u8 = 2;

/// A copy of libtorrent's `torrent_handle`: a weak reference to a torrent that lives in a session.
///
/// Cloning is cheap. All methods are safe to call from any thread. Once the torrent has been removed and libtorrent
/// has released it (a moment after the `TorrentRemoved` alert) every method that needs it fails with
/// [`Error::InvalidHandle`]; a handle never dangles.
///
/// ```no_run
/// use rlibtorrent::{AddTorrentParams, Session, SettingsPack};
///
/// let session = Session::new(&SettingsPack::new())?;
/// let mut params = AddTorrentParams::from_magnet("magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")?;
/// params.set_save_path("/tmp")?;
/// let handle = session.add_torrent(&params)?;
/// handle.pause()?;
/// println!("{:?}", handle.status()?.state);
/// # Ok::<(), rlibtorrent::Error>(())
/// ```
pub struct TorrentHandle {
    raw: *mut sys::rlt_torrent,
}

// SAFETY: lt::torrent_handle is a weak_ptr plus a session pointer; its member functions post to the
// session's io thread and are documented thread safe. The shim never mutates the handle itself.
unsafe impl Send for TorrentHandle {}
// SAFETY: see above; all methods take &self.
unsafe impl Sync for TorrentHandle {}

impl TorrentHandle {
    pub(crate) fn from_raw(raw: *mut sys::rlt_torrent) -> Result<Self> {
        check_ptr(raw).map(|raw| TorrentHandle { raw })
    }

    /// Clones a handle that is borrowed from a native alert batch.
    ///
    /// # Safety
    /// `p` must be a live `rlt_torrent` (null gives `None`).
    pub(crate) unsafe fn from_borrowed(p: *const sys::rlt_torrent) -> Option<Self> {
        if p.is_null() {
            return None;
        }
        // SAFETY: the caller guarantees p is live; the clone is independent of it.
        let raw = unsafe { sys::rlt_torrent_clone(p) };
        (!raw.is_null()).then_some(TorrentHandle { raw })
    }

    pub(crate) fn as_ptr(&self) -> *const sys::rlt_torrent {
        self.raw
    }

    /// True while the torrent is in its session.
    pub fn is_valid(&self) -> bool {
        // SAFETY: raw is live for &self.
        unsafe { sys::rlt_torrent_is_valid(self.raw) != 0 }
    }

    fn ensure_valid(&self) -> Result<()> {
        if self.is_valid() {
            Ok(())
        } else {
            Err(Error::InvalidHandle)
        }
    }

    /// The torrent's info hash.
    pub fn info_hash(&self) -> Result<InfoHash> {
        self.ensure_valid()?;
        // SAFETY: raw is live for &self.
        Ok(InfoHash::from_raw(&unsafe {
            sys::rlt_torrent_info_hash(self.raw)
        }))
    }

    /// A full snapshot of the torrent's state.
    pub fn status(&self) -> Result<TorrentStatus> {
        self.status_with(StatusFlags::ALL)
    }

    /// A snapshot computing only what `flags` asks for (cheaper for polling).
    pub fn status_with(&self, flags: StatusFlags) -> Result<TorrentStatus> {
        self.ensure_valid()?;
        // SAFETY: zeroed is a valid bit pattern for the plain-data status (null pointers, zero numbers).
        let mut raw: sys::rlt_torrent_status = unsafe { std::mem::zeroed() };
        // SAFETY: raw is a valid destination; the call fills it, and we clear its strings afterwards.
        let rc = unsafe { sys::rlt_torrent_status_get(self.raw, flags.bits(), &mut raw) };
        check(rc)?;
        // SAFETY: the shim initialised raw completely; strings are valid until clear.
        let status = unsafe { TorrentStatus::from_raw(&raw) };
        // SAFETY: raw's strings were allocated by the shim and are freed exactly once here.
        unsafe { sys::rlt_torrent_status_clear(&mut raw) };
        Ok(status)
    }

    /// Pauses the torrent (it stays in the session).
    pub fn pause(&self) -> Result<()> {
        self.pause_with(PauseFlags::NONE)
    }

    /// Pauses with flags, e.g. [`PauseFlags::GRACEFUL_PAUSE`].
    pub fn pause_with(&self, flags: PauseFlags) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_pause(self.raw, flags.bits()) })
    }

    /// Resumes a paused torrent.
    pub fn resume(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_resume(self.raw) })
    }

    /// Re-checks the files on disk.
    pub fn force_recheck(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_force_recheck(self.raw) })
    }

    /// Announces to the trackers now (all of them with `tracker_index` -1).
    pub fn force_reannounce(&self, seconds: i32, tracker_index: i32) -> Result<()> {
        self.force_reannounce_with(seconds, tracker_index, 0)
    }

    /// Like [`TorrentHandle::force_reannounce`] with libtorrent's reannounce flags
    /// ([`REANNOUNCE_IGNORE_MIN_INTERVAL`], [`REANNOUNCE_HIGH_PRIORITY`]).
    pub fn force_reannounce_with(&self, seconds: i32, tracker_index: i32, flags: u8) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_force_reannounce(self.raw, seconds, tracker_index, flags) })
    }

    /// Announces to the DHT now.
    pub fn force_dht_announce(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_force_dht_announce(self.raw) })
    }

    /// Asks for resume data; the answer arrives as a `SaveResumeData` alert (or `SaveResumeDataFailed`).
    pub fn save_resume_data(&self, flags: ResumeDataFlags) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_save_resume_data(self.raw, flags.bits()) })
    }

    /// True when the torrent's state changed since the last resume data save.
    pub fn need_save_resume_data(&self) -> Result<bool> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_need_save_resume_data(self.raw) } > 0)
    }

    /// The torrent flags.
    pub fn flags(&self) -> Result<TorrentFlags> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(TorrentFlags(unsafe { sys::rlt_torrent_flags(self.raw) }))
    }

    /// Sets the flags in `flags` (all of them) .
    pub fn set_flags(&self, flags: TorrentFlags) -> Result<()> {
        self.set_flags_masked(flags, flags)
    }

    /// Sets the bits of `mask` to the values they have in `flags`.
    pub fn set_flags_masked(&self, flags: TorrentFlags, mask: TorrentFlags) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_flags(self.raw, flags.bits(), mask.bits()) })
    }

    /// Clears the flags in `flags`.
    pub fn unset_flags(&self, flags: TorrentFlags) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_unset_flags(self.raw, flags.bits()) })
    }

    /// Upload rate limit in bytes/s (0 or -1: unlimited).
    pub fn set_upload_limit(&self, limit: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_upload_limit(self.raw, limit) })
    }

    /// Download rate limit in bytes/s (0 or -1: unlimited).
    pub fn set_download_limit(&self, limit: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_download_limit(self.raw, limit) })
    }

    /// The upload rate limit.
    pub fn upload_limit(&self) -> Result<i32> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_upload_limit(self.raw) })
    }

    /// The download rate limit.
    pub fn download_limit(&self) -> Result<i32> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_download_limit(self.raw) })
    }

    /// Caps the number of connections for this torrent.
    pub fn set_max_connections(&self, n: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_max_connections(self.raw, n) })
    }

    /// Caps the number of upload slots for this torrent.
    pub fn set_max_uploads(&self, n: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_max_uploads(self.raw, n) })
    }

    /// The connection cap.
    pub fn max_connections(&self) -> Result<i32> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_max_connections(self.raw) })
    }

    /// The upload slot cap.
    pub fn max_uploads(&self) -> Result<i32> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_max_uploads(self.raw) })
    }

    /// The torrent's metadata; `None` until a magnet link has fetched it. The returned [`TorrentInfo`]
    /// owns its data and outlives the torrent.
    pub fn torrent_info(&self) -> Result<Option<TorrentInfo>> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        let p = unsafe { sys::rlt_torrent_tinfo(self.raw) };
        Ok((!p.is_null()).then(|| TorrentInfo::from_raw(p).expect("non-null")))
    }

    /// Connects to a peer now. `flags` are libtorrent's pex flags (0 for none), `source` its peer source.
    pub fn connect_peer(&self, host: &str, port: u16, flags: u8, source: u8) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(host)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe {
            sys::rlt_torrent_connect_peer(self.raw, c.as_ptr(), i32::from(port), flags, source)
        })
    }

    /// Adds a tracker.
    pub fn add_tracker(&self, url: &str, tier: i32) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(url)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe { sys::rlt_torrent_add_tracker(self.raw, c.as_ptr(), tier) })
    }

    /// Replaces all trackers.
    pub fn replace_trackers(&self, trackers: &[Tracker]) -> Result<()> {
        self.ensure_valid()?;
        let urls: Vec<_> = trackers
            .iter()
            .map(|t| cstring(&t.url))
            .collect::<Result<_>>()?;
        let ptrs: Vec<_> = urls.iter().map(|c| c.as_ptr()).collect();
        let tiers: Vec<i32> = trackers.iter().map(|t| i32::from(t.tier)).collect();
        // SAFETY: raw is live; ptrs and tiers hold n valid entries, and the C strings outlive the call.
        check(unsafe {
            sys::rlt_torrent_replace_trackers(self.raw, ptrs.as_ptr(), tiers.as_ptr(), ptrs.len())
        })
    }

    /// The current trackers.
    pub fn trackers(&self) -> Result<Vec<Tracker>> {
        self.ensure_valid()?;
        // SAFETY: raw is live; indices stay below the count read just before.
        unsafe {
            let n = sys::rlt_torrent_num_trackers(self.raw);
            Ok((0..n.max(0))
                .map(|i| Tracker {
                    url: take_string(sys::rlt_torrent_tracker_url(self.raw, i)),
                    tier: sys::rlt_torrent_tracker_tier(self.raw, i) as u8,
                })
                .collect())
        }
    }

    /// The trackers with their full announce state (endpoints, failures, scrape data).
    pub fn announce_entries(&self) -> Result<Vec<crate::announce::AnnounceEntry>> {
        self.ensure_valid()?;
        // SAFETY: raw is live; each info is cleared after its copy; indices stay below the count.
        unsafe {
            let n = sys::rlt_torrent_num_trackers(self.raw);
            let mut out = Vec::new();
            for i in 0..n.max(0) {
                let mut info: sys::rlt_tracker_info = std::mem::zeroed();
                if sys::rlt_torrent_tracker_info(self.raw, i, &mut info) == 0 {
                    out.push(crate::announce::AnnounceEntry::from_raw(&info));
                    sys::rlt_tracker_info_clear(&mut info);
                }
            }
            Ok(out)
        }
    }

    /// Adds a web seed.
    pub fn add_url_seed(&self, url: &str) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(url)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe { sys::rlt_torrent_add_url_seed(self.raw, c.as_ptr()) })
    }

    /// Removes a web seed.
    pub fn remove_url_seed(&self, url: &str) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(url)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe { sys::rlt_torrent_remove_url_seed(self.raw, c.as_ptr()) })
    }

    /// Sets the priority of every file (0 skips, 4 normal, 7 top).
    pub fn prioritize_files(&self, priorities: &[u8]) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live; the slice is valid for the call.
        check(unsafe {
            sys::rlt_torrent_prioritize_files(self.raw, priorities.as_ptr(), priorities.len())
        })
    }

    /// The priority of every file.
    pub fn file_priorities(&self) -> Result<Vec<u8>> {
        self.ensure_valid()?;
        // SAFETY: raw is live; take_bytes frees the shim buffer.
        Ok(take_bytes(unsafe {
            sys::rlt_torrent_file_priorities(self.raw)
        }))
    }

    /// The priority of one file.
    pub fn file_priority(&self, file: i32) -> Result<u8> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        match unsafe { sys::rlt_torrent_file_priority(self.raw, file) } {
            -1 => Err(crate::ffi_util::lt_error()),
            v => Ok(v as u8),
        }
    }

    /// Sets the priority of every piece (one entry per piece).
    pub fn prioritize_pieces(&self, priorities: &[u8]) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live; the slice is valid for the call.
        check(unsafe {
            sys::rlt_torrent_prioritize_pieces(self.raw, priorities.as_ptr(), priorities.len())
        })
    }

    /// The priority of every piece.
    pub fn piece_priorities(&self) -> Result<Vec<u8>> {
        self.ensure_valid()?;
        // SAFETY: raw is live; take_bytes frees the shim buffer.
        Ok(take_bytes(unsafe {
            sys::rlt_torrent_piece_priorities(self.raw)
        }))
    }

    /// Sets the position in the download queue.
    pub fn set_queue_position(&self, position: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_queue_position(self.raw, position) })
    }

    /// The web seed URLs currently attached to the torrent.
    pub fn url_seeds(&self) -> Result<Vec<String>> {
        self.ensure_valid()?;
        // SAFETY: raw is live; indices stay below the count read just before.
        unsafe {
            let n = sys::rlt_torrent_num_url_seeds(self.raw);
            Ok((0..n)
                .map(|i| take_string(sys::rlt_torrent_url_seed(self.raw, i)))
                .collect())
        }
    }

    /// Asks for a `PieceAvailability` alert (the `piece_availability` field holds one count per piece).
    pub fn post_piece_availability(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_piece_availability(self.raw) })
    }

    /// Asks for a `FilePriorities` alert with the priority of every file.
    pub fn post_file_priorities(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_file_priorities(self.raw) })
    }

    /// Asks for a file status alert listing the files that are open.
    pub fn post_file_status(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_file_status(self.raw) })
    }

    /// Asks for a `FileProgress` alert with the bytes done per file.
    pub fn post_file_progress(&self, piece_granularity: bool) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_file_progress(self.raw, u8::from(piece_granularity)) })
    }

    /// Asks for a download queue alert listing the pieces in progress.
    pub fn post_download_queue(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_download_queue(self.raw) })
    }

    /// True while the torrent is part of its session; same as [`TorrentHandle::is_valid`].
    pub fn in_session(&self) -> bool {
        self.is_valid()
    }

    /// Sets one piece's priority.
    pub fn set_piece_priority(&self, piece: i32, priority: u8) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_set_piece_priority(self.raw, piece, priority) })
    }

    /// One piece's priority.
    pub fn piece_priority(&self, piece: i32) -> Result<u8> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        match unsafe { sys::rlt_torrent_piece_priority(self.raw, piece) } {
            -1 => Err(crate::ffi_util::lt_error()),
            v => Ok(v as u8),
        }
    }

    /// True when we have the piece.
    pub fn have_piece(&self, piece: i32) -> Result<bool> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        match unsafe { sys::rlt_torrent_have_piece(self.raw, piece) } {
            -1 => Err(crate::ffi_util::lt_error()),
            v => Ok(v == 1),
        }
    }

    /// Moves the files to another directory (progress arrives as storage alerts).
    pub fn move_storage(&self, path: &str, flags: u8) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(path)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe { sys::rlt_torrent_move_storage(self.raw, c.as_ptr(), flags) })
    }

    /// Renames a file inside the torrent.
    pub fn rename_file(&self, file: i32, name: &str) -> Result<()> {
        self.ensure_valid()?;
        let c = cstring(name)?;
        // SAFETY: raw is live; c is valid for the call.
        check(unsafe { sys::rlt_torrent_rename_file(self.raw, file, c.as_ptr()) })
    }

    /// Clears the torrent's error state.
    pub fn clear_error(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_clear_error(self.raw) })
    }

    /// Position in the download queue.
    pub fn queue_position(&self) -> Result<i32> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        Ok(unsafe { sys::rlt_torrent_queue_position(self.raw) })
    }

    /// Moves the torrent one step up the queue.
    pub fn queue_position_up(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_queue_up(self.raw) })
    }

    /// Moves the torrent one step down the queue.
    pub fn queue_position_down(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_queue_down(self.raw) })
    }

    /// Moves the torrent to the front of the queue.
    pub fn queue_position_top(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_queue_top(self.raw) })
    }

    /// Moves the torrent to the back of the queue.
    pub fn queue_position_bottom(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_queue_bottom(self.raw) })
    }

    /// Requests a piece's bytes; they arrive as a `ReadPiece` alert.
    pub fn read_piece(&self, piece: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_read_piece(self.raw, piece) })
    }

    /// Hands libtorrent the bytes of a piece (for a torrent in a custom storage flow).
    pub fn add_piece(&self, piece: i32, data: &[u8], overwrite: bool) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live; data is valid for the call (the shim copies it).
        check(unsafe {
            sys::rlt_torrent_add_piece(
                self.raw,
                piece,
                data.as_ptr(),
                data.len(),
                u32::from(overwrite),
            )
        })
    }

    /// Asks the tracker for scrape data.
    pub fn scrape_tracker(&self, tracker_index: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_scrape_tracker(self.raw, tracker_index) })
    }

    /// Flushes this torrent's disk cache.
    pub fn flush_cache(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_flush_cache(self.raw) })
    }

    /// Posts a `StateUpdate` alert with this torrent's status.
    pub fn post_status(&self, flags: StatusFlags) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_status(self.raw, flags.bits()) })
    }

    /// Posts a `PeerInfo` alert with the connected peers.
    pub fn post_peer_info(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_post_peer_info(self.raw) })
    }

    /// Sets the certificate files of an SSL torrent (paths of the PEM certificate, private key and
    /// Diffie-Hellman parameters, and the key passphrase).
    pub fn set_ssl_certificate(
        &self,
        certificate: &str,
        private_key: &str,
        dh_params: &str,
        passphrase: &str,
    ) -> Result<()> {
        self.ensure_valid()?;
        let (c, k, d, p) = (
            cstring(certificate)?,
            cstring(private_key)?,
            cstring(dh_params)?,
            cstring(passphrase)?,
        );
        // SAFETY: raw is live; all four C strings are valid for the call.
        check(unsafe {
            sys::rlt_torrent_set_ssl_certificate(
                self.raw,
                c.as_ptr(),
                k.as_ptr(),
                d.as_ptr(),
                p.as_ptr(),
            )
        })
    }

    /// A magnet link for this torrent.
    pub fn make_magnet_uri(&self) -> Result<String> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        let p = unsafe { sys::rlt_torrent_make_magnet(self.raw) };
        if p.is_null() {
            return Err(crate::ffi_util::lt_error());
        }
        Ok(take_string(p))
    }

    /// Asks libtorrent to download `piece` within `deadline_ms` milliseconds (streaming). With
    /// `alert_when_available` a `ReadPiece` alert delivers the bytes when the piece completes.
    pub fn set_piece_deadline(
        &self,
        piece: i32,
        deadline_ms: i32,
        alert_when_available: bool,
    ) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe {
            sys::rlt_torrent_set_piece_deadline(
                self.raw,
                piece,
                deadline_ms,
                u8::from(alert_when_available),
            )
        })
    }

    /// Removes the deadline of one piece.
    pub fn reset_piece_deadline(&self, piece: i32) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_reset_piece_deadline(self.raw, piece) })
    }

    /// Removes every piece deadline.
    pub fn clear_piece_deadlines(&self) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live.
        check(unsafe { sys::rlt_torrent_clear_piece_deadlines(self.raw) })
    }

    /// Connects to an I2P peer given the SHA-256 hash of its destination (see `Session` I2P settings).
    pub fn connect_i2p_peer(&self, destination_hash: &[u8; 32], source: u8) -> Result<()> {
        self.ensure_valid()?;
        // SAFETY: raw is live; the hash is 32 readable bytes.
        check(unsafe {
            sys::rlt_torrent_connect_peer_i2p(self.raw, destination_hash.as_ptr(), source)
        })
    }

    /// Bytes done per file.
    pub fn file_progress(&self, piece_granularity: bool) -> Result<Vec<i64>> {
        self.ensure_valid()?;
        let mut out: *mut i64 = std::ptr::null_mut();
        // SAFETY: raw is live; out receives a malloc'd array of n entries (or stays null for n == 0).
        let n = unsafe {
            sys::rlt_torrent_file_progress(self.raw, u8::from(piece_granularity), &mut out)
        };
        if out.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: out points to n initialised i64 values owned by us; freed once below.
        let v = unsafe { std::slice::from_raw_parts(out, n) }.to_vec();
        // SAFETY: out was malloc'd by the shim, rlt_string_free is its free().
        unsafe { sys::rlt_string_free(out.cast()) };
        Ok(v)
    }
}

impl Clone for TorrentHandle {
    fn clone(&self) -> Self {
        // SAFETY: raw is live for &self.
        Self::from_raw(unsafe { sys::rlt_torrent_clone(self.raw) })
            .expect("out of memory cloning a torrent handle")
    }
}

impl PartialEq for TorrentHandle {
    fn eq(&self, other: &Self) -> bool {
        // SAFETY: both handles are live.
        unsafe { sys::rlt_torrent_equals(self.raw, other.raw) != 0 }
    }
}

impl Eq for TorrentHandle {}

impl Drop for TorrentHandle {
    fn drop(&mut self) {
        // SAFETY: raw is owned by self and freed exactly once.
        unsafe { sys::rlt_torrent_free(self.raw) }
    }
}

impl std::fmt::Debug for TorrentHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TorrentHandle")
            .field("valid", &self.is_valid())
            .finish()
    }
}
