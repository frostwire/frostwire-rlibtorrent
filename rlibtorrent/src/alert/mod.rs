//! Alerts: libtorrent's event stream (jlibtorrent `Alert` and the `alerts` package).
//!
//! Poll them with [`Session::pop_alerts`](crate::Session::pop_alerts). Every alert is an owned value with
//! the common fields (type id, category, timestamp, message, torrent handle) and a typed payload in
//! [`AlertKind`]. Alert kinds this crate does not decode yet arrive as [`AlertKind::Other`] with the
//! libtorrent name and message, so nothing is dropped.
//!
//! ```no_run
//! use rlibtorrent::{AlertKind, Session, SettingsPack};
//! use std::time::Duration;
//!
//! let session = Session::new(&SettingsPack::new())?;
//! if session.wait_for_alert(Duration::from_millis(500)) {
//!     for alert in session.pop_alerts() {
//!         match alert.kind {
//!             AlertKind::TorrentFinished => println!("done: {}", alert.message),
//!             _ => {}
//!         }
//!     }
//! }
//! # Ok::<(), rlibtorrent::Error>(())
//! ```

mod type_ids;

pub use type_ids::ALERT_TYPES;

use crate::add_torrent_params::AddTorrentParams;
use crate::entry::Entry;
use crate::ffi_util::{borrow_bytes, borrow_string};
use crate::flags::AlertCategory;
use crate::info_hash::InfoHash;
use crate::torrent_handle::TorrentHandle;
use crate::torrent_status::{TorrentState, TorrentStatus};
use rlibtorrent_sys as sys;

impl PeerInfo {
    /// Progress in parts per million (`progress` is the fraction).
    pub fn progress_ppm(&self) -> i32 {
        (f64::from(self.progress) * 1_000_000.0).round() as i32
    }
}

/// The address of a peer: an IP endpoint, or an I2P destination (identified by its SHA-256 hash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerEndpoint {
    /// IP address in text form, or the hex SHA-256 hash of the I2P destination.
    pub address: String,
    /// Port, 0 for I2P peers.
    pub port: u16,
    /// True for an I2P peer.
    pub i2p: bool,
}

/// A connected peer as reported by a `PeerInfo` alert (jlibtorrent `PeerInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct PeerInfo {
    /// Remote IP, empty for I2P peers.
    pub ip: String,
    /// Remote port, 0 for I2P peers.
    pub port: u16,
    /// Client name from the peer id or extension handshake.
    pub client: String,
    /// libtorrent peer flags.
    pub flags: u32,
    /// libtorrent peer source flags (tracker, DHT, PEX, LSD, ...).
    pub source: u32,
    /// Download speed, bytes/s.
    pub down_speed: i32,
    /// Upload speed, bytes/s.
    pub up_speed: i32,
    /// Payload download speed, bytes/s.
    pub payload_down_speed: i32,
    /// Payload upload speed, bytes/s.
    pub payload_up_speed: i32,
    /// Bytes downloaded from this peer.
    pub total_download: i64,
    /// Bytes uploaded to this peer.
    pub total_upload: i64,
    /// Fraction of the torrent the peer has.
    pub progress: f32,
    /// libtorrent connection type bits.
    pub connection_type: i32,
    /// Pieces the peer has.
    pub num_pieces: i32,
    /// For I2P peers, the hex of the destination hash.
    pub i2p_destination: Option<String>,
    /// The 20-byte peer id.
    pub peer_id: [u8; 20],
}

/// The typed payload of an alert.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum AlertKind {
    /// `add_torrent_alert`: the result of an asynchronous add. `error` is `None` on success.
    AddTorrent {
        /// The params the torrent was added with (carry the metadata once known).
        params: AddTorrentParams,
        /// libtorrent's error message, when the add failed.
        error: Option<String>,
    },
    /// `torrent_removed_alert`.
    TorrentRemoved {
        /// The info hash of the removed torrent (its handle is no longer valid).
        info_hash: InfoHash,
    },
    /// `torrent_finished_alert`: all wanted pieces are downloaded.
    TorrentFinished,
    /// `torrent_paused_alert`.
    TorrentPaused,
    /// `torrent_resumed_alert`.
    TorrentResumed,
    /// `torrent_checked_alert`: the initial file check finished.
    TorrentChecked,
    /// `state_changed_alert`.
    StateChanged {
        /// The new state.
        state: TorrentState,
        /// The previous state.
        previous: TorrentState,
    },
    /// `state_update_alert`: statuses of the torrents that changed (from `post_torrent_updates`).
    StateUpdate {
        /// One status per changed torrent.
        statuses: Vec<TorrentStatus>,
    },
    /// `save_resume_data_alert`: the answer to `save_resume_data`.
    SaveResumeData {
        /// The params to persist with [`AddTorrentParams::write_resume_data`].
        params: AddTorrentParams,
    },
    /// `save_resume_data_failed_alert`.
    SaveResumeDataFailed {
        /// The failure message.
        error: String,
    },
    /// `metadata_received_alert`: a magnet link got its metadata.
    MetadataReceived,
    /// `metadata_failed_alert`.
    MetadataFailed {
        /// The failure message.
        error: String,
    },
    /// `listen_succeeded_alert`.
    ListenSucceeded {
        /// The local address.
        address: String,
        /// The port.
        port: u16,
        /// libtorrent's socket type (0 tcp, 1 tcp_ssl, 2 udp, 3 i2p, ...).
        socket_type: i32,
    },
    /// `listen_failed_alert`.
    ListenFailed {
        /// The interface that failed.
        address: String,
        /// The port.
        port: u16,
        /// Failure message.
        error: String,
    },
    /// `torrent_error_alert`: the torrent stopped because of an error.
    TorrentError {
        /// The error message.
        error: String,
        /// The file involved, if any.
        filename: String,
    },
    /// `file_error_alert`.
    FileError {
        /// The file.
        filename: String,
        /// The error message.
        error: String,
    },
    /// `piece_finished_alert`.
    PieceFinished {
        /// Piece index.
        piece: i32,
    },
    /// `block_finished_alert`.
    BlockFinished {
        /// The peer the block came from.
        peer: PeerEndpoint,
        /// Piece index.
        piece: i32,
        /// Block index within the piece.
        block: i32,
    },
    /// `hash_failed_alert`.
    HashFailed {
        /// Piece index.
        piece: i32,
    },
    /// `file_completed_alert`.
    FileCompleted {
        /// File index.
        index: i32,
    },
    /// `file_renamed_alert`.
    FileRenamed {
        /// File index.
        index: i32,
        /// The new name.
        new_name: String,
    },
    /// `storage_moved_alert`.
    StorageMoved {
        /// The new path.
        path: String,
        /// The old path.
        old_path: String,
    },
    /// `read_piece_alert`.
    ReadPiece {
        /// Piece index.
        piece: i32,
        /// The piece bytes (empty on error).
        data: Vec<u8>,
        /// libtorrent error code, 0 on success.
        error_code: i32,
    },
    /// `tracker_error_alert`.
    TrackerError {
        /// The tracker URL.
        url: String,
        /// libtorrent's error message.
        error: String,
        /// The failure reason the tracker sent.
        failure_reason: String,
        /// Consecutive failures.
        times_in_row: i32,
    },
    /// `tracker_warning_alert`.
    TrackerWarning {
        /// The tracker URL.
        url: String,
        /// The warning.
        warning: String,
    },
    /// `tracker_reply_alert`.
    TrackerReply {
        /// The tracker URL.
        url: String,
        /// Peers in the reply.
        num_peers: i32,
    },
    /// `tracker_announce_alert`.
    TrackerAnnounce {
        /// The tracker URL.
        url: String,
        /// The announce event (0 none, 1 completed, 2 started, 3 stopped, 4 paused).
        event: i32,
    },
    /// `scrape_reply_alert`.
    ScrapeReply {
        /// The tracker URL.
        url: String,
        /// Seeds.
        complete: i32,
        /// Leechers.
        incomplete: i32,
    },
    /// `scrape_failed_alert`.
    ScrapeFailed {
        /// The tracker URL.
        url: String,
        /// The message.
        error: String,
    },
    /// `peer_connect_alert`.
    PeerConnect {
        /// The peer.
        peer: PeerEndpoint,
        /// libtorrent socket type.
        socket_type: i32,
    },
    /// `peer_disconnected_alert`.
    PeerDisconnected {
        /// The peer.
        peer: PeerEndpoint,
        /// The message.
        error: String,
        /// libtorrent's close reason code.
        reason: i32,
    },
    /// `peer_error_alert`.
    PeerError {
        /// The peer.
        peer: PeerEndpoint,
        /// The message.
        error: String,
    },
    /// `peer_ban_alert`.
    PeerBan {
        /// The peer.
        peer: PeerEndpoint,
    },
    /// `peer_info_alert`: the answer to `post_peer_info`.
    PeerInfoList {
        /// Connected peers.
        peers: Vec<PeerInfo>,
    },
    /// `session_stats_alert`: the counters, in the order of `session_stats_metrics`.
    SessionStats {
        /// Counter values.
        counters: Vec<i64>,
    },
    /// `dht_stats_alert`: active lookups and routing table buckets.
    DhtStats {
        /// Lookups in flight.
        lookups: Vec<DhtLookup>,
        /// Routing table buckets.
        buckets: Vec<DhtRoutingBucket>,
    },
    /// `dht_get_peers_reply_alert`: peers found for an info hash.
    DhtGetPeersReply {
        /// The peers as (ip, port).
        peers: Vec<(String, u16)>,
    },
    /// `dht_live_nodes_alert`: live DHT nodes near an id.
    DhtLiveNodes {
        /// Nodes as (id hex, ip, port).
        nodes: Vec<DhtNode>,
    },
    /// `dht_sample_infohashes_alert` (BEP 51).
    DhtSampleInfohashes {
        /// Sampled info hashes (hex).
        samples: Vec<String>,
        /// Nodes the answer pointed to.
        nodes: Vec<DhtNode>,
    },
    /// `file_progress_alert`: bytes done per file.
    FileProgress {
        /// One entry per file.
        files: Vec<i64>,
    },
    /// `file_priorities_alert`.
    FilePriorities {
        /// One priority per file.
        priorities: Vec<u8>,
    },
    /// `dht_immutable_item_alert`: an immutable item (BEP 44) was fetched.
    DhtImmutableItem {
        /// The item's target hash (hex).
        target: String,
        /// The stored value.
        item: Option<Entry>,
    },
    /// `dht_mutable_item_alert`: a mutable item (BEP 44) was fetched.
    DhtMutableItem {
        /// The publisher's public key (hex).
        key: String,
        /// The signature (hex).
        signature: String,
        /// The sequence number.
        seq: i64,
        /// The salt.
        salt: String,
        /// The stored value.
        item: Option<Entry>,
        /// True when the item came from the nodes closest to the target.
        authoritative: bool,
    },
    /// `dht_direct_response_alert`: the answer (or timeout) of `dht_direct_request`.
    DhtDirectResponse {
        /// The node that answered.
        endpoint: String,
        /// The bencoded response, `None` on timeout.
        response: Option<Entry>,
    },
    /// `piece_info_alert`: pieces being downloaded, with their blocks (from `post_download_queue`).
    PieceInfo {
        /// The pieces in progress.
        pieces: Vec<PartialPieceInfo>,
    },
    /// `piece_availability_alert`: how many peers have each piece.
    PieceAvailability {
        /// One count per piece.
        availability: Vec<i32>,
    },
    /// `external_ip_alert`.
    ExternalIp {
        /// Our address as seen from outside.
        address: String,
    },
    /// An alert type without a typed payload yet. `peer` is set for peer alerts.
    Other {
        /// libtorrent's `what()` name, e.g. `"dht_bootstrap"`.
        name: String,
        /// The peer, for peer alerts.
        peer: Option<PeerEndpoint>,
    },
}

/// The value of a generic alert field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    /// An integer, enum, flag set or strong typedef.
    Int(i64),
    /// A string, hash (lower-case hex), address or error message.
    Str(String),
}

/// A named member of an alert, e.g. `tracker_url` of a tracker alert. Every public member of every
/// libtorrent alert class that is a scalar, string, hash, address or error code is available this way
/// (the list per alert is in `docs/alert-fields.tsv`); error codes appear as `<name>` (the value) and
/// `<name>_message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertField {
    /// libtorrent's member name.
    pub name: String,
    /// Its value.
    pub value: FieldValue,
}

/// One block of a piece being downloaded (jlibtorrent `BlockInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockInfo {
    /// The peer the block was requested from (empty when none).
    pub peer: String,
    /// Its port.
    pub peer_port: u16,
    /// 0 none, 1 requested, 2 writing, 3 finished.
    pub state: u8,
    /// Peers the block was requested from.
    pub num_peers: u16,
    /// Bytes received so far.
    pub bytes_progress: u32,
    /// Size of the block.
    pub block_size: u32,
}

/// A piece in progress (jlibtorrent `PartialPieceInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialPieceInfo {
    /// The piece index.
    pub piece_index: i32,
    /// Blocks in the piece.
    pub blocks_in_piece: i32,
    /// Blocks downloaded and hashed.
    pub finished: i32,
    /// Blocks being written to disk.
    pub writing: i32,
    /// Blocks requested.
    pub requested: i32,
    /// The blocks, in order.
    pub blocks: Vec<BlockInfo>,
}

/// A DHT node as reported in alerts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DhtNode {
    /// Node id (hex).
    pub id: String,
    /// IP address.
    pub ip: String,
    /// UDP port.
    pub port: u16,
}

/// An active DHT lookup (jlibtorrent `DhtLookup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DhtLookup {
    /// The kind of lookup, e.g. `get_peers`.
    pub kind: String,
    /// Requests in flight.
    pub outstanding_requests: i32,
    /// Requests that timed out.
    pub timeouts: i32,
    /// Responses received.
    pub responses: i32,
    /// Branch factor.
    pub branch_factor: i32,
    /// Nodes left to query.
    pub nodes_left: i32,
    /// Seconds since the last request was sent.
    pub last_sent: i32,
    /// Seconds since the first timeout.
    pub first_timeout: i32,
    /// The lookup target (hex).
    pub target: String,
}

/// A DHT routing table bucket (jlibtorrent `DhtRoutingBucket`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DhtRoutingBucket {
    /// Nodes in the bucket.
    pub num_nodes: i32,
    /// Replacement nodes.
    pub num_replacements: i32,
    /// Seconds since the bucket was last active.
    pub last_active: i32,
}

/// One libtorrent alert.
#[derive(Debug, Clone)]
pub struct Alert {
    /// libtorrent's alert type id (see [`ALERT_TYPES`]).
    pub type_id: i32,
    /// The categories the alert belongs to.
    pub category: AlertCategory,
    /// Milliseconds since the Unix epoch.
    pub timestamp_ms: i64,
    /// libtorrent's human readable description.
    pub message: String,
    /// The torrent the alert is about (torrent alerts only).
    pub torrent: Option<TorrentHandle>,
    /// The typed payload.
    pub kind: AlertKind,
    /// Every public member of the alert class as named fields.
    pub fields: Vec<AlertField>,
}

impl Alert {
    /// An integer field by libtorrent member name.
    ///
    /// ```no_run
    /// # fn demo(alert: &rlibtorrent::Alert) {
    /// if let Some(piece) = alert.field_int("piece_index") {
    ///     println!("piece {piece}");
    /// }
    /// # }
    /// ```
    pub fn field_int(&self, name: &str) -> Option<i64> {
        self.fields
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| match f.value {
                FieldValue::Int(v) => Some(v),
                FieldValue::Str(_) => None,
            })
    }

    /// A string field by libtorrent member name.
    pub fn field_str(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| match &f.value {
                FieldValue::Str(s) => Some(s.as_str()),
                FieldValue::Int(_) => None,
            })
    }

    /// The libtorrent class name of the alert, e.g. `"torrent_finished_alert"`, from the type id.
    ///
    /// ```
    /// use rlibtorrent::alert::{type_name, ALERT_TYPES};
    /// assert_eq!(type_name(ALERT_TYPES[0].0), Some("torrent_removed_alert"));
    /// ```
    pub fn type_name(&self) -> Option<&'static str> {
        type_name(self.type_id)
    }
}

/// The class name for a type id, if libtorrent defines one.
pub fn type_name(id: i32) -> Option<&'static str> {
    ALERT_TYPES.iter().find(|(i, _)| *i == id).map(|(_, n)| *n)
}

/// The class name libtorrent itself reports for a type id (empty when unknown). The table behind
/// [`type_name`] is generated from the headers; a test keeps the two in agreement.
pub fn native_type_name(id: i32) -> String {
    // SAFETY: rlt_alert_type_name returns a static NUL-terminated string.
    unsafe { borrow_string(sys::rlt_alert_type_name(id)) }
}

/// The number of alert types libtorrent defines at the pinned revision (including types this build does
/// not compile in).
pub fn native_num_alert_types() -> i32 {
    // SAFETY: plain integer query.
    unsafe { sys::rlt_num_alert_types() }
}

fn peer_endpoint(a: &sys::rlt_alert) -> PeerEndpoint {
    // SAFETY: s0 is null or a valid string owned by the batch for the duration of the decode.
    let address = unsafe { borrow_string(a.s0) };
    PeerEndpoint {
        address,
        port: a.i0 as u16,
        i2p: a.i4 == 1,
    }
}

fn peer_info(p: &sys::rlt_peer_info) -> PeerInfo {
    // SAFETY: the strings are null or valid, owned by the batch for the duration of the decode.
    let (ip, client, dest) = unsafe {
        (
            borrow_string(p.ip),
            borrow_string(p.client),
            borrow_string(p.i2p_destination),
        )
    };
    PeerInfo {
        ip,
        port: p.port as u16,
        client,
        flags: p.flags,
        source: p.source,
        down_speed: p.down_speed,
        up_speed: p.up_speed,
        payload_down_speed: p.payload_down_speed,
        payload_up_speed: p.payload_up_speed,
        total_download: p.total_download,
        total_upload: p.total_upload,
        progress: p.progress,
        connection_type: p.connection_type,
        num_pieces: p.num_pieces,
        i2p_destination: (!p.i2p_destination.is_null()).then_some(dest),
        peer_id: p.pid,
    }
}

/// Converts one native alert into an owned [`Alert`].
///
/// # Safety
/// `a` must be a valid alert from a live `rlt_alerts` batch (all pointers valid for the call).
pub(crate) unsafe fn decode(a: &sys::rlt_alert) -> Alert {
    // SAFETY: the caller guarantees the pointers in `a`.
    let (message, what, s0, s1, s2) = unsafe {
        (
            borrow_string(a.message),
            borrow_string(a.what),
            borrow_string(a.s0),
            borrow_string(a.s1),
            borrow_string(a.s2),
        )
    };
    // SAFETY: as above.
    let torrent = unsafe { TorrentHandle::from_borrowed(a.torrent) };
    let kind = match what.as_str() {
        "add_torrent" => AlertKind::AddTorrent {
            // SAFETY: params is null or a live atp of the batch; it is cloned.
            params: unsafe { clone_params(a.params) },
            error: (a.i0 != 0).then_some(s0),
        },
        "torrent_removed" => {
            // SAFETY: bytes/bytes_len describe a buffer of the batch.
            let b = unsafe { borrow_bytes(a.bytes, a.bytes_len) };
            let info_hash = match (a.i0 != 0, a.i1 != 0, b.len()) {
                (true, true, 20) => InfoHash::from_v1(b.try_into().unwrap_or([0; 20])),
                (true, _, 20) => InfoHash::from_v1(b.try_into().unwrap_or([0; 20])),
                (_, true, 32) => InfoHash::from_v2(b.try_into().unwrap_or([0; 32])),
                _ => InfoHash::default(),
            };
            AlertKind::TorrentRemoved { info_hash }
        }
        "torrent_finished" => AlertKind::TorrentFinished,
        "torrent_paused" => AlertKind::TorrentPaused,
        "torrent_resumed" => AlertKind::TorrentResumed,
        "torrent_checked" => AlertKind::TorrentChecked,
        "state_changed" => AlertKind::StateChanged {
            state: TorrentState::from_raw(a.i0 as i32),
            previous: TorrentState::from_raw(a.i1 as i32),
        },
        "state_update" => {
            let statuses = if a.statuses.is_null() {
                Vec::new()
            } else {
                // SAFETY: statuses points to n_statuses initialised entries of the batch.
                unsafe { std::slice::from_raw_parts(a.statuses, a.n_statuses) }
                    .iter()
                    // SAFETY: each entry is fully initialised with valid strings.
                    .map(|s| unsafe { TorrentStatus::from_raw(s) })
                    .collect()
            };
            AlertKind::StateUpdate { statuses }
        }
        // SAFETY: params is null or a live atp of the batch; it is cloned.
        "save_resume_data" => AlertKind::SaveResumeData {
            params: unsafe { clone_params(a.params) },
        },
        "save_resume_data_failed" => AlertKind::SaveResumeDataFailed { error: s0 },
        "metadata_received" => AlertKind::MetadataReceived,
        "metadata_failed" => AlertKind::MetadataFailed { error: s0 },
        "listen_succeeded" => AlertKind::ListenSucceeded {
            address: s0,
            port: a.i0 as u16,
            socket_type: a.i1 as i32,
        },
        "listen_failed" => AlertKind::ListenFailed {
            address: s0,
            port: a.i0 as u16,
            error: s1,
        },
        "torrent_error" => AlertKind::TorrentError {
            error: s0,
            filename: s1,
        },
        "file_error" => AlertKind::FileError {
            filename: s0,
            error: s1,
        },
        "piece_finished" => AlertKind::PieceFinished { piece: a.i0 as i32 },
        "block_finished" => AlertKind::BlockFinished {
            peer: peer_endpoint(a),
            block: a.i1 as i32,
            piece: a.i2 as i32,
        },
        "hash_failed" => AlertKind::HashFailed { piece: a.i0 as i32 },
        "file_completed" => AlertKind::FileCompleted { index: a.i0 as i32 },
        "file_renamed" => AlertKind::FileRenamed {
            index: a.i0 as i32,
            new_name: s0,
        },
        "storage_moved" => AlertKind::StorageMoved {
            path: s0,
            old_path: s1,
        },
        "read_piece" => AlertKind::ReadPiece {
            piece: a.i0 as i32,
            error_code: a.i1 as i32,
            // SAFETY: bytes/bytes_len describe a buffer of the batch.
            data: unsafe { borrow_bytes(a.bytes, a.bytes_len) },
        },
        "tracker_error" => AlertKind::TrackerError {
            url: s0,
            error: s1,
            failure_reason: s2,
            times_in_row: a.i1 as i32,
        },
        "tracker_warning" => AlertKind::TrackerWarning {
            url: s0,
            warning: s1,
        },
        "tracker_reply" => AlertKind::TrackerReply {
            url: s0,
            num_peers: a.i0 as i32,
        },
        "tracker_announce" => AlertKind::TrackerAnnounce {
            url: s0,
            event: a.i0 as i32,
        },
        "scrape_reply" => AlertKind::ScrapeReply {
            url: s0,
            incomplete: a.i0 as i32,
            complete: a.i1 as i32,
        },
        "scrape_failed" => AlertKind::ScrapeFailed { url: s0, error: s1 },
        "peer_connect" => AlertKind::PeerConnect {
            peer: peer_endpoint(a),
            socket_type: a.i1 as i32,
        },
        "peer_disconnected" => AlertKind::PeerDisconnected {
            peer: peer_endpoint(a),
            error: s1,
            reason: a.i2 as i32,
        },
        "peer_error" => AlertKind::PeerError {
            peer: peer_endpoint(a),
            error: s1,
        },
        "peer_ban" => AlertKind::PeerBan {
            peer: peer_endpoint(a),
        },
        "peer_info" => {
            let peers = if a.peers.is_null() {
                Vec::new()
            } else {
                // SAFETY: peers points to n_peers initialised entries of the batch.
                unsafe { std::slice::from_raw_parts(a.peers, a.n_peers) }
                    .iter()
                    .map(peer_info)
                    .collect()
            };
            AlertKind::PeerInfoList { peers }
        }
        "session_stats" => {
            // SAFETY: bytes/bytes_len describe a buffer of the batch holding native-endian i64 counters.
            let b = unsafe { borrow_bytes(a.bytes, a.bytes_len) };
            let counters = b
                .chunks_exact(8)
                .map(|c| i64::from_ne_bytes(c.try_into().unwrap_or([0; 8])))
                .collect();
            AlertKind::SessionStats { counters }
        }
        "external_ip" => AlertKind::ExternalIp { address: s0 },
        "dht_immutable_item" | "dht_mutable_item" | "dht_direct_response" => {
            // SAFETY: fields/n_fields describe an array of the batch.
            let fields = unsafe { decode_fields(a) };
            item_alert(&what, &fields)
        }
        "piece_info" => {
            // SAFETY: fields/n_fields describe an array of the batch.
            let fields = unsafe { decode_fields(a) };
            piece_info(&fields)
        }
        "dht_get_peers_reply"
        | "dht_live_nodes"
        | "dht_sample_infohashes"
        | "file_progress"
        | "file_priorities" => {
            // SAFETY: fields/n_fields describe an array of the batch.
            let fields = unsafe { decode_fields(a) };
            list_alert(&what, &fields)
        }
        "dht_stats" => {
            // SAFETY: fields/n_fields describe an array of the batch.
            let fields = unsafe { decode_fields(a) };
            dht_stats(&fields)
        }
        "piece_availability" => {
            // SAFETY: bytes/bytes_len describe a buffer of the batch holding native-endian i32 counts.
            let b = unsafe { borrow_bytes(a.bytes, a.bytes_len) };
            let availability = b
                .chunks_exact(4)
                .map(|c| i32::from_ne_bytes(c.try_into().unwrap_or([0; 4])))
                .collect();
            AlertKind::PieceAvailability { availability }
        }
        _ => AlertKind::Other {
            peer: (!a.s0.is_null() && a.bytes_len == 20).then(|| peer_endpoint(a)),
            name: what,
        },
    };
    Alert {
        type_id: a.type_,
        category: AlertCategory(a.category),
        timestamp_ms: a.timestamp_ms,
        message,
        torrent,
        kind,
        // SAFETY: fields/n_fields describe an array of the batch; names and strings are valid for the call.
        fields: unsafe { decode_fields(a) },
    }
}

/// # Safety
/// `a.fields` must be null or point to `a.n_fields` valid entries.
unsafe fn decode_fields(a: &sys::rlt_alert) -> Vec<AlertField> {
    if a.fields.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller guarantees the array.
    unsafe { std::slice::from_raw_parts(a.fields, a.n_fields) }
        .iter()
        .map(|f| AlertField {
            // SAFETY: names are static C strings; string values are owned by the batch.
            name: unsafe { borrow_string(f.name) },
            value: if f.kind == 0 {
                FieldValue::Int(f.i)
            } else {
                FieldValue::Str(unsafe { borrow_string(f.s) })
            },
        })
        .collect()
}

/// Clones a borrowed native `add_torrent_params` (null gives empty params).
///
/// # Safety
/// `p` must be null or a live `rlt_atp`.
unsafe fn clone_params(p: *const sys::rlt_atp) -> AddTorrentParams {
    if p.is_null() {
        return AddTorrentParams::new();
    }
    // SAFETY: the caller guarantees p is live.
    AddTorrentParams::from_raw(unsafe { sys::rlt_atp_clone(p) }).unwrap_or_default()
}

fn dht_stats(fields: &[AlertField]) -> AlertKind {
    let int = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| match f.value {
                FieldValue::Int(v) => Some(v),
                FieldValue::Str(_) => None,
            })
    };
    let text = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| match &f.value {
                FieldValue::Str(v) => Some(v.clone()),
                FieldValue::Int(_) => None,
            })
            .unwrap_or_default()
    };
    let n = |name: &str| i32::try_from(int(name).unwrap_or(0)).unwrap_or(0);
    let lookups = (0..int("active_requests_count").unwrap_or(0))
        .map(|i| {
            let k = |f: &str| format!("active_request.{i}.{f}");
            DhtLookup {
                kind: text(&k("type")),
                outstanding_requests: n(&k("outstanding_requests")),
                timeouts: n(&k("timeouts")),
                responses: n(&k("responses")),
                branch_factor: n(&k("branch_factor")),
                nodes_left: n(&k("nodes_left")),
                last_sent: n(&k("last_sent")),
                first_timeout: n(&k("first_timeout")),
                target: text(&k("target")),
            }
        })
        .collect();
    let buckets = (0..int("routing_table_count").unwrap_or(0))
        .map(|i| {
            let k = |f: &str| format!("routing_table.{i}.{f}");
            DhtRoutingBucket {
                num_nodes: n(&k("num_nodes")),
                num_replacements: n(&k("num_replacements")),
                last_active: n(&k("last_active")),
            }
        })
        .collect();
    AlertKind::DhtStats { lookups, buckets }
}

fn field_i(fields: &[AlertField], name: &str) -> i64 {
    fields
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| match f.value {
            FieldValue::Int(v) => Some(v),
            FieldValue::Str(_) => None,
        })
        .unwrap_or(0)
}

fn field_s(fields: &[AlertField], name: &str) -> String {
    fields
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| match &f.value {
            FieldValue::Str(v) => Some(v.clone()),
            FieldValue::Int(_) => None,
        })
        .unwrap_or_default()
}

fn dht_nodes(fields: &[AlertField]) -> Vec<DhtNode> {
    (0..field_i(fields, "nodes_count"))
        .map(|i| DhtNode {
            id: field_s(fields, &format!("nodes.{i}.id")),
            ip: field_s(fields, &format!("nodes.{i}.ip")),
            port: field_i(fields, &format!("nodes.{i}.port")) as u16,
        })
        .collect()
}

/// Alerts whose vector members the shim flattens into indexed fields.
fn list_alert(what: &str, fields: &[AlertField]) -> AlertKind {
    match what {
        "dht_get_peers_reply" => AlertKind::DhtGetPeersReply {
            peers: (0..field_i(fields, "peers_count"))
                .map(|i| {
                    (
                        field_s(fields, &format!("peers.{i}.ip")),
                        field_i(fields, &format!("peers.{i}.port")) as u16,
                    )
                })
                .collect(),
        },
        "dht_live_nodes" => AlertKind::DhtLiveNodes {
            nodes: dht_nodes(fields),
        },
        "dht_sample_infohashes" => AlertKind::DhtSampleInfohashes {
            samples: (0..field_i(fields, "samples_count"))
                .map(|i| field_s(fields, &format!("samples.{i}")))
                .collect(),
            nodes: dht_nodes(fields),
        },
        "file_progress" => AlertKind::FileProgress {
            files: (0..field_i(fields, "files_count"))
                .map(|i| field_i(fields, &format!("files.{i}")))
                .collect(),
        },
        _ => AlertKind::FilePriorities {
            priorities: (0..field_i(fields, "priorities_count"))
                .map(|i| field_i(fields, &format!("priorities.{i}")) as u8)
                .collect(),
        },
    }
}

fn piece_info(fields: &[AlertField]) -> AlertKind {
    let blocks: Vec<BlockInfo> = (0..field_i(fields, "blocks_count"))
        .map(|i| BlockInfo {
            peer: field_s(fields, &format!("blocks.{i}.peer_ip")),
            peer_port: field_i(fields, &format!("blocks.{i}.peer_port")) as u16,
            state: field_i(fields, &format!("blocks.{i}.state")) as u8,
            num_peers: field_i(fields, &format!("blocks.{i}.num_peers")) as u16,
            bytes_progress: field_i(fields, &format!("blocks.{i}.bytes_progress")) as u32,
            block_size: field_i(fields, &format!("blocks.{i}.block_size")) as u32,
        })
        .collect();
    let mut next = 0usize;
    let pieces = (0..field_i(fields, "pieces_count"))
        .map(|i| {
            let k = |f: &str| format!("pieces.{i}.{f}");
            let n = field_i(fields, &k("blocks_in_piece")).max(0) as usize;
            let slice = blocks
                .get(next..(next + n).min(blocks.len()))
                .unwrap_or(&[])
                .to_vec();
            next += n;
            PartialPieceInfo {
                piece_index: field_i(fields, &k("piece_index")) as i32,
                blocks_in_piece: n as i32,
                finished: field_i(fields, &k("finished")) as i32,
                writing: field_i(fields, &k("writing")) as i32,
                requested: field_i(fields, &k("requested")) as i32,
                blocks: slice,
            }
        })
        .collect();
    AlertKind::PieceInfo { pieces }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    s.as_bytes()
        .chunks_exact(2)
        .map(|p| {
            let d = |c: u8| (c as char).to_digit(16).map(|v| v as u8);
            Some((d(p[0])? << 4) | d(p[1])?)
        })
        .collect()
}

fn entry_field(fields: &[AlertField], name: &str) -> Option<Entry> {
    unhex(&field_s(fields, name)).and_then(|b| Entry::decode(&b).ok())
}

/// DHT alerts that carry a bencoded value (passed through the shim as hex).
fn item_alert(what: &str, fields: &[AlertField]) -> AlertKind {
    match what {
        "dht_immutable_item" => AlertKind::DhtImmutableItem {
            target: field_s(fields, "target"),
            item: entry_field(fields, "item_hex"),
        },
        "dht_mutable_item" => AlertKind::DhtMutableItem {
            key: field_s(fields, "key"),
            signature: field_s(fields, "signature"),
            seq: field_i(fields, "seq"),
            salt: field_s(fields, "salt"),
            item: entry_field(fields, "item_hex"),
            authoritative: field_i(fields, "authoritative") != 0,
        },
        _ => AlertKind::DhtDirectResponse {
            endpoint: format!(
                "{}:{}",
                field_s(fields, "endpoint"),
                field_i(fields, "endpoint_port")
            ),
            response: entry_field(fields, "response_hex"),
        },
    }
}
