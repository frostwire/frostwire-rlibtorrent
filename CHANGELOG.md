# Changelog

## 0.3.2 (unreleased)

* `fetch_magnet` always works in a new temporary folder, which only the current user can open on Unix. It could reuse a folder that was already there, and delete it with everything in it.
* With libtorrent `ea4ff35e0`, WebTorrent trackers and peers use the addresses you select in `listen_interfaces`. WebRTC peers bind to an IP address, so the operating system still chooses the outgoing interface.
* libtorrent fixes an out-of-bounds read when magnet metadata arrives with `SUPER_SEEDING` enabled (ANT-2026-3L5WORBA). Once checking finishes, only seeds can super seed.
* Hybrid torrents with inconsistent hashes no longer crash during verification. Single-file hybrid torrents created with a modification time now load correctly.
* Creating a torrent now fails if a folder cannot be listed or an entry cannot be inspected, instead of silently leaving files out. Source paths that are not valid UTF-8 are rejected to avoid selecting the wrong files.
* Reading a torrent that is being removed, for example its limits, flags or priorities, returns `Error::InvalidHandle`. It could return a value that looked real, such as -1 for "unlimited".
* `dht_get_mutable_item` returns the newest version of a signed DHT record. It took the first answer, which could be an old one. A call now lasts until the lookup ends or its timeout.
* Setting a piece's priority to zero keeps it skipped even if it had a deadline. Skipping or unskipping a single piece now marks resume data for saving.
* Magnet links now use brackets and the correct port for IPv6 peers. `magnet_peers` and `listen_endpoints` skip TLS listeners and loopback, unspecified, multicast and link-local addresses.
* Binding sockets to a network interface on macOS now works with IPv6 and on macOS 14 and earlier.
* Closing a session no longer waits for slow uTP peers to time out.
* `AlertKind::ListenFailed` now reports canceled TCP accepts on open listeners.
* Resume data skips redundant file renames and preserves explicit names for duplicate files.
* Removing a UPnP port mapping no longer causes a busy loop. UPnP stops retrying after repeated failures and honors removals during a retry.
* An incoming I2P stream error no longer disconnects the whole session when the session is still valid.
* Building a `PiecesTracker` for many small files no longer stalls the app. With 200,000 one-byte files in one piece, it took over 10 seconds and now takes less than one.
* A small `.torrent` with a very long list of collections or similar torrents can no longer stall your app when it reads them. 200,000 entries took over 40 seconds and now take a fraction of one.
* The default disk queue limit rose from 100 to 200 MiB. Lower `max_queued_disk_bytes` if your app needs to use less memory.
* `delete_peer_class` now returns an error if you delete a class twice or delete one you didn't create. This prevents crashes while peers use the class.
* Adding a filter rule keeps existing IP blocks and peer limits outside its range. Clearing peer class rules restores the defaults.

## 0.3.1 (2026-12-30), magnet downloads keep going, and paused means paused

* Paused torrents now refuse WebRTC peers. This security fix (ANT-2026-IWOSN175) applies only to the `webtorrent` feature.
* Downloads started while fetching magnet metadata now keep their chosen folder and continue after the fetch ends.
* Use `SettingsPack::empty()` to change individual session settings without resetting others. `SettingsPack::new()` starts with libtorrent's defaults.
* Tracker and web seed lists now reflect one moment, even during updates. Failed reads return an error instead of an empty or incomplete list.
* The file progress, file priorities and download queue of a large torrent are decoded much faster, 34 times with
  4,096 files. The time grew with the square of the number of files, and the other alerts waited for it.

## 0.3.0 (2026-12-29), 38 libtorrent security fixes and safer arguments

* libtorrent `a6e765b6d` (RC_2_1 head of 2026-12-29), from `5a3b1433d`: 161 commits with 38 numbered security fixes
  (ANT-2026). What they change for you:
  * Security: stricter handling of what peers send (unsolicited blocks, request queue sizes, data that arrives while
    files are checked), of SSL torrent certificates, UPnP devices, SOCKS5 logins, DHT items and symbolic links in
    torrents. At most 500 trackers are loaded per torrent. Torrents made to contain many files with the same name, or
    with colliding name hashes, load without using excessive processor time.
  * I2P: incoming connections and the SAM session recover after the I2P router restarts, two peers that connect to
    each other at the same moment keep one connection, and destinations are looked up only when connecting.
  * BitTorrent v2 and hybrid torrents: no more failures when a piece fails twice, and no endless hash requests.
  * uTP: receive windows fit the UDP socket's real buffer; better retransmission and selective acknowledgements.
  * Storage: `move_storage` to the same folder works, and moving or renaming is safe with symbolic links.
  * macOS: trusted root certificates come from the system keychain. Programs link the `Security` framework.
* Security: threads may call `pop_alerts` on one session at the same time. One could read alerts that the other had
  just freed, which crashed the program.
* `remove_torrent` refuses a handle of another session. It removed this session's torrent of the same info hash, and
  with `DELETE_FILES` deleted the files of the other session. It waits for the session now.
* `TorrentHandle::in_session` asks the session, so it is false as soon as a torrent is removed. It returned
  `is_valid`, which can stay true for a while. It blocks, as in libtorrent.
* Bad arguments no longer reach libtorrent's unchecked code: `prioritize_pieces` with too many entries, priorities
  above 7, unknown `move_storage` modes, an empty name in `rename_file`, `add_piece` with a wrong index or length, and
  `map_block`, `map_file`, `piece_size` and `hash_for_piece` outside the torrent. `map_block` returns every slice; it
  stopped at 64.
* Peer class filters apply to the socket type you name: uTP, SSL over TCP and SSL over uTP were mixed up.
* Behaviour change: `add_tracker` and `replace_trackers` return an error for a URL that libtorrent would not announce
  to, such as one with unencoded characters, or `wss://` without the `webtorrent` feature. The paths of web
  seeds are encoded.
* Behaviour change: IP, port and peer class filter ranges whose ends are reversed are errors. A reversed range
  blocked every address above its first end, or corrupted the filter. The session's filters also refuse ranges
  that mix IPv4 and IPv6.
* Behaviour change: the `salt` of the `DhtPut` and `DhtMutableItem` alerts is a `Vec<u8>`, and hex in `Alert::fields`.
  As a `String` it lost everything after a zero byte, and `dht_get_mutable_item` never found such items.
* Behaviour change: `prioritize_pieces` is an error while the torrent has no metadata, also with an empty list.
  Tracker tiers above 255 count as 255 instead of starting again at 0.
* A `TorrentHandle` keeps its hash after its torrent is gone, so maps still find it. `Entry` implements `Hash`.
* Behaviour change: DHT items over 1000 bytes and salts over 64 bytes are errors instead of puts that never succeed.
* `add_piece` never overwrites a block that was already downloaded; libtorrent ignores `overwrite` now.
* Docs: autosave resume data with `save_resume_data(ResumeDataFlags::ONLY_IF_MODIFIED)`, which does not block, with
  an example; `need_save_resume_data` says why it blocks.
* Keep CI, dependency audits and fuzz checks running on the renamed master branch.
* Fix the optional WebTorrent build by linking libdatachannel and its static dependencies.
* Verify the test inventory against jlibtorrent 2.1.3.6 (unreleased) in CI and exercise WSS tracker announces on loopback,
  settings defaults and chaining, session overrides, SHA-256 boundaries, and bencoded dictionary edits.

## 0.2.1 (2026-12-13), Windows (MSVC) build fixed

* Windows (MSVC) builds: `frostwire-rlibtorrent-sys` no longer hands CMake the verbatim `\\?\C:\...` path that
  `fs::canonicalize` returns on Windows, which made MSBuild fail to open every libtorrent source file (error C1083).
  The build script also builds the Release configuration under multi-config generators (Visual Studio), links
  OpenSSL by its MSVC file name (`libssl.lib`, `libcrypto.lib`, from FindOpenSSL's `SSL_EAY_RELEASE` and
  `LIB_EAY_RELEASE`) and links `advapi32` and `user32` for a static OpenSSL.
* CI: a Windows x86_64 job (MSVC, Boost and OpenSSL from vcpkg, triplet `x64-windows-static-md`) builds and tests
  the workspace and builds the examples, so the Windows build cannot break unnoticed again.

## 0.2.0 (2026-12-05), matches jlibtorrent 2.1.3.2

Both packages (`frostwire-rlibtorrent-sys` and `frostwire-rlibtorrent`) move from 0.1.0 to 0.2.0: the new API is a
minor bump before 1.0, and the bundled libtorrent changed.

* libtorrent `5a3b1433d` (RC_2_1 head after v2.1.3, the revision jlibtorrent 2.1.3.2 pins), bundled in
  `frostwire-rlibtorrent-sys`.
* Per-torrent control of the peer networks (arvidn/libtorrent#9259): `PeerNetworks` (`Auto`, `I2pOnly`,
  `ClearnetOnly`, `Mixed`) over `TorrentFlags::ALLOW_I2P_PEERS` and `ALLOW_CLEARNET_PEERS`, chosen when the torrent is
  added (`AddTorrentParams::set_peer_networks`, `peer_networks`), saved in resume data, same API as jlibtorrent's
  `PeerNetworks`. `examples/i2p.rs` shows the SAM bridge settings, an I2P-only torrent and the I2P peer helpers.
* I2P: typed settings, I2P peer helpers (`PeerInfo` I2P address, `TorrentHandle::connect_peer` to a destination).
* Parity with jlibtorrent: the ledger (`docs/PARITY.md`) has no open row. New: `IpFilter`, `ProxyType`, scrape totals,
  `EnumNet`, BEP 33 bloom filters, peer classes, DHT helpers (get/put of immutable and mutable items, get peers),
  saved state as `Entry`, `TorrentHandle` id/equality/flag helpers, `TorrentInfo` collections and similar torrents.
* Runnable examples for every area (`rlibtorrent/examples/README.md`): create torrents (v1, v2, hybrid), download,
  monitor alerts, piece priorities, save and resume a session, DHT announce and items, mutable torrents, web seeds,
  I2P, IP filter.
* Gates: 100% documentation coverage, dependency policy (`deny.toml`, audit workflow), line coverage floor 90.

## 0.1.0

First crates.io release (libtorrent 2.1.3).
