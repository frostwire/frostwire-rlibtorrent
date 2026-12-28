//! WebTorrent support and loopback-only WSS tracker behavior in both native builds.

mod common;

use common::{bytes, TempDir};
use rlibtorrent::enums::SocketType;
use rlibtorrent::{CreateTorrent, TorrentInfo};

#[test]
fn test_webtorrent_support_and_rtc_socket_type() {
    assert_eq!(
        rlibtorrent::has_webtorrent_support(),
        cfg!(feature = "webtorrent")
    );
    assert_eq!(SocketType::from_raw(5), Some(SocketType::Rtc));
}

#[test]
fn test_wss_tracker_filter_and_announce() {
    let dir = TempDir::new("wss-tracker");
    let file = dir.path().join("a.bin");
    std::fs::write(&file, bytes(40_000, 3)).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("wss://{}/announce", listener.local_addr().unwrap());
    let raw = CreateTorrent::new()
        .piece_size(16384)
        .tracker_in_tier(&url, 0)
        .tracker_in_tier("nosuch://127.0.0.1:9/announce", 1)
        .build(&file)
        .unwrap();
    let trackers = TorrentInfo::from_bytes(&raw).unwrap().trackers();
    #[cfg(not(feature = "webtorrent"))]
    assert!(trackers.is_empty());
    #[cfg(feature = "webtorrent")]
    {
        use rlibtorrent::{settings, AddTorrentParams, AlertKind, Session};
        use std::time::{Duration, Instant};

        assert_eq!(trackers.len(), 1);
        assert_eq!(trackers[0].url, url);

        let mut cfg = common::loopback_settings();
        // Host candidates suffice for the local tracker. Avoid external STUN and retry delays.
        cfg.set_str(settings::strings::WEBTORRENT_STUN_SERVER, "")
            .unwrap()
            .set_int(settings::ints::MAX_WEBTORRENT_OFFERS, 1)
            .unwrap();
        let session = Session::new(&cfg).unwrap();
        let mut params = AddTorrentParams::from_bytes(&raw).unwrap();
        params.set_save_path(&dir.path().to_string_lossy()).unwrap();
        let handle = session.add_torrent(&params).unwrap();
        assert!(handle.trackers().unwrap().iter().any(|t| t.url == url));

        // Accept and close a real connection so the error proves WSS was attempted.
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match listener.accept() {
                Ok((stream, peer)) => {
                    assert!(peer.ip().is_loopback());
                    drop(stream);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "no WSS announce to {url}");
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => panic!("accept: {e}"),
            }
        }
        let (failed, alerts) = common::wait_for_alert(
            &session,
            Duration::from_secs(10),
            |a| matches!(&a.kind, AlertKind::TrackerError {url: tracker, error, ..} if tracker == &url && !error.is_empty()),
        );
        assert!(
            failed,
            "missing tracker error after closing {url}: {alerts:?}"
        );
    }
}
