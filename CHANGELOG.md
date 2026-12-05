# Changelog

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
