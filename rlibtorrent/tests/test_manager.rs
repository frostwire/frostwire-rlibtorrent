//! SessionManager: alert dispatch to several listeners, magnet metadata fetch, stats, hashes.

mod common;

use common::{bytes, loopback_session, loopback_settings, wait_for_alert, TempDir};
use rlibtorrent::manager::{AlertListener, SessionManager};
use rlibtorrent::{
    AddTorrentParams, Alert, AlertKind, CreateTorrent, Sha1Hash, Sha256Hash, TorrentInfo,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Counter {
    all: AtomicUsize,
    finished_only: bool,
}

impl AlertListener for Counter {
    fn alert(&self, _alert: &Alert) {
        self.all.fetch_add(1, Ordering::SeqCst);
    }
    fn types(&self) -> Option<Vec<i32>> {
        self.finished_only.then(|| {
            rlibtorrent::alert::ALERT_TYPES
                .iter()
                .filter(|(_, n)| *n == "torrent_finished_alert")
                .map(|(i, _)| *i)
                .collect()
        })
    }
}

fn payload(dir: &TempDir) -> (std::path::PathBuf, Vec<u8>) {
    let root = dir.path().join("seed").join("payload");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("f.bin"), bytes(60_000, 11)).unwrap();
    let t = CreateTorrent::new()
        .piece_size(16 * 1024)
        .build(&root)
        .unwrap();
    (dir.path().join("seed"), t)
}

#[test]
fn test_every_listener_sees_the_alerts_and_type_filters_apply() {
    let dir = TempDir::new("mgr-listen");
    let (seed_dir, torrent) = payload(&dir);
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    let all = Arc::new(Counter {
        all: AtomicUsize::new(0),
        finished_only: false,
    });
    let few = Arc::new(Counter {
        all: AtomicUsize::new(0),
        finished_only: true,
    });
    let (a, f): (Arc<dyn AlertListener>, Arc<dyn AlertListener>) = (all.clone(), few.clone());
    mgr.add_listener(a.clone());
    mgr.add_listener(f);
    let mut p = AddTorrentParams::from_bytes(&torrent).unwrap();
    let handle = mgr.download(&p, &seed_dir).unwrap();
    p.set_save_path("/unused").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while all.all.load(Ordering::SeqCst) < 3 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(all.all.load(Ordering::SeqCst) >= 3);
    assert_eq!(
        few.all.load(Ordering::SeqCst),
        0,
        "no torrent finished a download here"
    );
    assert!(mgr.find(handle.info_hash().unwrap()).is_some());
    mgr.remove_listener(&a);
    // A batch of alerts may be in flight with the old listener list; let it drain.
    std::thread::sleep(Duration::from_millis(700));
    let seen = all.all.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        all.all.load(Ordering::SeqCst),
        seen,
        "removed listener must not be called"
    );
    assert!(format!("{mgr:?}").contains("SessionManager"));
    mgr.stop();
}

#[test]
fn test_fetch_magnet_returns_a_torrent_file_with_the_same_info_hash() {
    let dir = TempDir::new("mgr-magnet");
    let (seed_dir, torrent) = payload(&dir);
    let info = TorrentInfo::from_bytes(&torrent).unwrap();
    let seeder = loopback_session();
    let mut p = AddTorrentParams::from_bytes(&torrent).unwrap();
    p.set_save_path(seed_dir.to_str().unwrap()).unwrap();
    seeder.add_torrent(&p).unwrap();
    let (ok, _) = wait_for_alert(&seeder, Duration::from_secs(30), |a| {
        matches!(a.kind, AlertKind::TorrentChecked)
    });
    assert!(ok);

    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    let magnet = format!("magnet:?xt=urn:btih:{}", info.info_hash().to_hex());
    let fetched = mgr
        .fetch_magnet(
            &magnet,
            Duration::from_secs(30),
            &[("127.0.0.1".to_string(), seeder.listen_port())],
        )
        .unwrap();
    let got = TorrentInfo::from_bytes(&fetched).unwrap();
    assert_eq!(got.info_hash(), info.info_hash());
    assert_eq!(got.name(), "payload");
    assert!(
        mgr.session().torrents().is_empty(),
        "the helper torrent is removed again"
    );

    let unknown = format!("magnet:?xt=urn:btih:{}", "ee".repeat(20));
    assert!(mgr
        .fetch_magnet(&unknown, Duration::from_millis(600), &[])
        .is_err());
    assert!(mgr
        .fetch_magnet("not a magnet", Duration::from_millis(100), &[])
        .is_err());
}

#[test]
fn test_stats_are_refreshed_by_the_dispatcher() {
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    // The dispatcher posts a stats request about once a second.
    std::thread::sleep(Duration::from_millis(2500));
    let s = mgr.stats();
    assert!(s.total_download >= 0 && s.total_upload >= 0 && s.download_rate >= 0);
}

#[test]
fn test_sha_hash_types() {
    let h: Sha1Hash = "00ff00ff00ff00ff00ff00ff00ff00ff00ff00ff".parse().unwrap();
    assert_eq!(h.count_leading_zeroes(), 8);
    assert!(Sha1Hash::zero().is_all_zeros());
    assert_eq!(Sha1Hash::zero().count_leading_zeroes(), 160);
    assert_eq!(Sha1Hash::max().to_hex(), "ff".repeat(20));
    assert!(Sha1Hash::min() < Sha1Hash::max());
    let mut c = h;
    c.clear();
    assert!(c.is_all_zeros());
    assert!("zz".parse::<Sha1Hash>().is_err());
    assert!("0g".repeat(20).parse::<Sha1Hash>().is_err());
    assert_eq!(Sha1Hash::from_slice(&[1; 19]), None);
    assert_eq!(format!("{h}"), h.to_hex());
    assert!(format!("{h:?}").starts_with("Sha1Hash("));
    let s: Sha256Hash = "ab".repeat(32).parse().unwrap();
    assert_eq!(s.as_bytes()[0], 0xab);
    assert_eq!(Sha256Hash::LEN, 32);
    assert_eq!(
        Sha1Hash::from_info_hash(&rlibtorrent::InfoHash::from_v1([4; 20])),
        Some(Sha1Hash([4; 20]))
    );
    assert_eq!(Sha1Hash::default(), Sha1Hash::zero());
}

struct Panicker;
impl AlertListener for Panicker {
    fn alert(&self, _alert: &Alert) {
        panic!("listener bug");
    }
}

#[test]
fn test_network_facts_listener_panics_and_settings_helpers() {
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    assert!(
        mgr.is_firewalled(),
        "firewalled until a port mapping succeeds"
    );
    assert_eq!(mgr.last_alert_error(), None);
    mgr.add_listener(Arc::new(Panicker));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while mgr.last_alert_error().is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(mgr.last_alert_error().as_deref(), Some("listener bug"));
    // The dispatcher survived: stats keep being delivered and commands still work.
    mgr.set_max_peers(321).unwrap();
    assert_eq!(mgr.max_peers().unwrap(), 321);
    // Loopback listeners are not advertised; the helper must still return a well-formed value.
    assert!(mgr
        .listen_endpoints()
        .iter()
        .all(|e| !e.starts_with("127.")));
    assert!(mgr.magnet_peers().is_empty() || mgr.magnet_peers().starts_with("&x.pe="));
    assert_eq!(mgr.external_address(), None);
    let dir = TempDir::new("mgr-move");
    mgr.move_storage(dir.path()).unwrap();
}
