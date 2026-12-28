//! Behavioral equivalents of jlibtorrent's settings, session params and WebTorrent defaults.

mod common;

use common::loopback_settings;
use rlibtorrent::enums::ProxyType;
use rlibtorrent::settings::{bools, ints, strings, DEFAULT_WEBTORRENT_STUN_SERVER};
use rlibtorrent::{Session, SettingsPack};

#[test]
fn test_settings_defaults() {
    let p = SettingsPack::new();
    assert!(!p.get_bool(bools::DISK_DISABLE_COPY_ON_WRITE).unwrap());
    assert!(!p
        .get_bool(bools::ALLOW_MULTIPLE_CONNECTIONS_PER_PID)
        .unwrap());
    assert_eq!(p.get_str(strings::NATPMP_GATEWAY).unwrap(), "");
    assert_eq!(p.get_int(ints::NATPMP_LEASE_DURATION).unwrap(), 3600);
}

#[test]
fn test_settings_chaining_mutates_the_original_pack() {
    let mut p = SettingsPack::new();
    let original = std::ptr::from_ref(&p);
    let returned = p
        .set_bool(bools::DISK_DISABLE_COPY_ON_WRITE, true)
        .unwrap()
        .set_int(ints::DOWNLOAD_RATE_LIMIT, 1024 * 1024)
        .unwrap()
        .set_int(ints::UPLOAD_RATE_LIMIT, 512 * 1024)
        .unwrap()
        .set_str(strings::NATPMP_GATEWAY, "192.168.0.1")
        .unwrap()
        .set_bool(bools::ALLOW_MULTIPLE_CONNECTIONS_PER_PID, true)
        .unwrap()
        .set_int(ints::NATPMP_LEASE_DURATION, 7200)
        .unwrap()
        .set_int(ints::ACTIVE_DOWNLOADS, 5)
        .unwrap();
    assert!(std::ptr::eq(original, returned));
    assert!(p.get_bool(bools::DISK_DISABLE_COPY_ON_WRITE).unwrap());
    assert_eq!(p.get_int(ints::DOWNLOAD_RATE_LIMIT).unwrap(), 1024 * 1024);
    assert_eq!(p.get_int(ints::UPLOAD_RATE_LIMIT).unwrap(), 512 * 1024);
    assert_eq!(p.get_str(strings::NATPMP_GATEWAY).unwrap(), "192.168.0.1");
    assert!(p
        .get_bool(bools::ALLOW_MULTIPLE_CONNECTIONS_PER_PID)
        .unwrap());
    assert_eq!(p.get_int(ints::NATPMP_LEASE_DURATION).unwrap(), 7200);
    assert_eq!(p.get_int(ints::ACTIVE_DOWNLOADS).unwrap(), 5);
}

#[test]
fn test_all_settings_round_trip_through_native_pack() {
    // Exercise the complete generated surface without applying arbitrary values to a session.
    let mut p = SettingsPack::new();
    for &key in ints::ALL {
        for value in [111, 222] {
            p.set_int(key, value).unwrap();
            assert_eq!(p.get_int(key).unwrap(), value, "{key}");
        }
    }
    for &key in bools::ALL {
        for value in [true, false] {
            p.set_bool(key, value).unwrap();
            assert_eq!(p.get_bool(key).unwrap(), value, "{key}");
        }
    }
    for &key in strings::ALL {
        for value in ["example:3478", ""] {
            p.set_str(key, value).unwrap();
            assert_eq!(p.get_str(key).unwrap(), value, "{key}");
        }
    }
}

#[test]
fn test_proxy_settings_round_trip() {
    let mut p = SettingsPack::new();
    assert_eq!(
        p.get_int(ints::PROXY_TYPE).unwrap(),
        i64::from(ProxyType::None.value())
    );
    let socks = i64::from(ProxyType::Socks5Pw.value());
    p.set_int(ints::PROXY_TYPE, socks)
        .unwrap()
        .set_str(strings::PROXY_HOSTNAME, "proxy.example.org")
        .unwrap()
        .set_int(ints::PROXY_PORT, 1080)
        .unwrap()
        .set_str(strings::PROXY_USERNAME, "user")
        .unwrap()
        .set_str(strings::PROXY_PASSWORD, "secret")
        .unwrap()
        .set_bool(bools::PROXY_HOSTNAMES, true)
        .unwrap()
        .set_bool(bools::PROXY_PEER_CONNECTIONS, true)
        .unwrap()
        .set_bool(bools::PROXY_TRACKER_CONNECTIONS, false)
        .unwrap();
    assert_eq!(p.get_int(ints::PROXY_TYPE).unwrap(), socks);
    assert_eq!(
        p.get_str(strings::PROXY_HOSTNAME).unwrap(),
        "proxy.example.org"
    );
    assert_eq!(p.get_int(ints::PROXY_PORT).unwrap(), 1080);
    assert_eq!(p.get_str(strings::PROXY_USERNAME).unwrap(), "user");
    assert_eq!(p.get_str(strings::PROXY_PASSWORD).unwrap(), "secret");
    assert!(p.get_bool(bools::PROXY_HOSTNAMES).unwrap());
    assert!(p.get_bool(bools::PROXY_PEER_CONNECTIONS).unwrap());
    assert!(!p.get_bool(bools::PROXY_TRACKER_CONNECTIONS).unwrap());
}

#[test]
fn test_session_settings_at_start_and_update() {
    let mut p = loopback_settings();
    p.set_bool(bools::ALLOW_I2P_MIXED, true)
        .unwrap()
        .set_int(ints::DOWNLOAD_RATE_LIMIT, 111_000)
        .unwrap()
        .set_int(ints::MAX_RETRY_PORT_BIND, 5)
        .unwrap()
        .set_bool(bools::ENABLE_IP_NOTIFIER, false)
        .unwrap()
        .set_str(strings::USER_AGENT, "FrostWire/test")
        .unwrap();
    let s = Session::new(&p).unwrap();
    let applied = s.settings().unwrap();
    assert!(applied.get_bool(bools::ALLOW_I2P_MIXED).unwrap());
    assert_eq!(applied.get_int(ints::DOWNLOAD_RATE_LIMIT).unwrap(), 111_000);
    assert_eq!(applied.get_int(ints::MAX_RETRY_PORT_BIND).unwrap(), 5);
    assert!(!applied.get_bool(bools::ENABLE_IP_NOTIFIER).unwrap());
    assert_eq!(
        applied.get_str(strings::USER_AGENT).unwrap(),
        "FrostWire/test"
    );
    let mut update = SettingsPack::new();
    update.clear();
    update.set_int(ints::UPLOAD_RATE_LIMIT, 222_000).unwrap();
    s.apply_settings(&update).unwrap();
    let changed = s.settings().unwrap();
    assert_eq!(changed.get_int(ints::UPLOAD_RATE_LIMIT).unwrap(), 222_000);
    assert_eq!(changed.get_int(ints::DOWNLOAD_RATE_LIMIT).unwrap(), 111_000);
}

#[test]
fn test_default_stun_server_in_session() {
    let s = Session::new(&loopback_settings()).unwrap();
    assert_eq!(
        s.settings()
            .unwrap()
            .get_str(strings::WEBTORRENT_STUN_SERVER)
            .unwrap(),
        "stun.l.google.com:19302"
    );
}

#[test]
fn test_webtorrent_defaults_and_overrides() {
    let mut p = loopback_settings();
    assert_eq!(DEFAULT_WEBTORRENT_STUN_SERVER, "stun.l.google.com:19302");
    assert_eq!(
        p.get_str(strings::WEBTORRENT_STUN_SERVER).unwrap(),
        DEFAULT_WEBTORRENT_STUN_SERVER
    );
    let settings = [
        (ints::MIN_WEBSOCKET_ANNOUNCE_INTERVAL, 60, 90),
        (ints::WEBTORRENT_CONNECTION_TIMEOUT, 120, 30),
        (ints::MAX_WEBTORRENT_OFFERS, 10, 4),
    ];
    for (key, default, value) in settings {
        assert_eq!(p.get_int(key).unwrap(), default);
        p.set_int(key, value).unwrap();
    }
    p.set_str(strings::WEBTORRENT_STUN_SERVER, "127.0.0.1:3478")
        .unwrap();
    let applied = Session::new(&p).unwrap().settings().unwrap();
    assert_eq!(
        applied.get_str(strings::WEBTORRENT_STUN_SERVER).unwrap(),
        "127.0.0.1:3478"
    );
    for (key, _, value) in settings {
        assert_eq!(applied.get_int(key).unwrap(), value);
    }
}
