//! Session statistics metrics (jlibtorrent `StatsMetric`, `LibTorrent.sessionStatsMetrics`).
//!
//! A `SessionStats` alert carries the counters in an array; metric `m` lives at `counters[m.value_index]`.
//!
//! ```
//! let idx = rlibtorrent::stats::find_idx("net.sent_bytes").expect("known metric");
//! assert!(rlibtorrent::stats::metrics().iter().any(|m| m.value_index == idx));
//! ```

use crate::ffi_util::borrow_string;
use rlibtorrent_sys as sys;

/// Whether a metric only grows or can go up and down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricType {
    /// Monotonically increasing.
    Counter,
    /// A level that can change both ways.
    Gauge,
}

/// One session statistics metric.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsMetric {
    /// libtorrent's name, e.g. `net.sent_bytes`.
    pub name: String,
    /// Counter or gauge.
    pub kind: MetricType,
    /// Index of this metric in the counters of a `SessionStats` alert.
    pub value_index: usize,
}

/// All metrics, with the index of each in the counters of a `SessionStats` alert.
pub fn metrics() -> Vec<StatsMetric> {
    // SAFETY: plain queries; names are static C strings.
    unsafe {
        (0..sys::rlt_stats_metric_count())
            .map(|i| StatsMetric {
                name: borrow_string(sys::rlt_stats_metric_name(i)),
                kind: if sys::rlt_stats_metric_type(i) == 0 {
                    MetricType::Counter
                } else {
                    MetricType::Gauge
                },
                value_index: usize::try_from(sys::rlt_stats_metric_value_index(i)).unwrap_or(0),
            })
            .collect()
    }
}

/// The counters index of a metric by name.
pub fn find_idx(name: &str) -> Option<usize> {
    let c = crate::ffi_util::cstring(name).ok()?;
    // SAFETY: c is a valid C string for the call.
    let i = unsafe { sys::rlt_stats_find_idx(c.as_ptr()) };
    usize::try_from(i).ok()
}

macro_rules! metric_names {
    ($($c:ident = $n:expr),* $(,)?) => { $(
        /// Name of a session statistics metric.
        pub const $c: &str = $n;
    )* };
}

metric_names! {
    DHT_NODES_GAUGE_NAME = "dht.dht_nodes",
    FILE_POOL_HITS_COUNTER_NAME = "disk.file_pool_hits",
    FILE_POOL_MISSES_COUNTER_NAME = "disk.file_pool_misses",
    FILE_POOL_RACE_COUNTER_NAME = "disk.file_pool_race",
    FILE_POOL_SIZE_GAUGE_NAME = "disk.file_pool_size",
    FILE_POOL_THREAD_STALL_COUNTER_NAME = "disk.file_pool_thread_stall",
    NET_RECV_BYTES_COUNTER_NAME = "net.recv_bytes",
    NET_RECV_IP_OVERHEAD_BYTES_COUNTER_NAME = "net.recv_ip_overhead_bytes",
    NET_RECV_PAYLOAD_BYTES_COUNTER_NAME = "net.recv_payload_bytes",
    NET_SENT_BYTES_COUNTER_NAME = "net.sent_bytes",
    NET_SENT_IP_OVERHEAD_BYTES_COUNTER_NAME = "net.sent_ip_overhead_bytes",
    NET_SENT_PAYLOAD_BYTES_COUNTER_NAME = "net.sent_payload_bytes",
}
