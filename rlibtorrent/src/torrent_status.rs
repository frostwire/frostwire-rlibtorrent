//! A snapshot of a torrent's state (jlibtorrent `TorrentStatus`).

use crate::flags::TorrentFlags;
use crate::info_hash::InfoHash;
use rlibtorrent_sys as sys;

/// The phase a torrent is in (`lt::torrent_status::state_t`, jlibtorrent `TorrentStatus.State`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TorrentState {
    /// Verifying the files on disk.
    CheckingFiles,
    /// Fetching the metadata from peers (magnet links).
    DownloadingMetadata,
    /// Downloading pieces.
    Downloading,
    /// All wanted pieces are done, not all pieces are present.
    Finished,
    /// Complete and uploading.
    Seeding,
    /// Checking resume data.
    CheckingResumeData,
    /// A value this crate does not know yet.
    Unknown(i32),
}

impl TorrentState {
    /// Maps libtorrent's state number.
    ///
    /// ```
    /// use rlibtorrent::TorrentState;
    /// assert_eq!(TorrentState::from_raw(5), TorrentState::Seeding);
    /// ```
    pub fn from_raw(v: i32) -> Self {
        match v {
            1 => TorrentState::CheckingFiles,
            2 => TorrentState::DownloadingMetadata,
            3 => TorrentState::Downloading,
            4 => TorrentState::Finished,
            5 => TorrentState::Seeding,
            7 => TorrentState::CheckingResumeData,
            other => TorrentState::Unknown(other),
        }
    }
}

/// A point-in-time copy of everything libtorrent knows about a torrent.
///
/// Owned plain data: it can be stored, sent across threads and compared after the torrent is gone.
#[derive(Debug, Clone, PartialEq)]
pub struct TorrentStatus {
    /// Current phase.
    pub state: TorrentState,
    /// Torrent flags at the time of the snapshot.
    pub flags: TorrentFlags,
    /// Progress in `0.0..=1.0`.
    pub progress: f32,
    /// Progress in parts per million (exact).
    pub progress_ppm: i32,
    /// libtorrent error code (0 when none) and its message.
    pub error_code: i32,
    /// The error message, empty when none.
    pub error: String,
    /// Position in the download queue, -1 when not queued.
    pub queue_position: i32,
    /// Bytes downloaded this session (all, including protocol overhead).
    pub total_download: i64,
    /// Bytes uploaded this session.
    pub total_upload: i64,
    /// Payload bytes downloaded this session.
    pub total_payload_download: i64,
    /// Payload bytes uploaded this session.
    pub total_payload_upload: i64,
    /// Bytes that failed the hash check.
    pub total_failed_bytes: i64,
    /// Bytes downloaded twice.
    pub total_redundant_bytes: i64,
    /// Bytes of the whole torrent that are done.
    pub total_done: i64,
    /// Size of the whole torrent.
    pub total: i64,
    /// Bytes of the wanted pieces that are done.
    pub total_wanted_done: i64,
    /// Bytes wanted (files with priority above 0).
    pub total_wanted: i64,
    /// Bytes uploaded over the torrent's lifetime.
    pub all_time_upload: i64,
    /// Bytes downloaded over the torrent's lifetime.
    pub all_time_download: i64,
    /// Unix time the torrent was added.
    pub added_time: i64,
    /// Unix time it completed, 0 if not yet.
    pub completed_time: i64,
    /// Unix time a complete copy was last seen in the swarm.
    pub last_seen_complete: i64,
    /// Download rate, bytes/s.
    pub download_rate: i32,
    /// Upload rate, bytes/s.
    pub upload_rate: i32,
    /// Payload download rate, bytes/s.
    pub download_payload_rate: i32,
    /// Payload upload rate, bytes/s.
    pub upload_payload_rate: i32,
    /// Connected seeds.
    pub num_seeds: i32,
    /// Connected peers.
    pub num_peers: i32,
    /// Seeds reported by the tracker, -1 if unknown.
    pub num_complete: i32,
    /// Leechers reported by the tracker, -1 if unknown.
    pub num_incomplete: i32,
    /// Seeds known to the torrent (connected or not).
    pub list_seeds: i32,
    /// Peers known to the torrent.
    pub list_peers: i32,
    /// Peers we could connect to.
    pub connect_candidates: i32,
    /// Pieces we have.
    pub num_pieces: i32,
    /// Number of full distributed copies in the swarm.
    pub distributed_full_copies: i32,
    /// Fraction of the next copy, in thousandths.
    pub distributed_fraction: i32,
    /// Distributed copies as a float.
    pub distributed_copies: f32,
    /// Block size in bytes.
    pub block_size: i32,
    /// Peers we are uploading to.
    pub num_uploads: i32,
    /// Connections.
    pub num_connections: i32,
    /// Upload slot limit.
    pub uploads_limit: i32,
    /// Connection limit.
    pub connections_limit: i32,
    /// Bytes queued for upload bandwidth.
    pub up_bandwidth_queue: i32,
    /// Bytes queued for download bandwidth.
    pub down_bandwidth_queue: i32,
    /// Seed rank for the queue.
    pub seed_rank: i32,
    /// True while seeding.
    pub is_seeding: bool,
    /// True when all wanted pieces are done.
    pub is_finished: bool,
    /// True once the metadata is known.
    pub has_metadata: bool,
    /// True when an incoming connection was ever accepted.
    pub has_incoming: bool,
    /// True while the storage is being moved.
    pub moving_storage: bool,
    /// Seconds since the last upload, -1 never.
    pub last_upload: i64,
    /// Seconds since the last download, -1 never.
    pub last_download: i64,
    /// Seconds the torrent has been active.
    pub active_duration: i64,
    /// Seconds spent finished.
    pub finished_duration: i64,
    /// Seconds spent seeding.
    pub seeding_duration: i64,
    /// Seconds until the next tracker announce.
    pub next_announce: i64,
    /// The info hash.
    pub info_hash: InfoHash,
    /// True while announcing to trackers.
    pub announcing_to_trackers: bool,
    /// True while announcing to local service discovery.
    pub announcing_to_lsd: bool,
    /// True while announcing to the DHT.
    pub announcing_to_dht: bool,
    /// Storage allocation mode (0 allocate, 1 sparse).
    pub storage_mode: i32,
    /// Which pieces we have; empty unless [`StatusFlags::QUERY_PIECES`](crate::StatusFlags) was set.
    pub pieces: Vec<bool>,
    /// Which pieces are verified; empty unless `QUERY_VERIFIED_PIECES` was set.
    pub verified_pieces: Vec<bool>,
    /// The torrent name.
    pub name: String,
    /// The save path.
    pub save_path: String,
    /// The tracker last announced to.
    pub current_tracker: String,
}

impl TorrentStatus {
    /// Copies a native status. The strings are cloned, the native ones are not freed here.
    ///
    /// # Safety
    /// `s` must be a fully initialised status whose string pointers are null or valid NUL-terminated strings.
    pub(crate) unsafe fn from_raw(s: &sys::rlt_torrent_status) -> Self {
        // SAFETY: the caller guarantees the string pointers.
        let (name, save_path, error, current_tracker) = unsafe {
            (
                crate::ffi_util::borrow_string(s.name),
                crate::ffi_util::borrow_string(s.save_path),
                crate::ffi_util::borrow_string(s.error),
                crate::ffi_util::borrow_string(s.current_tracker),
            )
        };
        TorrentStatus {
            state: TorrentState::from_raw(s.state),
            flags: TorrentFlags(s.flags),
            progress: s.progress,
            progress_ppm: s.progress_ppm,
            error_code: s.error_code,
            error,
            queue_position: s.queue_position,
            total_download: s.total_download,
            total_upload: s.total_upload,
            total_payload_download: s.total_payload_download,
            total_payload_upload: s.total_payload_upload,
            total_failed_bytes: s.total_failed_bytes,
            total_redundant_bytes: s.total_redundant_bytes,
            total_done: s.total_done,
            total: s.total,
            total_wanted_done: s.total_wanted_done,
            total_wanted: s.total_wanted,
            all_time_upload: s.all_time_upload,
            all_time_download: s.all_time_download,
            added_time: s.added_time,
            completed_time: s.completed_time,
            last_seen_complete: s.last_seen_complete,
            download_rate: s.download_rate,
            upload_rate: s.upload_rate,
            download_payload_rate: s.download_payload_rate,
            upload_payload_rate: s.upload_payload_rate,
            num_seeds: s.num_seeds,
            num_peers: s.num_peers,
            num_complete: s.num_complete,
            num_incomplete: s.num_incomplete,
            list_seeds: s.list_seeds,
            list_peers: s.list_peers,
            connect_candidates: s.connect_candidates,
            num_pieces: s.num_pieces,
            distributed_full_copies: s.distributed_full_copies,
            distributed_fraction: s.distributed_fraction,
            distributed_copies: s.distributed_copies,
            block_size: s.block_size,
            num_uploads: s.num_uploads,
            num_connections: s.num_connections,
            uploads_limit: s.uploads_limit,
            connections_limit: s.connections_limit,
            up_bandwidth_queue: s.up_bandwidth_queue,
            down_bandwidth_queue: s.down_bandwidth_queue,
            seed_rank: s.seed_rank,
            is_seeding: s.is_seeding != 0,
            is_finished: s.is_finished != 0,
            has_metadata: s.has_metadata != 0,
            has_incoming: s.has_incoming != 0,
            moving_storage: s.moving_storage != 0,
            last_upload: s.last_upload,
            last_download: s.last_download,
            active_duration: s.active_duration,
            finished_duration: s.finished_duration,
            seeding_duration: s.seeding_duration,
            next_announce: s.next_announce,
            info_hash: InfoHash::from_raw(&s.info_hash),
            announcing_to_trackers: s.announcing_to_trackers != 0,
            announcing_to_lsd: s.announcing_to_lsd != 0,
            announcing_to_dht: s.announcing_to_dht != 0,
            storage_mode: s.storage_mode,
            // SAFETY: pieces/verified_pieces are null or point to n entries owned by the status.
            pieces: unsafe { crate::ffi_util::borrow_bytes(s.pieces, s.n_pieces) }
                .into_iter()
                .map(|b| b != 0)
                .collect(),
            verified_pieces: unsafe {
                crate::ffi_util::borrow_bytes(s.verified_pieces, s.n_verified_pieces)
            }
            .into_iter()
            .map(|b| b != 0)
            .collect(),
            name,
            save_path,
            current_tracker,
        }
    }
}
