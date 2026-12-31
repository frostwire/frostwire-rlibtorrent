//! Input contracts at the libtorrent boundary.
mod common;
use common::TempDir;
use rlibtorrent::{CreateTorrent, TorrentInfo};

fn metadata() -> TorrentInfo {
    let dir = TempDir::new("mapping");
    let path = dir.path().join("data");
    std::fs::write(&path, [0; 20000]).unwrap();
    TorrentInfo::from_bytes(&CreateTorrent::new().piece_size(16384).build(&path).unwrap()).unwrap()
}

/// File ranges cannot cross a file boundary.
#[test]
fn test_map_file_bounds() {
    let ti = metadata();
    assert!(ti.map_file(0, 19999, 2).is_err());
    assert!(ti.map_file(0, 20000, 0).is_ok());
    assert!(ti.map_file(0, i64::MAX, 1).is_err());
    assert!(ti.map_file(0, -1, 1).is_err());
    assert!(ti.map_file(0, 0, -1).is_err());
    for i in [-1, ti.num_files()] {
        assert!(ti.file(i).is_err());
        assert!(ti.map_file(i, 0, 1).is_err());
    }
}

/// Empty ranges identify their file even at EOF. Invalid ranges have no slices.
#[test]
fn test_map_block_bounds() {
    let ti = metadata();
    assert_eq!(ti.map_block(0, 0, 0), [(0, 0, 0)]);
    assert_eq!(ti.map_block(1, 3616, 0), [(0, 20000, 0)]);
    for (p, o, s) in [
        (1, 3615, 2),
        (0, -1, 1),
        (-1, 0, 1),
        (2, 0, 0),
        (0, 0, -1),
        (1, i64::MAX, 1),
    ] {
        assert!(ti.map_block(p, o, s).is_empty());
    }
}

/// Both size accessors use zero for missing pieces.
#[test]
fn test_piece_size_bounds() {
    let ti = metadata();
    for i in [ti.num_pieces(), -1] {
        assert_eq!(ti.piece_size(i), 0);
        assert_eq!(ti.piece_size_for_req(i), 0);
    }
}

/// A block spanning many small files must not lose the last slices.
#[test]
fn test_map_block_across_many_files() {
    let dir = TempDir::new("slices");
    for i in 0..65 {
        std::fs::write(dir.path().join(i.to_string()), [1]).unwrap();
    }
    let raw = CreateTorrent::new()
        .flags(rlibtorrent::CreateFlags::V1_ONLY)
        .build(dir.path())
        .unwrap();
    let ti = TorrentInfo::from_bytes(&raw).unwrap();
    assert_eq!(ti.map_block(0, 0, 65).len(), 65);
}

/// Explicit trackers must survive the same validation as parsed trackers.
#[test]
fn test_tracker_input() {
    let mut p = rlibtorrent::AddTorrentParams::new();
    for url in ["http://127.0.0.1/bad path", "file:///tmp", ""] {
        assert!(p.add_tracker(url, 0).is_err());
    }
    assert!(p.trackers().is_empty());
    p.add_tracker("http://127.0.0.1/good%20path", 0).unwrap();
    assert_eq!(p.trackers().len(), 1);
    let dir = TempDir::new("tracker");
    let path = dir.path().join("data");
    std::fs::write(&path, [1]).unwrap();
    let raw = CreateTorrent::new()
        .tracker("http://127.0.0.1/bad path")
        .build(path)
        .unwrap();
    assert!(TorrentInfo::from_bytes(&raw).unwrap().trackers().is_empty());
}

/// Web seed paths use the same encoding as parsed input.
#[test]
fn test_web_seed_encoding() {
    let mut p = rlibtorrent::AddTorrentParams::new();
    p.add_url_seed("http://127.0.0.1/a b").unwrap();
    p.add_url_seed("http://127.0.0.1/c%20d").unwrap();
    assert_eq!(
        p.url_seeds(),
        ["http://127.0.0.1/a%20b", "http://127.0.0.1/c%20d"]
    );
}

/// Mutable items are limited by their encoded size, including the string prefix.
#[test]
fn test_mutable_item_limits() {
    use rlibtorrent::{ed25519, Entry};
    let s = common::loopback_session();
    let (pk, sk) = ed25519::create_keypair(&ed25519::create_seed());
    let put = |salt: &[u8], n| s.dht_put_mutable(&pk, &sk, salt, 1, &Entry::Bytes(vec![0; n]));
    assert!(put(&[], 997).is_err());
    assert!(put(&[0; 65], 1).is_err());
    assert!(s.dht_get_mutable(&pk, &[0; 65]).is_err());
    put(&[0; 64], 996).unwrap();
}

/// Infallible setters clamp priority bytes just as resume-data loading does.
#[test]
fn test_initial_priority_bounds() {
    use rlibtorrent::{AddTorrentParams, Entry};
    let mut p = AddTorrentParams::from_info_hash(metadata().info_hash());
    p.set_piece_priorities(&[0, 8, 255])
        .set_file_priorities(&[255]);
    let resume = Entry::decode(&p.write_resume_data().unwrap()).unwrap();
    assert_eq!(
        resume.get("piece_priority").unwrap().as_bytes().unwrap(),
        &[0, 7, 7]
    );
    assert_eq!(
        resume.get("file_priority").unwrap().as_list().unwrap()[0].as_int(),
        Some(7)
    );
}

/// A tier wider than a native announce_entry saturates at the last tier.
#[test]
fn test_metadata_tracker_tiers() {
    let mut params = rlibtorrent::AddTorrentParams::new();
    params.set_torrent_info(&metadata());
    params.add_tracker("http://127.0.0.1/a", 256).unwrap();
    assert_eq!(params.torrent_info().unwrap().trackers()[0].tier, 255);
}

/// The shim checks the corresponding native filter slots at compile time.
#[test]
fn test_peer_class_socket_ids() {
    use rlibtorrent::PeerClassSocket::*;
    assert_eq!(
        [Tcp, TcpSsl, Utp, UtpSsl, I2p, Rtc].map(|s| s as i32),
        [0, 1, 2, 3, 4, 5]
    );
}

/// Immutable and mutable puts share the same BEP 44 value limit.
#[test]
fn test_immutable_item_limit() {
    let s = common::loopback_session();
    assert!(s
        .dht_put_immutable(&rlibtorrent::Entry::Bytes(vec![0; 997]))
        .is_err());
    s.dht_put_immutable(&rlibtorrent::Entry::Bytes(vec![0; 996]))
        .unwrap();
}

/// V2-only metadata provides no SHA-1 piece hashes.
#[test]
fn test_v2_only_has_no_v1_piece_hash() {
    let dir = TempDir::new("v2-piece");
    let path = dir.path().join("file.bin");
    std::fs::write(&path, [1; 16384]).unwrap();
    let raw = CreateTorrent::new()
        .flags(rlibtorrent::CreateFlags::V2_ONLY)
        .build(path)
        .unwrap();
    let info = TorrentInfo::from_bytes(&raw).unwrap();
    assert!(info.info_hash().v1().is_none());
    assert!(info.hash_for_piece(0).is_err());
}

/// Only the path of a web seed is encoded; the host and the query stay as they are.
#[test]
fn test_web_seed_encoding_keeps_host_and_query() {
    for (url, stored) in [
        ("http://[::1]:8080/a b", "http://[::1]:8080/a%20b"),
        ("http://u:p@h.invalid/a b", "http://u:p@h.invalid/a%20b"),
        (
            "http://h.invalid/a b?token=x&n=1",
            "http://h.invalid/a%20b?token=x&n=1",
        ),
        ("http://h.invalid/a?q=x y", "http://h.invalid/a?q=x%20y"),
        (
            "http://h.invalid/a%20b?t=%2F",
            "http://h.invalid/a%20b?t=%2F",
        ),
        ("http://h.invalid?q=1", "http://h.invalid?q=1"),
        ("http://h.invalid", "http://h.invalid"),
        ("not a url", "not a url"),
    ] {
        let mut p = rlibtorrent::AddTorrentParams::from_info_hash(metadata().info_hash());
        p.add_url_seed(url).unwrap();
        assert_eq!(p.url_seeds(), [stored], "{url}");
    }
}

/// A handle of another session is refused: removing by it would drop this session's torrent of the same
/// hash and delete the other session's files.
#[test]
fn test_a_session_refuses_the_handle_of_another() {
    use rlibtorrent::{AddTorrentParams, RemoveFlags};
    let dir = TempDir::new("two-sessions");
    let sessions = [common::loopback_session(), common::loopback_session()];
    let mut handles = Vec::new();
    for (i, s) in sessions.iter().enumerate() {
        let root = dir.path().join(i.to_string());
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("data"), [0; 20000]).unwrap();
        let torrent = CreateTorrent::new()
            .piece_size(16384)
            .build(root.join("data"))
            .unwrap();
        let mut p = AddTorrentParams::from_bytes(&torrent).unwrap();
        p.set_save_path(root.to_str().unwrap()).unwrap();
        handles.push(s.add_torrent(&p).unwrap());
    }
    assert_eq!(
        handles[0].info_hash().unwrap(),
        handles[1].info_hash().unwrap()
    );
    assert!(sessions[1]
        .remove_torrent(&handles[0], RemoveFlags::DELETE_FILES)
        .is_err());
    assert!(handles.iter().all(rlibtorrent::TorrentHandle::in_session));
    assert!(dir.path().join("0/data").exists());
    // Its own handle works, and once more is no error while the torrent still exists.
    sessions[1]
        .remove_torrent(&handles[1], RemoveFlags::NONE)
        .unwrap();
    assert!(!handles[1].in_session());
    assert!(handles[0].in_session());
}

/// Alerts belong to libtorrent until the next pop, so two threads must not decode and pop at once.
#[test]
fn test_threads_may_pop_alerts_of_one_session_at_once() {
    use rlibtorrent::AlertKind;
    use std::sync::atomic::{AtomicBool, Ordering};
    let s = common::loopback_session();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    for alert in s.pop_alerts() {
                        if let AlertKind::SessionStats { counters } = &alert.kind {
                            assert!(!counters.is_empty());
                        }
                        assert!(alert.type_name().is_some());
                    }
                }
            });
        }
        let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < end {
            for _ in 0..200 {
                s.post_session_stats().unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        stop.store(true, Ordering::Relaxed);
    });
}

fn with_download(check: impl FnOnce(&rlibtorrent::TorrentHandle)) {
    use rlibtorrent::{AddTorrentParams, AlertKind, TorrentFlags, TorrentState};
    let dir = TempDir::new("download");
    let session = common::loopback_session();
    let mut params = AddTorrentParams::new();
    params.set_torrent_info(&metadata());
    params.set_save_path(dir.path().to_str().unwrap()).unwrap();
    params.set_flags(params.flags() & !(TorrentFlags::PAUSED | TorrentFlags::AUTO_MANAGED));
    let handle = session.add_torrent(&params).unwrap();
    let (checked, _) = common::wait_for_alert(&session, std::time::Duration::from_secs(30), |a| {
        matches!(a.kind, AlertKind::TorrentChecked)
    });
    assert!(checked, "torrent check timed out");
    assert_eq!(handle.status().unwrap().state, TorrentState::Downloading);
    check(&handle);
}

/// A checked torrent cannot super seed while it is downloading.
#[test]
fn downloading_rejects_super_seeding() {
    use rlibtorrent::TorrentFlags;
    with_download(|handle| {
        handle.set_flags(TorrentFlags::SUPER_SEEDING).unwrap();
        assert!(!handle
            .flags()
            .unwrap()
            .contains(TorrentFlags::SUPER_SEEDING));
    });
}

/// Removing a deadline must preserve the request to skip the piece.
#[test]
fn skipping_a_piece_with_a_deadline_keeps_priority_zero() {
    with_download(|handle| {
        handle.set_piece_deadline(0, 10_000, false).unwrap();
        handle.set_piece_priority(0, 0).unwrap();
        assert_eq!(handle.piece_priority(0).unwrap(), 0);
    });
}

/// Only crossing priority zero changes whether a piece is skipped.
#[test]
fn skipping_and_unskipping_a_piece_mark_resume_data() {
    with_download(|handle| {
        assert_eq!(handle.piece_priority(0).unwrap(), 4);
        for (priority, needs_save) in [(7, false), (0, true), (4, true)] {
            handle
                .save_resume_data(rlibtorrent::ResumeDataFlags::NONE)
                .unwrap();
            assert!(!handle.need_save_resume_data().unwrap());
            handle.set_piece_priority(0, priority).unwrap();
            assert_eq!(handle.piece_priority(0).unwrap(), priority);
            assert_eq!(
                handle.need_save_resume_data().unwrap(),
                needs_save,
                "priority {priority}"
            );
        }
    });
}
