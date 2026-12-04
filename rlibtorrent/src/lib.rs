//! # rlibtorrent
//!
//! jlibtorrent for Rust: the [libtorrent](https://libtorrent.org) BitTorrent engine (sessions, torrents,
//! alerts, DHT, I2P) as a safe Rust API, built from a pinned libtorrent revision through a small C ABI shim.
//! The Java library `jlibtorrent` is the specification; `docs/PARITY.md` tracks every public type and method.
//!
//! ```no_run
//! use rlibtorrent::{AddTorrentParams, Session, SettingsPack};
//!
//! let session = Session::new(&SettingsPack::new())?;
//! let mut params = AddTorrentParams::from_file("example.torrent")?;
//! params.set_save_path("/tmp/downloads")?;
//! let handle = session.add_torrent(&params)?;
//! println!("{:.1}%", handle.status()?.progress * 100.0);
//! # Ok::<(), rlibtorrent::Error>(())
//! ```
//! ## Documentation from libtorrent
//!
//! Much of this documentation is adapted from libtorrent's own documentation (BSD-3-Clause, Copyright (c)
//! Arvid Norberg). Each such passage sits below a hidden `libtorrent:SYMBOL` marker and is written by
//! `tools/lt_rust_docs.py` from `docs/lt-docs.json`, which jlibtorrent's `tools/lt_docs.py` exports from libtorrent's
//! headers. Names in `snake_case` (such as `settings_pack::max_queued_disk_bytes`) are libtorrent's C++ names.
//!
//! Support FrostWire: <https://www.frostwire.com/give>.

pub mod add_torrent_params;
pub mod alert;
pub mod announce;
pub mod create_torrent;
pub mod ed25519;
pub mod entry;
pub mod enums;
pub mod error;
mod ffi_util;
pub mod files;
pub mod flags;
pub mod hash;
pub mod info_hash;
pub mod manager;
pub mod series;
pub mod session;
pub mod settings;
pub mod stats;
pub mod torrent_handle;
pub mod torrent_info;
pub mod torrent_status;

pub use add_torrent_params::AddTorrentParams;
pub use alert::{
    Alert, AlertField, AlertKind, DhtLookup, DhtNode, DhtRoutingBucket, FieldValue, PeerEndpoint,
    PeerInfo,
};
pub use announce::{AnnounceEndpoint, AnnounceEntry, AnnounceInfohash};
pub use create_torrent::CreateTorrent;
pub use entry::Entry;
pub use error::{Error, Result};
pub use flags::{
    AlertCategory, CreateFlags, PauseFlags, PickerFlags, RemoveFlags, ResumeDataFlags,
    SaveStateFlags, StatusFlags, TorrentFlags,
};
pub use hash::{Sha1Hash, Sha256Hash};
pub use info_hash::InfoHash;
pub use manager::{AlertListener, SessionManager, SessionStats};
pub use session::{
    DiskIo, PeerClassInfo, PeerClassSocket, PortmapProtocol, Session, DHT_ANNOUNCE_IMPLIED_PORT,
    DHT_ANNOUNCE_SEED, DHT_ANNOUNCE_SSL_TORRENT,
};
pub use settings::SettingsPack;
pub use torrent_handle::{TorrentHandle, REANNOUNCE_HIGH_PRIORITY, REANNOUNCE_IGNORE_MIN_INTERVAL};
pub use torrent_info::{FileEntry, TorrentInfo, Tracker};
pub use torrent_status::{TorrentState, TorrentStatus};

/// The libtorrent version this build is linked against, e.g. `"2.1.2.0"`.
///
/// ```
/// assert!(rlibtorrent::libtorrent_version().starts_with("2.1"));
/// ```
pub fn libtorrent_version() -> String {
    // SAFETY: rlt_libtorrent_version returns a static NUL-terminated string.
    unsafe { ffi_util::borrow_string(rlibtorrent_sys::rlt_libtorrent_version()) }
}

/// True when this build includes WebTorrent support (the `webtorrent` cargo feature).
///
/// ```
/// let _ = rlibtorrent::has_webtorrent_support();
/// ```
pub fn has_webtorrent_support() -> bool {
    cfg!(feature = "webtorrent")
}

/// libtorrent's numeric version (`LIBTORRENT_VERSION_NUM`).
///
/// ```
/// assert!(rlibtorrent::libtorrent_version_num() >= 20100);
/// ```
pub fn libtorrent_version_num() -> i32 {
    // SAFETY: plain integer query.
    unsafe { rlibtorrent_sys::rlt_libtorrent_version_num() }
}

/// The git revision of the libtorrent sources this build was made from.
///
/// ```
/// assert_eq!(rlibtorrent::libtorrent_revision().len(), 40);
/// ```
pub fn libtorrent_revision() -> String {
    // SAFETY: returns a static NUL-terminated string.
    unsafe { ffi_util::borrow_string(rlibtorrent_sys::rlt_libtorrent_revision()) }
}

/// The Boost version libtorrent was compiled against, e.g. `"1_92"`.
///
/// ```
/// assert!(!rlibtorrent::boost_version().is_empty());
/// ```
pub fn boost_version() -> String {
    // SAFETY: returns a static NUL-terminated string.
    unsafe { ffi_util::borrow_string(rlibtorrent_sys::rlt_boost_version()) }
}

/// The OpenSSL version libtorrent was compiled against.
///
/// ```
/// assert!(rlibtorrent::openssl_version().contains("SSL") || rlibtorrent::openssl_version() == "unknown");
/// ```
pub fn openssl_version() -> String {
    // SAFETY: returns a static NUL-terminated string.
    unsafe { ffi_util::borrow_string(rlibtorrent_sys::rlt_openssl_version()) }
}

/// Boost's numeric version (`BOOST_VERSION`, e.g. 109200).
///
/// ```
/// assert!(rlibtorrent::boost_version_num() > 100_000);
/// ```
pub fn boost_version_num() -> i32 {
    // SAFETY: plain integer query.
    unsafe { rlibtorrent_sys::rlt_boost_version_num() }
}

/// OpenSSL's numeric version (`OPENSSL_VERSION_NUMBER`), 0 when unknown.
///
/// ```
/// let _ = rlibtorrent::openssl_version_num();
/// ```
pub fn openssl_version_num() -> i64 {
    // SAFETY: plain integer query.
    unsafe { rlibtorrent_sys::rlt_openssl_version_num() }
}
