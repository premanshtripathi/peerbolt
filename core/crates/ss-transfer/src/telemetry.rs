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
    /// Instantaneous aggregate speed in bits per second (per-stream continuous-time EMA,
    /// `tau = 1.2s` over `UnitCommit`-confirmed goodput with bounded stall-decay; #22c/#41b).
    pub speed_bps: u64,
    /// Estimated time to completion in seconds (per-stream continuous-time EMA, `tau = 2.0s`;
    /// `None` during the initial 2 s warmup).
    pub eta_seconds: Option<u32>,
}

struct EmaState {
    instant_bps: f64,
    eta_bps: f64,
    last_bytes: u64,
    tick_count: u32,
    slot_last_bytes: [u64; 16],
    slot_ticks_since_progress: [u32; 16],
    slot_last_interval_ticks: [u32; 16],
    slot_bps: [f64; 16],
    slot_eta_bps: [f64; 16],
    slot_has_progress: [bool; 16],
}

/// Callback invoked on session lifecycle state transitions.
pub type StateChangeCallback = Arc<dyn Fn(SessionState) + Send + Sync>;

/// Lock-free cache-padded telemetry counters supporting up to 16 parallel connections (§9.2).
pub struct TransferTelemetry {
    conn_bytes: [CachePadded<AtomicU64>; 16],
    files_done: AtomicU32,
    files_total: AtomicU32,
    bytes_total: AtomicU64,
    current_speed_bps: AtomicU64,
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
            current_speed_bps: AtomicU64::new(0),
            ema: Mutex::new(EmaState {
                instant_bps: 0.0,
                eta_bps: 0.0,
                last_bytes: 0,
                tick_count: 0,
                slot_last_bytes: [0; 16],
                slot_ticks_since_progress: [0; 16],
                slot_last_interval_ticks: [0; 16],
                slot_bps: [0.0; 16],
                slot_eta_bps: [0.0; 16],
                slot_has_progress: [false; 16],
            }),
            state: Mutex::new(SessionState::Stream),
            state_callback: Mutex::new(None),
        }
    }

    /// Updates the session lifecycle state and fires the state callback if registered.
    pub fn set_state(&self, state: SessionState) {
        *self.state.lock().unwrap() = state;
        if state == SessionState::Stream {
            // Reset per-stream inter-commit elapsed timers when active streaming starts/resumes
            // so Offer/Manifest wait time never skews initial confirmed rate (#22c).
            let mut ema = self.ema.lock().unwrap();
            ema.slot_ticks_since_progress = [0; 16];
        }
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

    /// Subtracts bytes for connection `conn_id` (saturating at zero), e.g., when a corrupted
    /// segment is discarded on `SEGMENT_NACK` so retried bytes are never double-counted (#22c).
    #[inline]
    pub fn sub_bytes(&self, conn_id: usize, bytes: u64) {
        let slot = &self.conn_bytes[conn_id % 16];
        let mut cur = slot.load(Ordering::Relaxed);
        while let Err(next) = slot.compare_exchange_weak(
            cur,
            cur.saturating_sub(bytes),
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            cur = next;
        }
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

    /// Most recently ticked aggregate speed in **bits per second** (zero-lock read, #20/#21).
    #[must_use]
    #[inline]
    pub fn current_speed_bps(&self) -> u64 {
        self.current_speed_bps.load(Ordering::Relaxed)
    }

    /// Most recently ticked aggregate goodput in **bytes per second** for compression gating (#20).
    #[must_use]
    #[inline]
    pub fn current_goodput_bytes_per_sec(&self) -> u64 {
        self.current_speed_bps.load(Ordering::Relaxed) / 8
    }

    /// Executes a 10 Hz ticker step, recalculating per-stream time-normalized EMAs and
    /// generating a `ProgressTick` (§9.2, #22c).
    pub fn tick(&self, session: u32, state: SessionState, total_is_final: bool) -> ProgressTick {
        let mut slot_bytes = [0u64; 16];
        let mut current_bytes = 0u64;
        for (i, c) in self.conn_bytes.iter().enumerate() {
            let v = c.load(Ordering::Relaxed);
            slot_bytes[i] = v;
            current_bytes = current_bytes.saturating_add(v);
        }
        let total_bytes = self.bytes_total();
        let f_done = self.files_done();
        let f_total = self.files_total();
        let internal_state = self.state();

        let mut ema = self.ema.lock().unwrap();
        ema.last_bytes = current_bytes;

        if internal_state == SessionState::Stream {
            ema.tick_count = ema.tick_count.saturating_add(1);

            for (i, &cur) in slot_bytes.iter().enumerate() {
                let prev = ema.slot_last_bytes[i];
                ema.slot_ticks_since_progress[i] =
                    ema.slot_ticks_since_progress[i].saturating_add(1);

                if cur > prev {
                    let delta = cur - prev;
                    let elapsed_ticks = ema.slot_ticks_since_progress[i].max(1);
                    let dt_secs = elapsed_ticks as f64 * 0.1;
                    let raw_bps = (delta as f64) * 8.0 / dt_secs;

                    if !ema.slot_has_progress[i] {
                        ema.slot_bps[i] = raw_bps;
                        ema.slot_eta_bps[i] = raw_bps;
                        ema.slot_has_progress[i] = true;
                    } else {
                        // Continuous-time equivalent of 10 Hz alpha=0.08 (tau=1.2s) and
                        // alpha=0.05 (tau=2.0s) so slow UnitCommit intervals and 10 Hz ticks
                        // share identical smoothing dynamics without clustering spikes (#22c).
                        let alpha_inst = 1.0 - (-dt_secs / 1.2).exp();
                        let alpha_eta = 1.0 - (-dt_secs / 2.0).exp();
                        ema.slot_bps[i] =
                            alpha_inst * raw_bps + (1.0 - alpha_inst) * ema.slot_bps[i];
                        ema.slot_eta_bps[i] =
                            alpha_eta * raw_bps + (1.0 - alpha_eta) * ema.slot_eta_bps[i];
                    }

                    ema.slot_last_bytes[i] = cur;
                    ema.slot_last_interval_ticks[i] = elapsed_ticks;
                    ema.slot_ticks_since_progress[i] = 0;
                } else if cur < prev {
                    // Corrupted segment rollback (SEGMENT_NACK): keep timer running so retry
                    // wall-time is honestly accounted for.
                    ema.slot_last_bytes[i] = cur;
                } else if ema.slot_has_progress[i] {
                    // Hold steady inside bounded inter-commit grace window (2.0s..10.0s);
                    // decay smoothly on genuine stalls.
                    let grace_ticks =
                        ((ema.slot_last_interval_ticks[i] as f64) * 2.5).clamp(20.0, 100.0) as u32;
                    if ema.slot_ticks_since_progress[i] > grace_ticks {
                        ema.slot_bps[i] *= 0.85;
                        ema.slot_eta_bps[i] *= 0.90;
                        if ema.slot_bps[i] < 100.0 {
                            ema.slot_bps[i] = 0.0;
                        }
                        if ema.slot_eta_bps[i] < 100.0 {
                            ema.slot_eta_bps[i] = 0.0;
                        }
                    }
                }
            }

            ema.instant_bps = ema.slot_bps.iter().sum();
            ema.eta_bps = ema.slot_eta_bps.iter().sum();
        }

        // ETA calculation: slower EMA (tau = 2.0s); None for the first 2s (20 ticks)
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

        let speed_bps = ema.instant_bps.round() as u64;
        self.current_speed_bps.store(speed_bps, Ordering::Relaxed);

        ProgressTick {
            session,
            state,
            bytes_done: current_bytes,
            bytes_total: total_bytes,
            total_is_final,
            files_done: f_done,
            files_total: f_total,
            speed_bps,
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

    #[test]
    fn test_inter_commit_rate_no_multi_stream_spike_and_stall_decay() {
        let telem = TransferTelemetry::new();
        telem.set_bytes_total(64 * 1024 * 1024);

        // Simulate 10 seconds spent waiting in Offer before Stream begins
        telem.set_state(SessionState::Offer);
        for _ in 0..100 {
            let t = telem.tick(1, SessionState::Offer, true);
            assert_eq!(t.speed_bps, 0);
        }

        // Enter Stream: 3 parallel streams on a ~3.6 MB/s 2.4 GHz link committing
        // 8 MiB each in a cluster at ticks 65, 66, 67 (100 ms apart).
        telem.set_state(SessionState::Stream);
        let seg_len = 8 * 1024 * 1024u64;
        for tick_idx in 1..=67 {
            if tick_idx == 65 {
                telem.add_bytes(0, seg_len);
            } else if tick_idx == 66 {
                telem.add_bytes(1, seg_len);
            } else if tick_idx == 67 {
                telem.add_bytes(2, seg_len);
            }
            let snap = telem.tick(1, SessionState::Stream, true);
            if tick_idx == 67 {
                // True rate is 24 MiB / 6.6s ≈ 3.64 MB/s ≈ 30.5 Mbps.
                // Must NEVER spike to 8 MiB / 0.1s (671 Mbps).
                let mb_per_sec = snap.speed_bps as f64 / 8.0 / (1024.0 * 1024.0);
                assert!(
                    (3.2..=4.1).contains(&mb_per_sec),
                    "expected ~3.64 MB/s, got {mb_per_sec:.2} MB/s"
                );
            }
        }

        // Hold steady during grace window (40 idle ticks = 4.0s < 10.0s cap)
        let mut mid_bps = 0;
        for _ in 0..40 {
            mid_bps = telem.tick(1, SessionState::Stream, true).speed_bps;
        }
        assert!(
            mid_bps > 20_000_000,
            "speed should hold steady inside grace window"
        );

        // Sustained stall (150 more idle ticks = 15s past grace) must decay smoothly to ~0
        let mut stalled_bps = mid_bps;
        for _ in 0..150 {
            stalled_bps = telem.tick(1, SessionState::Stream, true).speed_bps;
        }
        assert!(
            stalled_bps < 100_000,
            "stalled speed should decay near zero, got {stalled_bps}"
        );
    }

    #[test]
    fn test_sub_bytes_rollback_prevents_double_count() {
        let telem = TransferTelemetry::new();
        telem.add_bytes(0, 4 * 1024 * 1024);
        let _ = telem.tick(1, SessionState::Stream, true);
        assert_eq!(telem.bytes_done(), 4 * 1024 * 1024);

        // Corrupt segment discarded on NACK, then cleanly retried
        telem.sub_bytes(0, 4 * 1024 * 1024);
        assert_eq!(telem.bytes_done(), 0);
        let _ = telem.tick(1, SessionState::Stream, true);

        // Saturating rollback below zero never underflows
        telem.sub_bytes(0, 1024);
        assert_eq!(telem.bytes_done(), 0);

        telem.add_bytes(0, 4 * 1024 * 1024);
        assert_eq!(telem.bytes_done(), 4 * 1024 * 1024);
    }

    #[test]
    fn test_current_speed_bps_updates_on_tick() {
        let telem = TransferTelemetry::new();
        assert_eq!(telem.current_speed_bps(), 0);
        assert_eq!(telem.current_goodput_bytes_per_sec(), 0);

        telem.set_bytes_total(10_000_000);
        telem.add_bytes(0, 1_000_000); // 1 MB in 100 ms = 10 MB/s = 80 Mbps
        let tick = telem.tick(1, SessionState::Stream, true);
        assert_eq!(telem.current_speed_bps(), tick.speed_bps);
        assert_eq!(telem.current_goodput_bytes_per_sec(), tick.speed_bps / 8);
        assert!(telem.current_goodput_bytes_per_sec() >= 9_000_000);
    }
}
