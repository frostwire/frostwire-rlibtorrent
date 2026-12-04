//! TorrentInfo, CreateTorrent and InfoHash.

mod common;

use common::{bytes, TempDir};
use rlibtorrent::{CreateTorrent, Error, InfoHash, TorrentInfo};

fn multi_file_torrent(dir: &TempDir) -> Vec<u8> {
    let root = dir.path().join("album");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.bin"), bytes(50_000, 1)).unwrap();
    std::fs::write(root.join("sub").join("b.bin"), bytes(70_000, 2)).unwrap();
    CreateTorrent::new()
        .piece_size(16 * 1024)
        .tracker("http://tracker.invalid/announce")
        .web_seed("http://seed.invalid/files/")
        .comment("a comment")
        .creator("rlt-test")
        .private(true)
        .build(&root)
        .unwrap()
}

#[test]
fn test_multi_file_torrent_exposes_its_metadata() {
    let dir = TempDir::new("info");
    let info = TorrentInfo::from_bytes(&multi_file_torrent(&dir)).unwrap();
    assert_eq!(info.name(), "album");
    // Hybrid torrents insert pad files so every real file starts on a piece boundary.
    let real: Vec<_> = info
        .files()
        .into_iter()
        .filter(|f| f.flags & 1 == 0)
        .collect();
    assert_eq!(real.len(), 2);
    assert!(info.num_files() >= 2);
    assert!(info.total_size() >= 120_000);
    assert_eq!(info.piece_length(), 16 * 1024);
    assert_eq!(
        i64::from(info.num_pieces()),
        (info.total_size() + 16 * 1024 - 1) / (16 * 1024)
    );
    assert!(info.piece_size(0) == 16 * 1024);
    assert!(info.is_private());
    assert!(!info.is_i2p());
    assert_eq!(info.comment(), "a comment");
    assert_eq!(info.creator(), "rlt-test");
    assert!(info.creation_date() > 0);
    assert_eq!(info.trackers()[0].url, "http://tracker.invalid/announce");
    assert_eq!(
        info.web_seeds(),
        vec!["http://seed.invalid/files/".to_string()]
    );
    assert!(info.nodes().is_empty());
    assert!(!info.metadata().is_empty());
    assert!(real
        .iter()
        .any(|f| f.path.ends_with("b.bin") && f.size == 70_000));
    assert!(real
        .iter()
        .any(|f| f.path.ends_with("a.bin") && f.size == 50_000));
    assert!(info.info_hash().v1().is_some() || info.info_hash().v2().is_some());
    assert_eq!(info.hash_for_piece(0).map(|h| h.len()).unwrap_or(20), 20);
}

#[test]
fn test_out_of_range_indexes_are_errors_not_crashes() {
    let dir = TempDir::new("info-range");
    let info = TorrentInfo::from_bytes(&multi_file_torrent(&dir)).unwrap();
    assert!(matches!(info.file(99), Err(Error::InvalidArgument(_))));
    assert!(matches!(
        info.hash_for_piece(-1),
        Err(Error::InvalidArgument(_))
    ));
}

#[test]
fn test_garbage_is_a_libtorrent_error() {
    assert!(matches!(
        TorrentInfo::from_bytes(b"d3:fooi1ee"),
        Err(Error::Libtorrent(_))
    ));
    assert!(matches!(
        TorrentInfo::from_bytes(b""),
        Err(Error::Libtorrent(_))
    ));
    assert!(TorrentInfo::from_file("/definitely/not/here.torrent").is_err());
}

#[test]
fn test_from_file_and_clone_agree_and_info_is_thread_safe() {
    let dir = TempDir::new("info-file");
    let torrent = multi_file_torrent(&dir);
    let path = dir.path().join("x.torrent");
    std::fs::write(&path, &torrent).unwrap();
    let a = TorrentInfo::from_file(&path).unwrap();
    let b = a.clone();
    assert_eq!(a.info_hash(), b.info_hash());
    let handle = std::thread::spawn(move || b.name());
    assert_eq!(handle.join().unwrap(), "album");
    assert!(format!("{a:?}").contains("album"));
}

#[test]
fn test_create_torrent_of_a_missing_path_fails() {
    assert!(CreateTorrent::new().build("/definitely/not/here").is_err());
}

#[test]
fn test_info_hash_value_semantics() {
    let h = InfoHash::hybrid([1; 20], [2; 32]);
    assert!(h.is_hybrid());
    assert_eq!(h.v1(), Some(&[1; 20]));
    assert_eq!(h.v2(), Some(&[2; 32]));
    assert_eq!(InfoHash::from_v2([3; 32]).to_hex(), "03".repeat(32));
    assert_eq!(
        format!("{}", InfoHash::from_v1([0xff; 20])),
        "ff".repeat(20)
    );
    assert_eq!(InfoHash::default().to_hex(), "");
    assert!(format!("{h:?}").starts_with("InfoHash("));
}
