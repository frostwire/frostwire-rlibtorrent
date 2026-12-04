//! Small enums mirrored from libtorrent: priorities, storage modes, operations, socket types.

use std::fmt;

/// Download priority of a file or piece (jlibtorrent `Priority`).
///
/// ```
/// use rlibtorrent::enums::Priority;
/// assert_eq!(Priority::from_raw(4), Priority::Normal);
/// assert_eq!(Priority::Top.to_raw(), 7);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Do not download.
    Ignore,
    /// Lowest priority that downloads.
    Low,
    /// Priority 2.
    Priority2,
    /// Priority 3.
    Priority3,
    /// The default.
    Normal,
    /// Priority 5.
    Priority5,
    /// Priority 6.
    Priority6,
    /// Highest: pieces are picked first.
    Top,
}

impl Priority {
    /// libtorrent's number (0 to 7); other values clamp to 7.
    pub fn from_raw(v: u8) -> Self {
        match v {
            0 => Priority::Ignore,
            1 => Priority::Low,
            2 => Priority::Priority2,
            3 => Priority::Priority3,
            4 => Priority::Normal,
            5 => Priority::Priority5,
            6 => Priority::Priority6,
            _ => Priority::Top,
        }
    }

    /// libtorrent's number.
    pub fn to_raw(self) -> u8 {
        self as u8
    }

    /// `count` copies of a priority, for `prioritize_files` / `prioritize_pieces` (jlibtorrent
    /// `Priority.array`).
    pub fn array(self, count: usize) -> Vec<u8> {
        vec![self.to_raw(); count]
    }
}

/// How a torrent's files are allocated (jlibtorrent `StorageMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageMode {
    /// Allocate the full files up front.
    Allocate,
    /// Sparse files (the default).
    Sparse,
}

impl StorageMode {
    /// libtorrent's number (0 allocate, 1 sparse); `None` for anything else.
    pub fn from_raw(v: i32) -> Option<Self> {
        match v {
            0 => Some(StorageMode::Allocate),
            1 => Some(StorageMode::Sparse),
            _ => None,
        }
    }

    /// libtorrent's number.
    pub fn to_raw(self) -> i32 {
        self as i32
    }
}

/// What `move_storage` does with files that already exist at the target (jlibtorrent `MoveFlags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveFlags {
    /// Replace existing files (the default).
    AlwaysReplaceFiles,
    /// Fail when any file exists.
    FailIfExist,
    /// Keep existing files and use them.
    DontReplace,
}

impl MoveFlags {
    /// libtorrent's number.
    pub fn to_raw(self) -> u8 {
        self as u8
    }
}

/// The kind of socket in a listen or connect alert (jlibtorrent `SocketType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SocketType {
    /// Plain TCP.
    Tcp,
    /// TCP through a SOCKS5 proxy.
    Socks5,
    /// TCP through an HTTP proxy.
    Http,
    /// uTP.
    Utp,
    /// I2P.
    I2p,
    /// WebRTC data channel (WebTorrent).
    Rtc,
    /// TLS over TCP.
    TcpSsl,
    /// TLS over SOCKS5.
    Socks5Ssl,
    /// TLS over an HTTP proxy.
    HttpSsl,
    /// TLS over uTP.
    UtpSsl,
}

impl SocketType {
    /// Maps the number in `ListenSucceeded` / `PeerConnect` alerts.
    ///
    /// ```
    /// use rlibtorrent::enums::SocketType;
    /// assert_eq!(SocketType::from_raw(4), Some(SocketType::I2p));
    /// ```
    pub fn from_raw(v: i32) -> Option<Self> {
        Some(match v {
            0 => SocketType::Tcp,
            1 => SocketType::Socks5,
            2 => SocketType::Http,
            3 => SocketType::Utp,
            4 => SocketType::I2p,
            5 => SocketType::Rtc,
            6 => SocketType::TcpSsl,
            7 => SocketType::Socks5Ssl,
            8 => SocketType::HttpSsl,
            9 => SocketType::UtpSsl,
            _ => return None,
        })
    }
}

/// The operation that failed in an error alert (jlibtorrent `Operation`).
///
/// ```
/// use rlibtorrent::enums::Operation;
/// assert_eq!(Operation::from_raw(7), Operation::FileWrite);
/// assert_eq!(Operation::FileWrite.native_name(), "file_write");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Operation {
    /// `unknown`.
    Unknown,
    /// `bittorrent`.
    Bittorrent,
    /// `iocontrol`.
    Iocontrol,
    /// `getpeername`.
    Getpeername,
    /// `getname`.
    Getname,
    /// `alloc_recvbuf`.
    AllocRecvbuf,
    /// `alloc_sndbuf`.
    AllocSndbuf,
    /// `file_write`.
    FileWrite,
    /// `file_read`.
    FileRead,
    /// `file`.
    File,
    /// `sock_write`.
    SockWrite,
    /// `sock_read`.
    SockRead,
    /// `sock_open`.
    SockOpen,
    /// `sock_bind`.
    SockBind,
    /// `available`.
    Available,
    /// `encryption`.
    Encryption,
    /// `connect`.
    Connect,
    /// `ssl_handshake`.
    SslHandshake,
    /// `get_interface`.
    GetInterface,
    /// `sock_listen`.
    SockListen,
    /// `sock_bind_to_device`.
    SockBindToDevice,
    /// `sock_accept`.
    SockAccept,
    /// `parse_address`.
    ParseAddress,
    /// `enum_if`.
    EnumIf,
    /// `file_stat`.
    FileStat,
    /// `file_copy`.
    FileCopy,
    /// `file_fallocate`.
    FileFallocate,
    /// `file_hard_link`.
    FileHardLink,
    /// `file_remove`.
    FileRemove,
    /// `file_rename`.
    FileRename,
    /// `file_open`.
    FileOpen,
    /// `mkdir`.
    Mkdir,
    /// `check_resume`.
    CheckResume,
    /// `exception`.
    Exception,
    /// `alloc_cache_piece`.
    AllocCachePiece,
    /// `partfile_move`.
    PartfileMove,
    /// `partfile_read`.
    PartfileRead,
    /// `partfile_write`.
    PartfileWrite,
    /// `hostname_lookup`.
    HostnameLookup,
    /// `symlink`.
    Symlink,
    /// `handshake`.
    Handshake,
    /// `sock_option`.
    SockOption,
    /// `enum_route`.
    EnumRoute,
    /// `file_seek`.
    FileSeek,
    /// `timer`.
    Timer,
    /// `file_mmap`.
    FileMmap,
    /// `file_truncate`.
    FileTruncate,
}

impl Operation {
    /// Maps libtorrent's number; unknown numbers give [`Operation::Unknown`].
    pub fn from_raw(v: i32) -> Self {
        match v {
            0 => Operation::Unknown,
            1 => Operation::Bittorrent,
            2 => Operation::Iocontrol,
            3 => Operation::Getpeername,
            4 => Operation::Getname,
            5 => Operation::AllocRecvbuf,
            6 => Operation::AllocSndbuf,
            7 => Operation::FileWrite,
            8 => Operation::FileRead,
            9 => Operation::File,
            10 => Operation::SockWrite,
            11 => Operation::SockRead,
            12 => Operation::SockOpen,
            13 => Operation::SockBind,
            14 => Operation::Available,
            15 => Operation::Encryption,
            16 => Operation::Connect,
            17 => Operation::SslHandshake,
            18 => Operation::GetInterface,
            19 => Operation::SockListen,
            20 => Operation::SockBindToDevice,
            21 => Operation::SockAccept,
            22 => Operation::ParseAddress,
            23 => Operation::EnumIf,
            24 => Operation::FileStat,
            25 => Operation::FileCopy,
            26 => Operation::FileFallocate,
            27 => Operation::FileHardLink,
            28 => Operation::FileRemove,
            29 => Operation::FileRename,
            30 => Operation::FileOpen,
            31 => Operation::Mkdir,
            32 => Operation::CheckResume,
            33 => Operation::Exception,
            34 => Operation::AllocCachePiece,
            35 => Operation::PartfileMove,
            36 => Operation::PartfileRead,
            37 => Operation::PartfileWrite,
            38 => Operation::HostnameLookup,
            39 => Operation::Symlink,
            40 => Operation::Handshake,
            41 => Operation::SockOption,
            42 => Operation::EnumRoute,
            43 => Operation::FileSeek,
            44 => Operation::Timer,
            45 => Operation::FileMmap,
            46 => Operation::FileTruncate,
            _ => Operation::Unknown,
        }
    }

    /// libtorrent's own name for the operation.
    pub fn native_name(self) -> &'static str {
        match self {
            Operation::Unknown => "unknown",
            Operation::Bittorrent => "bittorrent",
            Operation::Iocontrol => "iocontrol",
            Operation::Getpeername => "getpeername",
            Operation::Getname => "getname",
            Operation::AllocRecvbuf => "alloc_recvbuf",
            Operation::AllocSndbuf => "alloc_sndbuf",
            Operation::FileWrite => "file_write",
            Operation::FileRead => "file_read",
            Operation::File => "file",
            Operation::SockWrite => "sock_write",
            Operation::SockRead => "sock_read",
            Operation::SockOpen => "sock_open",
            Operation::SockBind => "sock_bind",
            Operation::Available => "available",
            Operation::Encryption => "encryption",
            Operation::Connect => "connect",
            Operation::SslHandshake => "ssl_handshake",
            Operation::GetInterface => "get_interface",
            Operation::SockListen => "sock_listen",
            Operation::SockBindToDevice => "sock_bind_to_device",
            Operation::SockAccept => "sock_accept",
            Operation::ParseAddress => "parse_address",
            Operation::EnumIf => "enum_if",
            Operation::FileStat => "file_stat",
            Operation::FileCopy => "file_copy",
            Operation::FileFallocate => "file_fallocate",
            Operation::FileHardLink => "file_hard_link",
            Operation::FileRemove => "file_remove",
            Operation::FileRename => "file_rename",
            Operation::FileOpen => "file_open",
            Operation::Mkdir => "mkdir",
            Operation::CheckResume => "check_resume",
            Operation::Exception => "exception",
            Operation::AllocCachePiece => "alloc_cache_piece",
            Operation::PartfileMove => "partfile_move",
            Operation::PartfileRead => "partfile_read",
            Operation::PartfileWrite => "partfile_write",
            Operation::HostnameLookup => "hostname_lookup",
            Operation::Symlink => "symlink",
            Operation::Handshake => "handshake",
            Operation::SockOption => "sock_option",
            Operation::EnumRoute => "enum_route",
            Operation::FileSeek => "file_seek",
            Operation::Timer => "timer",
            Operation::FileMmap => "file_mmap",
            Operation::FileTruncate => "file_truncate",
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.native_name())
    }
}

/// The transport of a port mapping (jlibtorrent `PortmapTransport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortmapTransport {
    /// NAT-PMP or PCP.
    NatPmp,
    /// UPnP IGD.
    Upnp,
}

impl PortmapTransport {
    /// Maps the number in port mapping alerts.
    pub fn from_raw(v: i32) -> Option<Self> {
        match v {
            0 => Some(PortmapTransport::NatPmp),
            1 => Some(PortmapTransport::Upnp),
            _ => None,
        }
    }
}

/// Why libtorrent closed a peer connection (jlibtorrent `CloseReason`), from a `PeerDisconnected` alert's
/// `reason` field.
///
/// ```
/// use rlibtorrent::enums::CloseReason;
/// assert_eq!(CloseReason::from_raw(0), CloseReason::None);
/// assert_eq!(CloseReason::from_raw(2).native_name(), "torrent_removed");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CloseReason {
    /// `none`.
    None = 0,
    /// `duplicate_peer_id`.
    DuplicatePeerId = 1,
    /// `torrent_removed`.
    TorrentRemoved = 2,
    /// `no_memory`.
    NoMemory = 3,
    /// `port_blocked`.
    PortBlocked = 4,
    /// `blocked`.
    Blocked = 5,
    /// `upload_to_upload`.
    UploadToUpload = 6,
    /// `not_interested_upload_only`.
    NotInterestedUploadOnly = 7,
    /// `timeout`.
    Timeout = 8,
    /// `timed_out_interest`.
    TimedOutInterest = 9,
    /// `timed_out_activity`.
    TimedOutActivity = 10,
    /// `timed_out_handshake`.
    TimedOutHandshake = 11,
    /// `timed_out_request`.
    TimedOutRequest = 12,
    /// `protocol_blocked`.
    ProtocolBlocked = 13,
    /// `peer_churn`.
    PeerChurn = 14,
    /// `too_many_connections`.
    TooManyConnections = 15,
    /// `too_many_files`.
    TooManyFiles = 16,
    /// `encryption_error`.
    EncryptionError = 256,
    /// `invalid_info_hash`.
    InvalidInfoHash = 257,
    /// `self_connection`.
    SelfConnection = 258,
    /// `invalid_metadata`.
    InvalidMetadata = 259,
    /// `metadata_too_big`.
    MetadataTooBig = 260,
    /// `message_too_big`.
    MessageTooBig = 261,
    /// `invalid_message_id`.
    InvalidMessageId = 262,
    /// `invalid_message`.
    InvalidMessage = 263,
    /// `invalid_piece_message`.
    InvalidPieceMessage = 264,
    /// `invalid_have_message`.
    InvalidHaveMessage = 265,
    /// `invalid_bitfield_message`.
    InvalidBitfieldMessage = 266,
    /// `invalid_choke_message`.
    InvalidChokeMessage = 267,
    /// `invalid_unchoke_message`.
    InvalidUnchokeMessage = 268,
    /// `invalid_interested_message`.
    InvalidInterestedMessage = 269,
    /// `invalid_not_interested_message`.
    InvalidNotInterestedMessage = 270,
    /// `invalid_request_message`.
    InvalidRequestMessage = 271,
    /// `invalid_reject_message`.
    InvalidRejectMessage = 272,
    /// `invalid_allow_fast_message`.
    InvalidAllowFastMessage = 273,
    /// `invalid_extended_message`.
    InvalidExtendedMessage = 274,
    /// `invalid_cancel_message`.
    InvalidCancelMessage = 275,
    /// `invalid_dht_port_message`.
    InvalidDhtPortMessage = 276,
    /// `invalid_suggest_message`.
    InvalidSuggestMessage = 277,
    /// `invalid_have_all_message`.
    InvalidHaveAllMessage = 278,
    /// `invalid_dont_have_message`.
    InvalidDontHaveMessage = 279,
    /// `invalid_have_none_message`.
    InvalidHaveNoneMessage = 280,
    /// `invalid_pex_message`.
    InvalidPexMessage = 281,
    /// `invalid_metadata_request_message`.
    InvalidMetadataRequestMessage = 282,
    /// `invalid_metadata_message`.
    InvalidMetadataMessage = 283,
    /// `invalid_metadata_offset`.
    InvalidMetadataOffset = 284,
    /// `request_when_choked`.
    RequestWhenChoked = 285,
    /// `corrupt_pieces`.
    CorruptPieces = 286,
    /// `pex_message_too_big`.
    PexMessageTooBig = 287,
    /// `pex_too_frequent`.
    PexTooFrequent = 288,
    /// A reason this crate does not know yet.
    Unknown,
}

impl CloseReason {
    /// Maps libtorrent's number; unknown numbers give [`CloseReason::Unknown`].
    pub fn from_raw(v: i32) -> Self {
        match v {
            0 => CloseReason::None,
            1 => CloseReason::DuplicatePeerId,
            2 => CloseReason::TorrentRemoved,
            3 => CloseReason::NoMemory,
            4 => CloseReason::PortBlocked,
            5 => CloseReason::Blocked,
            6 => CloseReason::UploadToUpload,
            7 => CloseReason::NotInterestedUploadOnly,
            8 => CloseReason::Timeout,
            9 => CloseReason::TimedOutInterest,
            10 => CloseReason::TimedOutActivity,
            11 => CloseReason::TimedOutHandshake,
            12 => CloseReason::TimedOutRequest,
            13 => CloseReason::ProtocolBlocked,
            14 => CloseReason::PeerChurn,
            15 => CloseReason::TooManyConnections,
            16 => CloseReason::TooManyFiles,
            256 => CloseReason::EncryptionError,
            257 => CloseReason::InvalidInfoHash,
            258 => CloseReason::SelfConnection,
            259 => CloseReason::InvalidMetadata,
            260 => CloseReason::MetadataTooBig,
            261 => CloseReason::MessageTooBig,
            262 => CloseReason::InvalidMessageId,
            263 => CloseReason::InvalidMessage,
            264 => CloseReason::InvalidPieceMessage,
            265 => CloseReason::InvalidHaveMessage,
            266 => CloseReason::InvalidBitfieldMessage,
            267 => CloseReason::InvalidChokeMessage,
            268 => CloseReason::InvalidUnchokeMessage,
            269 => CloseReason::InvalidInterestedMessage,
            270 => CloseReason::InvalidNotInterestedMessage,
            271 => CloseReason::InvalidRequestMessage,
            272 => CloseReason::InvalidRejectMessage,
            273 => CloseReason::InvalidAllowFastMessage,
            274 => CloseReason::InvalidExtendedMessage,
            275 => CloseReason::InvalidCancelMessage,
            276 => CloseReason::InvalidDhtPortMessage,
            277 => CloseReason::InvalidSuggestMessage,
            278 => CloseReason::InvalidHaveAllMessage,
            279 => CloseReason::InvalidDontHaveMessage,
            280 => CloseReason::InvalidHaveNoneMessage,
            281 => CloseReason::InvalidPexMessage,
            282 => CloseReason::InvalidMetadataRequestMessage,
            283 => CloseReason::InvalidMetadataMessage,
            284 => CloseReason::InvalidMetadataOffset,
            285 => CloseReason::RequestWhenChoked,
            286 => CloseReason::CorruptPieces,
            287 => CloseReason::PexMessageTooBig,
            288 => CloseReason::PexTooFrequent,
            _ => CloseReason::Unknown,
        }
    }

    /// libtorrent's own name for the reason.
    pub fn native_name(self) -> &'static str {
        match self {
            CloseReason::None => "none",
            CloseReason::DuplicatePeerId => "duplicate_peer_id",
            CloseReason::TorrentRemoved => "torrent_removed",
            CloseReason::NoMemory => "no_memory",
            CloseReason::PortBlocked => "port_blocked",
            CloseReason::Blocked => "blocked",
            CloseReason::UploadToUpload => "upload_to_upload",
            CloseReason::NotInterestedUploadOnly => "not_interested_upload_only",
            CloseReason::Timeout => "timeout",
            CloseReason::TimedOutInterest => "timed_out_interest",
            CloseReason::TimedOutActivity => "timed_out_activity",
            CloseReason::TimedOutHandshake => "timed_out_handshake",
            CloseReason::TimedOutRequest => "timed_out_request",
            CloseReason::ProtocolBlocked => "protocol_blocked",
            CloseReason::PeerChurn => "peer_churn",
            CloseReason::TooManyConnections => "too_many_connections",
            CloseReason::TooManyFiles => "too_many_files",
            CloseReason::EncryptionError => "encryption_error",
            CloseReason::InvalidInfoHash => "invalid_info_hash",
            CloseReason::SelfConnection => "self_connection",
            CloseReason::InvalidMetadata => "invalid_metadata",
            CloseReason::MetadataTooBig => "metadata_too_big",
            CloseReason::MessageTooBig => "message_too_big",
            CloseReason::InvalidMessageId => "invalid_message_id",
            CloseReason::InvalidMessage => "invalid_message",
            CloseReason::InvalidPieceMessage => "invalid_piece_message",
            CloseReason::InvalidHaveMessage => "invalid_have_message",
            CloseReason::InvalidBitfieldMessage => "invalid_bitfield_message",
            CloseReason::InvalidChokeMessage => "invalid_choke_message",
            CloseReason::InvalidUnchokeMessage => "invalid_unchoke_message",
            CloseReason::InvalidInterestedMessage => "invalid_interested_message",
            CloseReason::InvalidNotInterestedMessage => "invalid_not_interested_message",
            CloseReason::InvalidRequestMessage => "invalid_request_message",
            CloseReason::InvalidRejectMessage => "invalid_reject_message",
            CloseReason::InvalidAllowFastMessage => "invalid_allow_fast_message",
            CloseReason::InvalidExtendedMessage => "invalid_extended_message",
            CloseReason::InvalidCancelMessage => "invalid_cancel_message",
            CloseReason::InvalidDhtPortMessage => "invalid_dht_port_message",
            CloseReason::InvalidSuggestMessage => "invalid_suggest_message",
            CloseReason::InvalidHaveAllMessage => "invalid_have_all_message",
            CloseReason::InvalidDontHaveMessage => "invalid_dont_have_message",
            CloseReason::InvalidHaveNoneMessage => "invalid_have_none_message",
            CloseReason::InvalidPexMessage => "invalid_pex_message",
            CloseReason::InvalidMetadataRequestMessage => "invalid_metadata_request_message",
            CloseReason::InvalidMetadataMessage => "invalid_metadata_message",
            CloseReason::InvalidMetadataOffset => "invalid_metadata_offset",
            CloseReason::RequestWhenChoked => "request_when_choked",
            CloseReason::CorruptPieces => "corrupt_pieces",
            CloseReason::PexMessageTooBig => "pex_message_too_big",
            CloseReason::PexTooFrequent => "pex_too_frequent",
            CloseReason::Unknown => "unknown",
        }
    }
}
