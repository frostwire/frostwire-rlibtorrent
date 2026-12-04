//! Tracker state of a torrent (jlibtorrent `AnnounceEntry`, `AnnounceEndpoint`, `AnnounceInfohash`).

use crate::ffi_util::borrow_string;
use rlibtorrent_sys as sys;

/// Announce state for one info hash (v1 or v2) on one tracker endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnounceInfohash {
    /// Consecutive failures.
    pub fails: u8,
    /// True while an announce is in flight.
    pub updating: bool,
    /// True when the last announce worked (`fails == 0`).
    pub is_working: bool,
    /// The tracker's last message or error text.
    pub message: String,
    /// libtorrent error code of the last failure (0 none).
    pub last_error: i32,
    /// Seeds reported by a scrape, -1 unknown.
    pub scrape_complete: i32,
    /// Leechers reported by a scrape, -1 unknown.
    pub scrape_incomplete: i32,
    /// Completed downloads reported by a scrape, -1 unknown.
    pub scrape_downloaded: i32,
    /// Seconds until the next announce, `None` when unset.
    pub next_announce: Option<i64>,
    /// Seconds until the minimum announce interval passes, `None` when unset.
    pub min_announce: Option<i64>,
}

/// One local endpoint (interface) a tracker is announced from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnounceEndpoint {
    /// The local address announced from.
    pub local_ip: String,
    /// The local port.
    pub local_port: u16,
    /// False when the endpoint is disabled.
    pub enabled: bool,
    /// State of the v1 info hash.
    pub v1: AnnounceInfohash,
    /// State of the v2 info hash.
    pub v2: AnnounceInfohash,
}

/// A tracker with its tier, source and per-endpoint announce state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnounceEntry {
    /// The announce URL.
    pub url: String,
    /// The tracker id the tracker handed out.
    pub tracker_id: String,
    /// Tier.
    pub tier: u8,
    /// Failures after which the tracker is skipped (0 never).
    pub fail_limit: u8,
    /// Bitmask of where the tracker came from (1 torrent file, 2 client, 4 magnet link, 8 tex).
    pub source: u8,
    /// True once the tracker answered an announce.
    pub verified: bool,
    /// Per local endpoint state.
    pub endpoints: Vec<AnnounceEndpoint>,
}

fn secs(v: i64) -> Option<i64> {
    (v >= 0).then_some(v)
}

fn infohash(ih: &sys::rlt_tracker_ih) -> AnnounceInfohash {
    AnnounceInfohash {
        fails: ih.fails as u8,
        updating: ih.updating != 0,
        is_working: ih.is_working != 0,
        // SAFETY: message is null or a valid string owned by the enclosing tracker info.
        message: unsafe { borrow_string(ih.message) },
        last_error: ih.last_error,
        scrape_complete: ih.scrape_complete,
        scrape_incomplete: ih.scrape_incomplete,
        scrape_downloaded: ih.scrape_downloaded,
        next_announce: secs(ih.next_announce),
        min_announce: secs(ih.min_announce),
    }
}

impl AnnounceEntry {
    /// Copies a native tracker info (strings are cloned; the native one is not freed here).
    ///
    /// # Safety
    /// `t` must be initialised by the shim with valid strings and `endpoints` pointing to `n_endpoints` entries.
    pub(crate) unsafe fn from_raw(t: &sys::rlt_tracker_info) -> Self {
        let endpoints = if t.endpoints.is_null() {
            Vec::new()
        } else {
            // SAFETY: endpoints points to n_endpoints initialised entries.
            unsafe { std::slice::from_raw_parts(t.endpoints, t.n_endpoints) }
                .iter()
                .map(|e| AnnounceEndpoint {
                    // SAFETY: local_ip is null or a valid string owned by the tracker info.
                    local_ip: unsafe { borrow_string(e.local_ip) },
                    local_port: e.local_port as u16,
                    enabled: e.enabled != 0,
                    v1: infohash(&e.ih[0]),
                    v2: infohash(&e.ih[1]),
                })
                .collect()
        };
        AnnounceEntry {
            // SAFETY: url and tracker_id are null or valid strings owned by the tracker info.
            url: unsafe { borrow_string(t.url) },
            tracker_id: unsafe { borrow_string(t.tracker_id) },
            tier: t.tier as u8,
            fail_limit: t.fail_limit as u8,
            source: t.source as u8,
            verified: t.verified != 0,
            endpoints,
        }
    }
}
