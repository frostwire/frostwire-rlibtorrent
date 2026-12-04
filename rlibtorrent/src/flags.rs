//! Bit flags: torrent flags, alert categories, pause/remove/resume-data flags.

use std::ops::{BitAnd, BitOr, BitOrAssign, Not};

macro_rules! flag_type {
    ($(#[$m:meta])* $name:ident($inner:ty) { $($(#[$cm:meta])* $c:ident = $bit:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
        pub struct $name(pub $inner);

        impl $name {
            $(
                $(#[$cm])*
                pub const $c: $name = $name((1 as $inner) << $bit);
            )*

            /// No flags set.
            pub const NONE: $name = $name(0);

            /// The raw bits.
            pub const fn bits(self) -> $inner {
                self.0
            }

            /// True when every bit of `other` is set in `self`.
            pub const fn contains(self, other: $name) -> bool {
                self.0 & other.0 == other.0
            }
        }

        impl BitOr for $name {
            type Output = $name;
            fn bitor(self, rhs: $name) -> $name {
                $name(self.0 | rhs.0)
            }
        }
        impl BitOrAssign for $name {
            fn bitor_assign(&mut self, rhs: $name) {
                self.0 |= rhs.0;
            }
        }
        impl BitAnd for $name {
            type Output = $name;
            fn bitand(self, rhs: $name) -> $name {
                $name(self.0 & rhs.0)
            }
        }
        impl Not for $name {
            type Output = $name;
            fn not(self) -> $name {
                $name(!self.0)
            }
        }
    };
}

flag_type! {
    /// Per-torrent behaviour flags (`lt::torrent_flags_t`, jlibtorrent `TorrentFlags`).
    ///
    /// ```
    /// use rlibtorrent::TorrentFlags;
    /// let f = TorrentFlags::PAUSED | TorrentFlags::SEQUENTIAL_DOWNLOAD;
    /// assert!(f.contains(TorrentFlags::PAUSED));
    /// assert!(!f.contains(TorrentFlags::SEED_MODE));
    /// ```
    TorrentFlags(u64) {
        /// Skip hash checking: the files are known complete.
        SEED_MODE = 0,
        /// The torrent does not download, only uploads (set by libtorrent on disk errors).
        UPLOAD_MODE = 1,
        /// Share mode: download for the benefit of the swarm.
        SHARE_MODE = 2,
        /// Apply the session's IP filter to this torrent's peers.
        APPLY_IP_FILTER = 3,
        /// The torrent is paused.
        PAUSED = 4,
        /// The queue system manages pausing and resuming.
        AUTO_MANAGED = 5,
        /// Adding a torrent that already exists is an error.
        DUPLICATE_IS_ERROR = 6,
        /// Subscribe to state_update_alert.
        UPDATE_SUBSCRIBE = 7,
        /// Super seeding (initial seeding) mode.
        SUPER_SEEDING = 8,
        /// Download pieces in order.
        SEQUENTIAL_DOWNLOAD = 9,
        /// Pause the torrent once its metadata is ready.
        STOP_WHEN_READY = 10,
        /// Replace the torrent's trackers with the ones in the params.
        OVERRIDE_TRACKERS = 11,
        /// Replace the torrent's web seeds with the ones in the params.
        OVERRIDE_WEB_SEEDS = 12,
        /// Resume data should be saved (read-only, set by libtorrent).
        NEED_SAVE_RESUME = 13,
        /// Pinned: exempt from queue limits.
        PINNED = 14,
        /// Let the params override values from resume data.
        OVERRIDE_RESUME_DATA = 15,
        /// Merge resume-data trackers with the params' trackers.
        MERGE_RESUME_TRACKERS = 16,
        /// Use the save path stored in the resume data.
        USE_RESUME_SAVE_PATH = 17,
        /// Merge resume-data web seeds with the params' web seeds.
        MERGE_RESUME_HTTP_SEEDS = 18,
        /// Do not use the DHT for this torrent.
        DISABLE_DHT = 19,
        /// Do not use local service discovery for this torrent.
        DISABLE_LSD = 20,
        /// Do not use peer exchange for this torrent.
        DISABLE_PEX = 21,
        /// Do not verify the files when adding (trust the resume data).
        NO_VERIFY_FILES = 22,
        /// New files default to priority 0 (not downloaded).
        DEFAULT_DONT_DOWNLOAD = 23,
        /// An I2P torrent: its peers are reached through the I2P network.
        I2P_TORRENT = 24,
        /// Disable v1 hashes of a hybrid torrent (behave as a v2 torrent).
        DISABLE_V1_HASHES = 25,
    }
}

impl TorrentFlags {
    /// Every flag bit (a mask for `TorrentHandle::set_flags_masked`).
    pub const ALL: TorrentFlags = TorrentFlags(u64::MAX);
}

flag_type! {
    /// Alert categories (`lt::alert_category_t`): the alert mask selects which categories a session posts.
    ///
    /// ```
    /// use rlibtorrent::AlertCategory;
    /// let mask = AlertCategory::ERROR | AlertCategory::STATUS;
    /// assert_ne!(mask, AlertCategory::ALL);
    /// ```
    AlertCategory(u32) {
        /// Errors.
        ERROR = 0,
        /// Peer events.
        PEER = 1,
        /// Port mapping (UPnP, NAT-PMP) events.
        PORT_MAPPING = 2,
        /// Storage events.
        STORAGE = 3,
        /// Tracker events.
        TRACKER = 4,
        /// Connection events.
        CONNECT = 5,
        /// Torrent status changes.
        STATUS = 6,
        /// IP block events.
        IP_BLOCK = 8,
        /// Performance warnings.
        PERFORMANCE_WARNING = 9,
        /// DHT events.
        DHT = 10,
        /// Session statistics.
        STATS = 11,
        /// Session log.
        SESSION_LOG = 13,
        /// Torrent log.
        TORRENT_LOG = 14,
        /// Peer log.
        PEER_LOG = 15,
        /// Incoming requests.
        INCOMING_REQUEST = 16,
        /// DHT log.
        DHT_LOG = 17,
        /// DHT operations.
        DHT_OPERATION = 18,
        /// Port mapping log.
        PORT_MAPPING_LOG = 19,
        /// Piece picker log.
        PICKER_LOG = 20,
        /// File progress.
        FILE_PROGRESS = 21,
        /// Piece progress.
        PIECE_PROGRESS = 22,
        /// Upload events.
        UPLOAD = 23,
        /// Block progress.
        BLOCK_PROGRESS = 24,
    }
}

impl AlertCategory {
    /// Every category (what libtorrent calls `alert_category::all`).
    pub const ALL: AlertCategory = AlertCategory(0x7fff_ffff);
}

flag_type! {
    /// Flags for [`Session::remove_torrent`](crate::Session::remove_torrent).
    RemoveFlags(u8) {
        /// Also delete the downloaded files.
        DELETE_FILES = 0,
        /// Also delete the part file.
        DELETE_PARTFILE = 1,
    }
}

flag_type! {
    /// Flags for [`TorrentHandle::save_resume_data`](crate::TorrentHandle::save_resume_data).
    ResumeDataFlags(u8) {
        /// Flush the disk cache first.
        FLUSH_DISK_CACHE = 0,
        /// Include the info dictionary (metadata) in the resume data.
        SAVE_INFO_DICT = 1,
        /// Only save when something changed since the last save.
        IF_COUNTERS_CHANGED = 3,
    }
}

flag_type! {
    /// Flags for [`TorrentHandle::pause`](crate::TorrentHandle::pause).
    PauseFlags(u8) {
        /// Wait for outstanding requests before pausing.
        GRACEFUL_PAUSE = 0,
    }
}

flag_type! {
    /// What to compute for [`TorrentHandle::status`](crate::TorrentHandle::status) (`status_flags_t`).
    StatusFlags(u32) {
        /// Query distributed copies.
        QUERY_DISTRIBUTED_COPIES = 0,
        /// Accurate download counters.
        QUERY_ACCURATE_DOWNLOAD_COUNTERS = 1,
        /// Query when the torrent was last seen complete.
        QUERY_LAST_SEEN_COMPLETE = 2,
        /// Query the piece bitfield.
        QUERY_PIECES = 3,
        /// Query the verified-pieces bitfield.
        QUERY_VERIFIED_PIECES = 4,
        /// Query the torrent file.
        QUERY_TORRENT_FILE = 5,
        /// Query the name.
        QUERY_NAME = 6,
        /// Query the save path.
        QUERY_SAVE_PATH = 7,
    }
}

impl StatusFlags {
    /// Everything libtorrent can compute (the default).
    pub const ALL: StatusFlags = StatusFlags(0xffff_ffff);
}

flag_type! {
    /// Flags for [`CreateTorrent::flags`](crate::CreateTorrent::flags) (`lt::create_flags_t`).
    CreateFlags(u32) {
        /// Align large files to piece boundaries (jlibtorrent `TorrentBuilder.alignment`).
        OPTIMIZE_ALIGNMENT = 0,
        /// Store merkle trees (deprecated BEP 30 style).
        MERKLE = 1,
        /// Record file modification times.
        MODIFICATION_TIME = 2,
        /// Keep symlinks as symlinks.
        SYMLINKS = 3,
        /// Support mutable torrents (BEP 52 layouts).
        MUTABLE_TORRENT_SUPPORT = 4,
        /// Create a v2-only torrent.
        V2_ONLY = 5,
        /// Create a v1-only torrent.
        V1_ONLY = 6,
        /// Sort files canonically (needed for reproducible hybrid torrents).
        CANONICAL_FILES = 7,
        /// Omit file attributes.
        NO_ATTRIBUTES = 8,
        /// Canonical files without padding after the last file.
        CANONICAL_FILES_NO_TAIL_PADDING = 9,
        /// Allow piece sizes that are not a power of two.
        ALLOW_ODD_PIECE_SIZE = 31,
    }
}

flag_type! {
    /// Flags for [`Session::save_state_with`](crate::Session::save_state_with) (`lt::save_state_flags_t`).
    SaveStateFlags(u32) {
        /// Save the session settings.
        SAVE_SETTINGS = 0,
        /// Save DHT settings.
        SAVE_DHT_SETTINGS = 1,
        /// Save the DHT state (node id and routing table).
        SAVE_DHT_STATE = 2,
        /// Save encryption settings.
        SAVE_ENCRYPTION_SETTINGS = 3,
        /// Save as a map instead of a list.
        SAVE_AS_MAP = 4,
        /// Save the proxy settings.
        SAVE_PROXY = 5,
        /// Save the I2P proxy settings.
        SAVE_I2P_PROXY = 6,
        /// Save extension state (for example smart ban).
        SAVE_EXTENSION_STATE = 11,
        /// Save the IP filter.
        SAVE_IP_FILTER = 12,
    }
}

impl SaveStateFlags {
    /// Everything.
    pub const ALL: SaveStateFlags = SaveStateFlags(0xffff_ffff);
}

flag_type! {
    /// Piece picker decisions reported by `picker_log` alerts (`lt::picker_flags_t`).
    PickerFlags(u32) {
        /// Prefer partial pieces by ratio.
        PARTIAL_RATIO = 0,
        /// Prioritize partial pieces.
        PRIORITIZE_PARTIALS = 1,
        /// Rarest first among partial pieces.
        RAREST_FIRST_PARTIALS = 2,
        /// Rarest first.
        RAREST_FIRST = 3,
        /// Reverse rarest first.
        REVERSE_RAREST_FIRST = 4,
        /// Suggested pieces.
        SUGGESTED_PIECES = 5,
        /// Prioritized sequential pieces.
        PRIO_SEQUENTIAL_PIECES = 6,
        /// Sequential pieces.
        SEQUENTIAL_PIECES = 7,
        /// Reverse pieces.
        REVERSE_PIECES = 8,
        /// Time critical pieces.
        TIME_CRITICAL = 9,
        /// Random pieces.
        RANDOM_PIECES = 10,
        /// Prefer contiguous blocks.
        PREFER_CONTIGUOUS = 11,
        /// Reverse sequential.
        REVERSE_SEQUENTIAL = 12,
        /// First backup picker.
        BACKUP1 = 13,
        /// Second backup picker.
        BACKUP2 = 14,
        /// End game mode.
        END_GAME = 15,
        /// Extent affinity.
        EXTENT_AFFINITY = 16,
    }
}
