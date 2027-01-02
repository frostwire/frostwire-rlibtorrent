//! Criterion benchmarks of the hot paths: alert polling, status snapshots, bencode decoding.
//!
//! Run with `make bench`. The session benches use one loopback session with a seeded torrent.

use criterion::{criterion_group, criterion_main, Criterion};
use rlibtorrent::files::PiecesTracker;
use rlibtorrent::{
    settings, AddTorrentParams, AlertCategory, AlertKind, CreateTorrent, Entry, Session,
    SettingsPack, Tracker,
};
use std::time::Duration;

fn session_with_torrent() -> (Session, rlibtorrent::TorrentHandle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rlt-bench-{}", std::process::id()));
    let root = dir.join("payload");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("f.bin"), vec![7u8; 200_000]).unwrap();
    let torrent = CreateTorrent::new()
        .piece_size(16 * 1024)
        .build(&root)
        .unwrap();
    let mut pack = SettingsPack::new();
    pack.set_str(settings::strings::LISTEN_INTERFACES, "127.0.0.1:0")
        .unwrap();
    for n in [
        settings::bools::ENABLE_DHT,
        settings::bools::ENABLE_LSD,
        settings::bools::ENABLE_UPNP,
        settings::bools::ENABLE_NATPMP,
    ] {
        pack.set_bool(n, false).unwrap();
    }
    pack.set_int(
        settings::ints::ALERT_MASK,
        i64::from(AlertCategory::ALL.bits()),
    )
    .unwrap();
    let session = Session::new(&pack).unwrap();
    let mut p = AddTorrentParams::from_bytes(&torrent).unwrap();
    p.set_save_path(dir.to_str().unwrap()).unwrap();
    let handle = session.add_torrent(&p).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    (session, handle, dir)
}

fn benches(c: &mut Criterion) {
    let (session, handle, dir) = session_with_torrent();
    c.bench_function("torrent_handle_status", |b| {
        b.iter(|| handle.status().unwrap())
    });
    c.bench_function("torrent_handle_status_cheap", |b| {
        b.iter(|| handle.status_with(rlibtorrent::StatusFlags::NONE).unwrap())
    });
    c.bench_function("session_pop_alerts_empty", |b| {
        b.iter(|| session.pop_alerts())
    });
    c.bench_function("post_updates_and_pop", |b| {
        b.iter(|| {
            handle.post_status(rlibtorrent::StatusFlags::ALL).unwrap();
            session.wait_for_alert(Duration::from_millis(20));
            session.pop_alerts()
        })
    });
    let torrent = Entry::dict()
        .with("announce", Entry::string("http://tracker.invalid/announce"))
        .with(
            "info",
            Entry::dict()
                .with("name", Entry::string("x"))
                .with("pieces", Entry::Bytes(vec![0; 20_000])),
        )
        .encode();
    c.bench_function("entry_decode_torrent_like", |b| {
        b.iter(|| Entry::decode(&torrent).unwrap())
    });
    // One piece spanning many files, without creating thousands of files on disk.
    const FILES: usize = 4096;
    let files = (0..FILES)
        .map(|i| {
            Entry::dict()
                .with("length", Entry::Int(1))
                .with("path", Entry::List(vec![Entry::string(&format!("f{i}"))]))
        })
        .collect();
    let info = Entry::dict()
        .with("name", Entry::string("many"))
        .with("piece length", Entry::Int(16384))
        .with("pieces", Entry::Bytes(vec![0; 20]))
        .with("files", Entry::List(files));
    let mut params =
        AddTorrentParams::from_bytes(&Entry::dict().with("info", info).encode()).unwrap();
    let info = params.torrent_info().unwrap();
    c.bench_function("pieces_tracker_4096", |b| {
        b.iter(|| std::hint::black_box(PiecesTracker::new(&info).unwrap()))
    });
    params.set_save_path(dir.to_str().unwrap()).unwrap();
    let many = session.add_torrent(&params).unwrap();
    c.bench_function("file_progress_4096", |b| {
        b.iter(|| {
            many.post_file_progress(false).unwrap();
            let start = std::time::Instant::now();
            loop {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "missing file progress"
                );
                session.wait_for_alert(Duration::from_secs(1));
                for alert in session.pop_alerts() {
                    if let AlertKind::FileProgress { files } = alert.kind {
                        assert_eq!(files.len(), FILES);
                        return files;
                    }
                }
            }
        })
    });
    handle.pause().unwrap();
    let trackers: Vec<_> = (0..200)
        .map(|i| Tracker {
            url: format!("http://127.0.0.1/{i}/announce"),
            tier: i,
        })
        .collect();
    handle.replace_trackers(&trackers).unwrap();
    assert_eq!(handle.trackers().unwrap(), trackers);
    let mut group = c.benchmark_group("trackers_200");
    group.throughput(criterion::Throughput::Elements(trackers.len() as u64));
    group.bench_function("trackers", |b| {
        b.iter(|| std::hint::black_box(handle.trackers().unwrap()))
    });
    group.bench_function("announce_entries", |b| {
        b.iter(|| std::hint::black_box(handle.announce_entries().unwrap()))
    });
    group.finish();
    drop((session, handle));
    let _ = std::fs::remove_dir_all(dir);
}

#[allow(missing_docs)]
mod group {
    use super::*;
    criterion_group!(hot_paths, benches);
}
use group::hot_paths;
criterion_main!(hot_paths);
