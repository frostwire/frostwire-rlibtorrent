//! Building `.torrent` files (jlibtorrent `CreateTorrent`).

use crate::error::{Error, Result};
use crate::ffi_util::{cstring, lt_error, take_bytes};
use rlibtorrent_sys as sys;
use std::path::Path;

/// Builder for a `.torrent` of a file or a directory.
///
/// Hashing the content happens in [`CreateTorrent::build`], which returns the bencoded file.
///
/// ```
/// use rlibtorrent::{CreateTorrent, TorrentInfo};
///
/// let dir = std::env::temp_dir().join("rlibtorrent-doc-create");
/// std::fs::create_dir_all(&dir)?;
/// std::fs::write(dir.join("a.bin"), vec![7u8; 100_000])?;
/// let bytes = CreateTorrent::new()
///     .piece_size(32 * 1024)
///     .tracker("http://tracker.invalid/announce")
///     .comment("hello")
///     .build(&dir)?;
/// let info = TorrentInfo::from_bytes(&bytes)?;
/// assert_eq!(info.comment(), "hello");
/// assert_eq!(info.trackers().len(), 1);
/// # Ok::<(), rlibtorrent::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct CreateTorrent {
    piece_size: i32,
    flags: u32,
    trackers: Vec<String>,
    web_seeds: Vec<String>,
    comment: Option<String>,
    creator: Option<String>,
    private: bool,
}

impl CreateTorrent {
    /// A builder with libtorrent's defaults (piece size chosen from the content size, v1 + v2 hybrid).
    pub fn new() -> Self {
        Self::default()
    }

    /// Piece size in bytes (a power of two, at least 16 KiB); 0 lets libtorrent choose.
    pub fn piece_size(mut self, bytes: i32) -> Self {
        self.piece_size = bytes;
        self
    }

    /// Raw libtorrent `create_flags_t` bits.
    pub fn flags(mut self, flags: u32) -> Self {
        self.flags = flags;
        self
    }

    /// Adds a tracker; each call starts a new tier.
    pub fn tracker(mut self, url: &str) -> Self {
        self.trackers.push(url.to_string());
        self
    }

    /// Adds a web seed (BEP 19).
    pub fn web_seed(mut self, url: &str) -> Self {
        self.web_seeds.push(url.to_string());
        self
    }

    /// Sets the comment.
    pub fn comment(mut self, comment: &str) -> Self {
        self.comment = Some(comment.to_string());
        self
    }

    /// Sets the `created by` field.
    pub fn creator(mut self, creator: &str) -> Self {
        self.creator = Some(creator.to_string());
        self
    }

    /// Marks the torrent private (no DHT, PEX or LSD).
    pub fn private(mut self, private: bool) -> Self {
        self.private = private;
        self
    }

    /// Hashes the file or directory at `path` and returns the bencoded `.torrent`.
    pub fn build(&self, path: impl AsRef<Path>) -> Result<Vec<u8>> {
        let p = cstring(&path.as_ref().to_string_lossy())?;
        let trackers: Vec<_> = self
            .trackers
            .iter()
            .map(|t| cstring(t))
            .collect::<Result<_>>()?;
        let seeds: Vec<_> = self
            .web_seeds
            .iter()
            .map(|t| cstring(t))
            .collect::<Result<_>>()?;
        let tp: Vec<_> = trackers.iter().map(|c| c.as_ptr()).collect();
        let sp: Vec<_> = seeds.iter().map(|c| c.as_ptr()).collect();
        let comment = self.comment.as_deref().map(cstring).transpose()?;
        let creator = self.creator.as_deref().map(cstring).transpose()?;
        // SAFETY: every pointer is valid for the call (the C strings and the pointer vectors outlive it);
        // the shim copies what it keeps.
        let bytes = take_bytes(unsafe {
            sys::rlt_create_torrent(
                p.as_ptr(),
                self.piece_size,
                self.flags,
                tp.as_ptr(),
                tp.len(),
                sp.as_ptr(),
                sp.len(),
                comment.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                creator.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                i32::from(self.private),
            )
        });
        if bytes.is_empty() {
            return Err(match lt_error() {
                Error::Libtorrent(m) if m.is_empty() => {
                    Error::Libtorrent("torrent creation failed".into())
                }
                e => e,
            });
        }
        Ok(bytes)
    }
}
