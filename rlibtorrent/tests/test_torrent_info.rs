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
    let dir = TempDir::new("missing");
    let result = CreateTorrent::new().build(dir.path().join("missing"));
    assert!(matches!(result, Err(Error::Io(_))));
}

/// A lossy conversion could select a different source directory.
#[cfg(unix)]
#[test]
fn build_rejects_non_utf8_source_paths() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = TempDir::new("encoding");
    let source = dir.path().join(OsStr::from_bytes(b"source\xff"));
    let other = dir.path().join("source\u{fffd}");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("unrelated"), b"a").unwrap();
    // Some filesystems reject non-UTF-8 names even at creation time.
    if std::fs::create_dir(&source).is_ok() {
        std::fs::write(source.join("wanted"), b"b").unwrap();
    }
    match CreateTorrent::new().build(source) {
        Err(Error::InvalidArgument(_)) => {}
        Err(err) => panic!("expected Error::InvalidArgument, got {err}"),
        Ok(_) => panic!("built a torrent from the wrong directory"),
    }
}

#[cfg(unix)]
fn check_inaccessible_subfolder(mode: u32) {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("permissions");
    let sub = dir.path().join("sub");
    let file = sub.join("hidden");
    fs::create_dir(&sub).unwrap();
    fs::write(dir.path().join("visible"), b"a").unwrap();
    fs::write(&file, b"b").unwrap();

    let original = fs::metadata(&sub).unwrap().permissions();
    fs::set_permissions(&sub, fs::Permissions::from_mode(mode)).unwrap();
    let listing = fs::read_dir(&sub).and_then(|mut entries| entries.next().transpose());
    let accessible = listing.is_ok() && fs::symlink_metadata(&file).is_ok();
    let result = CreateTorrent::new().build(dir.path());
    fs::set_permissions(&sub, original).unwrap();
    if accessible {
        return; // Privileged processes can bypass the mode bits.
    }
    let expected = if mode == 0o444 {
        assert_eq!(listing.unwrap().unwrap().path(), file);
        file
    } else {
        sub
    };
    match result {
        Err(Error::Io(message)) => {
            assert!(message.contains(&*expected.to_string_lossy()), "{message}")
        }
        Err(err) => panic!("expected Error::Io, got {err}"),
        Ok(_) => panic!("build succeeded despite inaccessible subfolder (mode {mode:03o})"),
    }
}

/// A failed directory listing must stop torrent creation.
#[cfg(unix)]
#[test]
fn build_rejects_unreadable_subfolder() {
    check_inaccessible_subfolder(0o000);
}

/// Listing a directory is insufficient when its entries cannot be examined.
#[cfg(unix)]
#[test]
fn build_rejects_unsearchable_subfolder() {
    check_inaccessible_subfolder(0o444);
}

/// Broken links and directory links are skipped by default.
#[cfg(unix)]
#[test]
fn build_skips_broken_and_directory_links() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("links");
    std::fs::write(dir.path().join("visible"), b"a").unwrap();
    symlink("missing", dir.path().join("broken")).unwrap();
    symlink(".", dir.path().join("loop")).unwrap();
    let bytes = CreateTorrent::new().build(dir.path()).unwrap();
    assert_eq!(TorrentInfo::from_bytes(&bytes).unwrap().num_files(), 1);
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

/// BEP 38 data written by the builder (collections, similar torrents) comes back through
/// `TorrentInfo::collections` and `TorrentInfo::similar_torrents`.
#[test]
fn test_collections_and_similar_torrents_round_trip() {
    let dir = TempDir::new("bep38");
    let file = dir.path().join("f.bin");
    std::fs::write(&file, bytes(40_000, 9)).unwrap();
    let similar = rlibtorrent::Sha1Hash([0xab; 20]);
    let t = CreateTorrent::new()
        .collection("my-collection")
        .similar_torrent(similar)
        .build(&file)
        .unwrap();
    let info = TorrentInfo::from_bytes(&t).unwrap();
    assert_eq!(info.collections(), vec!["my-collection".to_string()]);
    assert_eq!(info.similar_torrents(), vec![similar]);
    let plain = TorrentInfo::from_bytes(&CreateTorrent::new().build(&file).unwrap()).unwrap();
    assert!(plain.collections().is_empty() && plain.similar_torrents().is_empty());
}

/// `from_bytes_with_limits` applies the caps (jlibtorrent `load_torrent_limits`): the same torrent that
/// loads under the defaults is rejected under a tiny buffer or piece limit.
#[test]
fn test_load_limits_reject_what_the_defaults_accept() {
    let dir = TempDir::new("limits");
    let file = dir.path().join("f.bin");
    std::fs::write(&file, bytes(100_000, 5)).unwrap();
    let t = CreateTorrent::new()
        .piece_size(16 * 1024)
        .build(&file)
        .unwrap();
    let ok = rlibtorrent::LoadTorrentLimits::default();
    assert!(TorrentInfo::from_bytes_with_limits(&t, &ok).is_ok());
    let small_buffer = rlibtorrent::LoadTorrentLimits {
        max_buffer_size: 64,
        ..ok
    };
    // libtorrent applies the buffer size limit to files only.
    assert!(TorrentInfo::from_bytes_with_limits(&t, &small_buffer).is_ok());
    let path = dir.path().join("f.torrent");
    std::fs::write(&path, &t).unwrap();
    assert!(TorrentInfo::from_file_with_limits(&path, &ok).is_ok());
    assert!(TorrentInfo::from_file_with_limits(&path, &small_buffer).is_err());
    assert!(TorrentInfo::from_file_with_limits(dir.path().join("none"), &ok).is_err());
    let shallow = rlibtorrent::LoadTorrentLimits {
        max_decode_depth: 1,
        ..ok
    };
    assert!(TorrentInfo::from_bytes_with_limits(&t, &shallow).is_err());
    let few_pieces = rlibtorrent::LoadTorrentLimits {
        max_pieces: 2,
        ..ok
    };
    assert!(TorrentInfo::from_bytes_with_limits(&t, &few_pieces).is_err());
}

/// Two files whose names differ only in case load by default, because libtorrent renames one of them, and are
/// refused when no duplicate names are allowed. A torrent with different names loads under the same limit.
#[test]
fn test_max_duplicate_filenames_limits_colliding_names() {
    let torrent = |first: &str, second: &str| -> Vec<u8> {
        let mut t = format!(
            "d4:infod5:filesld6:lengthi1e4:pathl{}:{first}eed6:lengthi1e4:pathl{}:{second}eee\
             4:name5:album12:piece lengthi16384e6:pieces20:",
            first.len(),
            second.len()
        )
        .into_bytes();
        t.extend([7; 20]);
        t.extend(b"ee");
        t
    };
    let none = rlibtorrent::LoadTorrentLimits {
        max_duplicate_filenames: 0,
        ..Default::default()
    };
    let duplicates = torrent("Song", "song");
    assert_eq!(TorrentInfo::from_bytes(&duplicates).unwrap().num_files(), 2);
    assert!(TorrentInfo::from_bytes_with_limits(&duplicates, &none).is_err());
    assert!(TorrentInfo::from_bytes_with_limits(&torrent("one", "two"), &none).is_ok());
}

/// Large BEP 38 lists retain every entry in order, inside or outside the info dictionary.
#[test]
fn large_bep38_lists_are_read_in_order() {
    use std::fmt::Write;
    use std::time::Duration;

    const COUNT: usize = 200_000;
    let mut list = String::from("l");
    for i in 0..COUNT {
        write!(list, "20:{i:020}").unwrap();
    }
    list.push('e');
    let fields = "6:lengthi1e4:name1:f12:piece lengthi16384e6:pieces20:01234567890123456789";
    for torrent in [
        format!("d4:infod11:collections{list}{fields}7:similar{list}ee"),
        format!("d11:collections{list}4:infod{fields}e7:similar{list}e"),
    ] {
        let info = TorrentInfo::from_bytes(torrent.as_bytes()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let lists = (info.collections(), info.similar_torrents());
            let _ = tx.send(());
            lists
        });
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            rx.recv_timeout(Duration::from_secs(10))
        {
            panic!("reading BEP 38 lists exceeded 10 seconds");
        }
        let (names, hashes) = worker
            .join()
            .unwrap_or_else(|err| std::panic::resume_unwind(err));
        assert_eq!(names.len(), COUNT);
        assert_eq!(hashes.len(), COUNT);
        for i in 0..COUNT {
            let expected = format!("{i:020}");
            assert_eq!(names[i], expected);
            assert_eq!(hashes[i].0, expected.as_bytes());
        }
    }
}
