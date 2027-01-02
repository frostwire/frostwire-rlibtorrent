//! SessionManager: alert dispatch to several listeners, magnet metadata fetch, stats, hashes.

mod common;

use common::{bytes, loopback_session, loopback_settings, wait_for_alert, TempDir};
use rlibtorrent::manager::{AlertListener, SessionManager};
use rlibtorrent::{
    AddTorrentParams, Alert, AlertKind, CreateTorrent, Sha1Hash, Sha256Hash, TorrentFlags,
    TorrentInfo,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// An IPv6 loopback listener must never be advertised to peers.
#[test]
fn ipv6_loopback_is_not_advertised() {
    use std::sync::mpsc;

    struct Listening {
        ready: mpsc::Sender<()>,
        listening: mpsc::Sender<()>,
    }
    impl AlertListener for Listening {
        fn alert(&self, alert: &Alert) {
            let signal = match &alert.kind {
                AlertKind::SessionStats { .. } => &self.ready,
                AlertKind::ListenSucceeded { address, .. } if address == "::1" => &self.listening,
                _ => return,
            };
            let _ = signal.send(());
        }
    }

    let mut settings = loopback_settings();
    let mgr = SessionManager::start(&settings).unwrap();
    let (ready, registered) = mpsc::channel();
    let (listening, rx) = mpsc::channel();
    mgr.add_listener(Arc::new(Listening { ready, listening }));
    // Wait for a batch whose listener snapshot includes us before rebinding.
    registered
        .recv_timeout(Duration::from_secs(30))
        .expect("dispatcher delivered session stats");
    settings
        .set_str(rlibtorrent::settings::strings::LISTEN_INTERFACES, "[::1]:0")
        .unwrap();
    mgr.session().apply_settings(&settings).unwrap();
    rx.recv_timeout(Duration::from_secs(30))
        .expect("listen on ::1");

    let endpoints = mgr.listen_endpoints();
    assert!(endpoints.is_empty(), "{endpoints:?}");
    assert!(!mgr.magnet_peers().contains("::1"));
}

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

/// One add-torrent alert must reach all remaining registrations without recursion.
#[test]
fn test_two_hundred_thousand_listeners() {
    const N: usize = 200_000;
    struct Recording {
        index: usize,
        count: Arc<AtomicUsize>,
        delivered: std::sync::mpsc::Sender<usize>,
    }
    impl AlertListener for Recording {
        fn alert(&self, alert: &Alert) {
            if !matches!(alert.kind, AlertKind::AddTorrent { .. }) {
                return;
            }
            let n = self.count.fetch_add(1, Ordering::Relaxed) + 1;
            if self.index == N - 1 {
                let _ = self.delivered.send(n);
            }
        }
    }

    let manager = SessionManager::start(&loopback_settings()).unwrap();
    let (delivered, received) = std::sync::mpsc::channel();
    let count = Arc::new(AtomicUsize::new(0));
    let listener = |index| -> Arc<dyn AlertListener> {
        Arc::new(Recording {
            index,
            count: Arc::clone(&count),
            delivered: delivered.clone(),
        })
    };
    let first = listener(0);
    manager.add_listener(Arc::clone(&first));
    for index in 1..N {
        manager.add_listener(listener(index));
    }
    manager.remove_listener(&first);
    let dir = TempDir::new("many-listeners");
    let (seed_dir, torrent) = payload(&dir);
    let params = AddTorrentParams::from_bytes(&torrent).unwrap();
    manager.download(&params, &seed_dir).unwrap();
    assert_eq!(
        received.recv_timeout(Duration::from_secs(10)).unwrap(),
        N - 1
    );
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

fn magnet_seeder(dir: &TempDir) -> (rlibtorrent::Session, TorrentInfo, String) {
    let (seed_dir, torrent) = payload(dir);
    let info = TorrentInfo::from_bytes(&torrent).unwrap();
    let seeder = loopback_session();
    let mut p = AddTorrentParams::from_bytes(&torrent).unwrap();
    p.set_save_path(seed_dir.to_str().unwrap()).unwrap();
    seeder.add_torrent(&p).unwrap();
    let (ok, _) = wait_for_alert(&seeder, Duration::from_secs(30), |a| {
        matches!(a.kind, AlertKind::TorrentChecked)
    });
    assert!(ok);

    let magnet = format!("magnet:?xt=urn:btih:{}", info.info_hash().to_hex());
    (seeder, info, magnet)
}

fn fetch_until_timeout(mgr: &SessionManager, magnet: &str) {
    let error = mgr
        .fetch_magnet(magnet, Duration::from_secs(3), &[])
        .unwrap_err();
    assert!(error.to_string().contains("timed out"), "{error}");
}

fn wait_for_fetch(mgr: &SessionManager, params: &AddTorrentParams) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while mgr.find(params.info_hash()).is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "temporary torrent missing"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A timed-out fetch leaves every pre-existing magnet folder untouched.
#[test]
fn fetch_magnet_preserves_existing_folders() {
    use std::hash::{BuildHasher, RandomState};

    // Change the temporary root only for this test, without affecting parallel tests.
    const ROOT: &str = "RLT_MAGNET_TEST_ROOT";
    let Some(root) = std::env::var_os(ROOT) else {
        let nonce = RandomState::new().hash_one(());
        let root = TempDir::new(&format!("magnet-{nonce:016x}"));
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "fetch_magnet_preserves_existing_folders"])
            .env(ROOT, root.path())
            .env("TMPDIR", root.path())
            .env("TMP", root.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    assert_eq!(std::env::temp_dir(), std::path::PathBuf::from(root));

    let mut markers = Vec::new();
    for seq in 0..64 {
        let dir =
            std::env::temp_dir().join(format!("rlibtorrent-magnet-{}-{seq}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let marker = dir.join("marker");
        std::fs::write(&marker, "keep").unwrap();
        markers.push(marker);
    }

    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    fetch_until_timeout(&mgr, &format!("magnet:?xt=urn:btih:{}", "ee".repeat(20)));
    for marker in markers {
        assert!(marker.is_file(), "fetch deleted an existing marker");
    }
}

/// A download started during a fetch keeps its folder and can request pieces.
#[test]
fn download_survives_magnet_fetch() {
    let dir = TempDir::new("mgr-download");
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    let magnet = format!("magnet:?xt=urn:btih:{}", "ee".repeat(20));
    let params = AddTorrentParams::from_magnet(&magnet).unwrap();
    std::thread::scope(|scope| {
        let fetch = scope.spawn(|| fetch_until_timeout(&mgr, &magnet));
        wait_for_fetch(&mgr, &params);
        let download = mgr.download(&params, dir.path()).unwrap();
        fetch.join().unwrap();
        let handle = mgr
            .find(params.info_hash())
            .expect("fetch removed the download");
        assert_eq!(handle, download);
        assert_eq!(
            handle.status().unwrap().save_path,
            dir.path().to_string_lossy()
        );
        assert!(!handle.flags().unwrap().contains(TorrentFlags::UPLOAD_MODE));
    });
}

/// The last fetch can still receive metadata after the first times out.
#[test]
fn overlapping_magnet_fetches_share_the_temporary_torrent() {
    let dir = TempDir::new("mgr-shared");
    let (seeder, info, magnet) = magnet_seeder(&dir);
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
    let params = AddTorrentParams::from_magnet(&magnet).unwrap();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| fetch_until_timeout(&mgr, &magnet));
        wait_for_fetch(&mgr, &params);
        let second = scope.spawn(|| mgr.fetch_magnet(&magnet, Duration::from_secs(30), &[]));
        first.join().unwrap();
        let handle = mgr
            .find(params.info_hash())
            .expect("first fetch removed the shared torrent");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = handle.status().unwrap().save_path;
            let permissions = std::fs::metadata(dir).unwrap().permissions();
            assert_eq!(permissions.mode() & 0o777, 0o700);
        }
        handle
            .connect_peer("127.0.0.1", seeder.listen_port(), 0, 0)
            .unwrap();
        let fetched = second.join().unwrap().unwrap();
        assert_eq!(
            TorrentInfo::from_bytes(&fetched).unwrap().info_hash(),
            info.info_hash()
        );
        assert!(mgr.session().torrents().is_empty());
    });
}

#[test]
fn test_fetch_magnet_returns_a_torrent_file_with_the_same_info_hash() {
    let dir = TempDir::new("mgr-magnet");
    let (seeder, info, magnet) = magnet_seeder(&dir);
    let mgr = SessionManager::start(&loopback_settings()).unwrap();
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
fn test_sha256_basics_extremes_and_wrong_length() {
    let hex = "00112233445566778899aabbccddeeff".repeat(2);
    let hash = hex.parse::<Sha256Hash>().unwrap();
    assert_eq!(hash.count_leading_zeroes(), 11);
    assert_eq!(hash.to_hex(), hex);
    assert_eq!(hash.to_string(), hex);
    assert_eq!(Sha256Hash::from_slice(hash.as_bytes()), Some(hash));
    let mut cleared = hash;
    cleared.clear();
    assert_eq!(cleared, Sha256Hash::min());
    assert!(cleared.is_all_zeros());
    assert_eq!(cleared.count_leading_zeroes(), 256);
    assert!(cleared < hash && hash < Sha256Hash::max());
    assert_eq!(Sha256Hash::max().to_hex(), "ff".repeat(32));
    for n in [31, 33] {
        assert_eq!(Sha256Hash::from_slice(&vec![1; n]), None);
        assert!("11".repeat(n).parse::<Sha256Hash>().is_err());
    }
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

fn dht_manager() -> SessionManager {
    use rlibtorrent::settings;
    let mut p = loopback_settings();
    p.set_bool(settings::bools::ENABLE_DHT, true).unwrap();
    p.set_str(settings::strings::DHT_BOOTSTRAP_NODES, "")
        .unwrap();
    for b in [
        settings::bools::DHT_RESTRICT_ROUTING_IPS,
        settings::bools::DHT_RESTRICT_SEARCH_IPS,
        settings::bools::DHT_IGNORE_DARK_INTERNET,
    ] {
        p.set_bool(b, false).unwrap();
    }
    SessionManager::start(&p).unwrap()
}

fn dht_pair() -> (SessionManager, SessionManager) {
    let (a, b) = (dht_manager(), dht_manager());
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while (a.session().listen_port() == 0 || b.session().listen_port() == 0)
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    a.session()
        .add_dht_node("127.0.0.1", b.session().listen_port())
        .unwrap();
    b.session()
        .add_dht_node("127.0.0.1", a.session().listen_port())
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    (a, b)
}

/// The blocking DHT helpers (jlibtorrent `dhtGetItem`): an immutable item put by one node is returned to
/// the other, and an unknown target is a clean `None`.
#[test]
fn test_manager_gets_immutable_items_and_missing_ones_are_none() {
    let (a, _b) = dht_pair();
    let value = rlibtorrent::Entry::string("blocking get");
    let (target, stored) = a.dht_put_item(&value, Duration::from_secs(20)).unwrap();
    assert!(stored >= 1);
    // With two nodes the item lives on the other one, so the putter asks the network for it.
    let got = a.dht_get_item(&target, Duration::from_secs(20)).unwrap();
    assert_eq!(got, Some(value));
    let missing = a
        .dht_get_item(&Sha1Hash([0x42; 20]), Duration::from_secs(20))
        .unwrap();
    assert_eq!(missing, None);
}

/// A mutable item comes back with its sequence number and signature, a wrong salt finds nothing, and a
/// newer sequence replaces the value.
#[test]
fn test_manager_gets_mutable_items_by_key_and_salt() {
    use rlibtorrent::ed25519::{create_keypair, create_seed};
    use rlibtorrent::Entry;
    let (a, _b) = dht_pair();
    let (public, secret) = create_keypair(&create_seed());
    let stored = a
        .dht_put_mutable_item(
            &public,
            &secret,
            b"s",
            1,
            &Entry::string("one"),
            Duration::from_secs(20),
        )
        .unwrap();
    assert!(stored >= 1);
    let first = a
        .dht_get_mutable_item(&public, b"s", Duration::from_secs(20))
        .unwrap()
        .expect("the item");
    assert_eq!((first.item, first.seq), (Entry::string("one"), 1));
    assert_eq!(first.signature.len(), 128);
    a.dht_put_mutable_item(
        &public,
        &secret,
        b"s",
        2,
        &Entry::string("two"),
        Duration::from_secs(20),
    )
    .unwrap();
    let second = a
        .dht_get_mutable_item(&public, b"s", Duration::from_secs(20))
        .unwrap()
        .expect("the newer item");
    assert_eq!((second.item, second.seq), (Entry::string("two"), 2));
    let other_salt = a
        .dht_get_mutable_item(&public, b"other", Duration::from_secs(20))
        .unwrap();
    assert!(other_salt.is_none());
}

/// Peers announced to the DHT are returned by a blocking `dht_get_peers`.
#[test]
fn test_manager_gets_peers_announced_to_the_dht() {
    let (a, _b) = dht_pair();
    let hash = Sha1Hash([0x77; 20]);
    a.session().dht_announce(&hash.0, 4242, 0).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let peers = a.dht_get_peers(&hash, Duration::from_secs(20)).unwrap();
    assert!(
        peers.iter().any(|(_, port)| *port == 4242),
        "peers: {peers:?}"
    );
}

/// With the DHT off nothing answers: the helper reports the timeout instead of hanging.
#[test]
fn test_manager_dht_lookup_times_out_without_a_dht() {
    let m = SessionManager::start(&loopback_settings()).unwrap();
    let r = m.dht_get_item(&Sha1Hash([1; 20]), Duration::from_millis(500));
    assert!(r.is_err());
    let put = m.dht_put_item(&rlibtorrent::Entry::string("x"), Duration::from_millis(500));
    assert!(put.is_err());
    assert!(m
        .dht_get_peers(&Sha1Hash([1; 20]), Duration::from_millis(500))
        .is_err());
}

/// The alerts loop reports itself alive, survives a panic inside an iteration (recording the count and
/// message), keeps delivering subsequent alerts, and `restart_alerts_loop` is a no-op while alive.
#[test]
fn test_alerts_loop_survives_iteration_failure_and_reports_health() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct PanicTypesOnce {
        tripped: AtomicBool,
    }
    impl AlertListener for PanicTypesOnce {
        fn alert(&self, _alert: &Alert) {}
        fn types(&self) -> Option<Vec<i32>> {
            if !self.tripped.swap(true, Ordering::SeqCst) {
                panic!("simulated alerts-loop iteration failure");
            }
            None
        }
    }

    struct Counter(AtomicUsize);
    impl AlertListener for Counter {
        fn alert(&self, _alert: &Alert) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let m = SessionManager::start(&loopback_settings()).unwrap();
    assert!(m.is_alerts_loop_alive());
    assert_eq!(m.alerts_loop_failures(), 0);
    assert!(m.last_alerts_loop_failure().is_none());
    assert!(!m.restart_alerts_loop().unwrap());

    let bad = Arc::new(PanicTypesOnce {
        tripped: AtomicBool::new(false),
    });
    let counter = Arc::new(Counter(AtomicUsize::new(0)));
    m.add_listener(bad.clone());
    m.add_listener(counter.clone());

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while m.alerts_loop_failures() == 0 && std::time::Instant::now() < deadline {
        let _ = m.session().post_session_stats();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(m.alerts_loop_failures() >= 1);
    assert!(m
        .last_alerts_loop_failure()
        .as_deref()
        .is_some_and(|s| s.contains("simulated alerts-loop iteration failure")));
    assert!(m.is_alerts_loop_alive());

    let before = counter.0.load(Ordering::SeqCst);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while counter.0.load(Ordering::SeqCst) == before && std::time::Instant::now() < deadline {
        let _ = m.session().post_session_stats();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(counter.0.load(Ordering::SeqCst) > before);
}
