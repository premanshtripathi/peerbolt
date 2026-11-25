//! Decoupled atomic telemetry counters and 10 Hz progress ticker.
//!
//! Defined in `docs/PLAN_V2.md` (§9.2).

use crossbeam_utils::CachePadded;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// High-level session lifecycle state for telemetry reporting (§6.5, §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    /// Peer discovery and candidate gathering.
    Discover,
    /// Connection racing and socket setup.
    Connect,
    /// Noise handshake and SAS authentication.
    Handshake,
    /// Offer negotiation and space preflight.
    Offer,
    /// Manifest exchange and sink preparation.
    Manifest,
    /// Active bulk segment and pack streaming.
    Stream,
    /// Integrity verification and journal finalization.
    Verify,
    /// Clean terminal completion.
    Finish,
    /// Transfer paused by user or policy.
    Paused,
    /// Transient connection loss; re-connecting.
    Reconnecting,
    /// Explicitly cancelled.
    Cancelled,
    /// Terminal failure.
    Failed,
}

/// 10 Hz telemetry progress snapshot emitted for UI presentation (§9.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressTick {
    /// Local numeric session handle.
    pub session: u32,
    /// Current session lifecycle state.
    pub state: SessionState,
    /// Total bytes acknowledged durable or transmitted so far.
    pub bytes_done: u64,
    /// Total estimated or authoritative transfer bytes.
    pub bytes_total: u64,
    /// Whether the total bytes/files are final (`false` during scanning).
    pub total_is_final: bool,
    /// Count of fully completed and verified files.
    pub files_done: u32,
    /// Count of total files.
    pub files_total: u32,
    /// Instantaneous speed in bits per second (EMA alpha = 0.2 at 10 Hz).
    pub speed_bps: u64,
    /// Estimated time to completion in seconds (EMA alpha = 0.05, `None` for first 2s).
    pub eta_seconds: Option<u32>,
}

struct EmaState {
    instant_bps: f64,
    eta_bps: f64,
    last_bytes: u64,
    tick_count: u32,
}

/// Callback invoked on session lifecycle state transitions.
pub type StateChangeCallback = Arc<dyn Fn(SessionState) + Send + Sync>;

/// Lock-free cache-padded telemetry counters supporting up to 16 parallel connections (§9.2).
pub struct TransferTelemetry {
    conn_bytes: [CachePadded<AtomicU64>; 16],
    files_done: AtomicU32,
    files_total: AtomicU32,
    bytes_total: AtomicU64,
    ema: Mutex<EmaState>,
    state: Mutex<SessionState>,
    state_callback: Mutex<Option<StateChangeCallback>>,
}

impl Default for TransferTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferTelemetry {
    /// Creates a new `TransferTelemetry` instance.
    #[must_use]
    pub fn new() -> Self {
        Self {
            conn_bytes: [(); 16].map(|_| CachePadded::new(AtomicU64::new(0))),
            files_done: AtomicU32::new(0),
            files_total: AtomicU32::new(0),
            bytes_total: AtomicU64::new(0),
            ema: Mutex::new(EmaState {
                instant_bps: 0.0,
                eta_bps: 0.0,
                last_bytes: 0,
                tick_count: 0,
            }),
            state: Mutex::new(SessionState::Stream),
            state_callback: Mutex::new(None),
        }
    }

    /// Updates the session lifecycle state and fires the state callback if registered.
    pub fn set_state(&self, state: SessionState) {
        *self.state.lock().unwrap() = state;
        let cb = self.state_callback.lock().unwrap().clone();
        if let Some(cb) = cb {
            cb(state);
        }
    }

    /// Returns the current session lifecycle state.
    pub fn state(&self) -> SessionState {
        *self.state.lock().unwrap()
    }

    /// Registers a callback to be invoked on session lifecycle state transitions.
    pub fn set_state_callback(&self, cb: StateChangeCallback) {
        *self.state_callback.lock().unwrap() = Some(cb);
    }

    /// Increments the transferred bytes for connection `conn_id` (zero-lock hot path, §9.2).
    #[inline]
    pub fn add_bytes(&self, conn_id: usize, bytes: u64) {
        self.conn_bytes[conn_id % 16].fetch_add(bytes, Ordering::Relaxed);
    }

    /// Increments the completed files counter.
    #[inline]
    pub fn inc_files_done(&self) {
        self.files_done.fetch_add(1, Ordering::Relaxed);
    }

    /// Sets the total count of files in the transfer.
    pub fn set_files_total(&self, total: u32) {
        self.files_total.store(total, Ordering::Relaxed);
    }

    /// Sets the total byte estimate or final total for the transfer.
    pub fn set_bytes_total(&self, total: u64) {
        self.bytes_total.store(total, Ordering::Relaxed);
    }

    /// Computes the aggregate sum of bytes across all 16 cache-padded connection slots.
    #[must_use]
    pub fn bytes_done(&self) -> u64 {
        let mut sum = 0u64;
        for c in &self.conn_bytes {
            sum = sum.saturating_add(c.load(Ordering::Relaxed));
        }
        sum
    }

    /// Completed file count.
    #[must_use]
    pub fn files_done(&self) -> u32 {
        self.files_done.load(Ordering::Relaxed)
    }

    /// Total file count.
    #[must_use]
    pub fn files_total(&self) -> u32 {
        self.files_total.load(Ordering::Relaxed)
    }

    /// Total bytes.
    #[must_use]
    pub fn bytes_total(&self) -> u64 {
        self.bytes_total.load(Ordering::Relaxed)
    }

    /// Executes a 10 Hz ticker step, recalculating dual EMAs and generating a `ProgressTick`.
    pub fn tick(&self, session: u32, state: SessionState, total_is_final: bool) -> ProgressTick {
        let current_bytes = self.bytes_done();
        let total_bytes = self.bytes_total();
        let f_done = self.files_done();
        let f_total = self.files_total();

        let mut ema = self.ema.lock().unwrap();
        let delta_bytes = current_bytes.saturating_sub(ema.last_bytes);
        ema.last_bytes = current_bytes;
        ema.tick_count = ema.tick_count.saturating_add(1);

        // At 10 Hz (100 ms period), instantaneous speed = delta_bytes * 8 * 10 bps
        let raw_bps = (delta_bytes as f64) * 80.0;

        // Dual Exponential Moving Averages (§9.2):
        // 1. Instantaneous speed (alpha = 0.2)
        if ema.tick_count == 1 {
            ema.instant_bps = raw_bps;
            ema.eta_bps = raw_bps;
        } else {
            ema.instant_bps = 0.08 * raw_bps + 0.92 * ema.instant_bps;
            ema.eta_bps = 0.05 * raw_bps + 0.95 * ema.eta_bps;
        }

        // ETA calculation: slower EMA (alpha = 0.05); None for the first 2s (20 ticks)
        let eta_seconds =
            if ema.tick_count >= 20 && ema.eta_bps > 1000.0 && total_bytes > current_bytes {
                let remaining_bits = (total_bytes - current_bytes) as f64 * 8.0;
                let secs = (remaining_bits / ema.eta_bps).ceil();
                if secs <= u32::MAX as f64 {
                    Some(secs as u32)
                } else {
                    None
                }
            } else {
                None
            };

        ProgressTick {
            session,
            state,
            bytes_done: current_bytes,
            bytes_total: total_bytes,
            total_is_final,
            files_done: f_done,
            files_total: f_total,
            speed_bps: ema.instant_bps.round() as u64,
            eta_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_telemetry_cache_padded_hot_path_and_tick() {
        let telem = TransferTelemetry::new();
        telem.set_files_total(10);
        telem.set_bytes_total(10_000_000);

        // Simulate transfers across multiple connections
        telem.add_bytes(0, 100_000);
        telem.add_bytes(1, 150_000);
        telem.add_bytes(2, 50_000);
        assert_eq!(telem.bytes_done(), 300_000);

        let tick1 = telem.tick(1, SessionState::Stream, true);
        assert_eq!(tick1.bytes_done, 300_000);
        assert_eq!(tick1.bytes_total, 10_000_000);
        assert_eq!(tick1.eta_seconds, None); // First 20 ticks return None

        // Simulate 20 ticks
        for _ in 0..20 {
            telem.add_bytes(0, 100_000); // 100 KB per 100 ms = 1 MB/s = 8 Mbps
            telem.tick(1, SessionState::Stream, true);
        }

        let tick21 = telem.tick(1, SessionState::Stream, true);
        assert!(tick21.eta_seconds.is_some());
        assert!(tick21.speed_bps > 0);
    }
}
