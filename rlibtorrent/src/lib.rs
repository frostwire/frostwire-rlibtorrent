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
//!
//! Support FrostWire: <https://www.frostwire.com/give>.

pub mod add_torrent_params;
pub mod alert;
pub mod create_torrent;
pub mod ed25519;
pub mod entry;
pub mod error;
mod ffi_util;
pub mod flags;
pub mod hash;
pub mod info_hash;
pub mod manager;
pub mod session;
pub mod settings;
pub mod stats;
pub mod torrent_handle;
pub mod torrent_info;
pub mod torrent_status;

pub use add_torrent_params::AddTorrentParams;
pub use alert::{Alert, AlertField, AlertKind, FieldValue, PeerEndpoint, PeerInfo};
pub use create_torrent::CreateTorrent;
pub use entry::Entry;
pub use error::{Error, Result};
pub use flags::{
    AlertCategory, CreateFlags, PauseFlags, RemoveFlags, ResumeDataFlags, SaveStateFlags,
    StatusFlags, TorrentFlags,
};
pub use hash::{Sha1Hash, Sha256Hash};
pub use info_hash::InfoHash;
pub use manager::{AlertListener, SessionManager, SessionStats};
pub use session::{
    PortmapProtocol, Session, DHT_ANNOUNCE_IMPLIED_PORT, DHT_ANNOUNCE_SEED,
    DHT_ANNOUNCE_SSL_TORRENT,
};
pub use settings::SettingsPack;
pub use torrent_handle::TorrentHandle;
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
