//! Peer classes: bandwidth groups with shared limits, attached by address range or connection kind.

mod common;

use common::{bytes, loopback_session, wait_for_alert, TempDir};
use rlibtorrent::{
    settings, stats, AddTorrentParams, AlertKind, CreateFlags, CreateTorrent, PeerClassInfo,
    PeerClassSocket, Session,
};
use std::time::{Duration, Instant};

#[test]
fn test_peer_class_settings_round_trip() {
    let s = loopback_session();
    let id = s.create_peer_class("slow lane").unwrap();
    let mut info = s.peer_class(id).unwrap();
    assert_eq!(info.label, "slow lane");
    info.upload_limit = 12_345;
    info.download_limit = 23_456;
    info.upload_priority = 5;
    info.connection_limit_factor = 150;
    info.ignore_unchoke_slots = true;
    s.set_peer_class(id, &info).unwrap();
    let back: PeerClassInfo = s.peer_class(id).unwrap();
    assert_eq!(back, info);
    s.peer_class_type_add(PeerClassSocket::Utp, id).unwrap();
    s.peer_class_type_remove(PeerClassSocket::Utp, id).unwrap();
    s.peer_class_filter_add("10.0.0.0", "10.255.255.255", 1 << id)
        .unwrap();
    assert!(s.peer_class_filter_add("nonsense", "10.0.0.1", 1).is_err());
    s.peer_class_filter_clear().unwrap();
    s.delete_peer_class(id).unwrap();
}

/// Only caller-created classes can be deleted, once per creation even if an id is reused.
#[test]
fn peer_class_deletion_requires_an_outstanding_creation() {
    let s = loopback_session();
    let delete_once = |name| {
        let id = s.create_peer_class(name).unwrap();
        s.delete_peer_class(id).unwrap();
        assert!(s.delete_peer_class(id).is_err());
        id
    };
    let first = delete_once("first");
    for id in [0, 1, 2, -1, i32::MAX] {
        assert!(s.delete_peer_class(id).is_err(), "accepted id {id}");
    }
    assert_eq!(s.peer_class(0).unwrap().label, "global");
    // With no peers holding a reference, libtorrent reuses the last freed id.
    assert_eq!(delete_once("second"), first);
}

fn start_transfer(d: &TempDir, seeder: &Session, leech: &Session) -> Instant {
    let root = d.path().join("seed").join("payload");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("f.bin"), bytes(120_000, 4)).unwrap();
    let t = CreateTorrent::new()
        .flags(CreateFlags::V1_ONLY)
        .piece_size(16 * 1024)
        .build(&root)
        .unwrap();
    let mut p = AddTorrentParams::from_bytes(&t).unwrap();
    p.set_save_path(d.path().join("seed").to_str().unwrap())
        .unwrap();
    seeder.add_torrent(&p).unwrap();
    let (ok, _) = wait_for_alert(seeder, Duration::from_secs(20), |a| {
        matches!(a.kind, AlertKind::TorrentChecked)
    });
    assert!(ok);

    let mut lp = AddTorrentParams::from_bytes(&t).unwrap();
    lp.set_save_path(d.path().join("dl").to_str().unwrap())
        .unwrap();
    let h = leech.add_torrent(&lp).unwrap();
    let start = Instant::now();
    h.connect_peer("127.0.0.1", seeder.listen_port(), 0, 0)
        .unwrap();
    start
}

/// An explicit peer class limits downloads in its address range.
#[test]
fn test_a_download_limit_on_a_peer_class_slows_a_loopback_transfer() {
    let leech = loopback_session();
    let class = leech.create_peer_class("throttled").unwrap();
    leech
        .peer_class_filter_add("127.0.0.0", "127.255.255.255", 1 << class)
        .unwrap();
    assert_download_limited(&leech, class);
}

/// A rule for another network leaves loopback in the local class.
#[test]
fn adding_a_rule_keeps_local_limits() {
    let leech = loopback_session();
    leech
        .peer_class_filter_add("10.0.0.0", "10.255.255.255", 1)
        .unwrap();
    assert_download_limited(&leech, 2);
}

/// Clearing a loopback override restores the built-in local class.
#[test]
fn clearing_rules_restores_local_limits() {
    let leech = loopback_session();
    leech
        .peer_class_filter_add("127.0.0.1", "127.0.0.1", 1)
        .unwrap();
    leech.peer_class_filter_clear().unwrap();
    assert_download_limited(&leech, 2);
}

fn assert_download_limited(leech: &Session, class: i32) {
    let mut info = leech.peer_class(class).unwrap();
    info.download_limit = 20_000;
    leech.set_peer_class(class, &info).unwrap();
    let seeder = loopback_session();
    let d = TempDir::new("pclass");
    let start = start_transfer(&d, &seeder, leech);
    let (done, _) = wait_for_alert(leech, Duration::from_secs(60), |a| {
        matches!(a.kind, AlertKind::TorrentFinished)
    });
    assert!(done);
    let secs = start.elapsed().as_secs_f64();
    assert!(
        secs > 2.5,
        "120 kB at 20 kB/s should take several seconds, took {secs:.1}s"
    );
}

/// Editing uTP rules leaves TCP peers exempt from unchoke slots through class 1.
#[test]
fn editing_type_rules_keeps_the_tcp_class() {
    let seeder = loopback_session();
    let mut local = seeder.peer_class(2).unwrap();
    local.ignore_unchoke_slots = false;
    // Keep the transfer active while sampling the unchoke counters.
    local.upload_limit = 1_000;
    seeder.set_peer_class(2, &local).unwrap();
    let mut tcp = seeder.peer_class(1).unwrap();
    tcp.ignore_unchoke_slots = true;
    seeder.set_peer_class(1, &tcp).unwrap();
    seeder.peer_class_type_add(PeerClassSocket::Utp, 1).unwrap();
    seeder
        .peer_class_type_remove(PeerClassSocket::Utp, 1)
        .unwrap();

    let leech = loopback_session();
    let mut pack = rlibtorrent::SettingsPack::empty();
    pack.set_bool(settings::bools::ENABLE_OUTGOING_UTP, false)
        .unwrap();
    leech.apply_settings(&pack).unwrap();
    let d = TempDir::new("tcp-class");
    start_transfer(&d, &seeder, &leech);
    let all = stats::find_idx("peer.num_peers_up_unchoked_all").unwrap();
    let counted = stats::find_idx("peer.num_peers_up_unchoked").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        seeder.post_session_stats().unwrap();
        for alert in seeder.pop_alerts() {
            if let AlertKind::SessionStats { counters } = alert.kind {
                if counters[all] > 0 {
                    assert_eq!(counters[counted], 0, "TCP peer consumed an unchoke slot");
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("TCP peer was never unchoked");
}
