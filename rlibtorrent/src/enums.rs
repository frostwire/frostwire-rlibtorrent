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
