// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Decoupled atomic telemetry counters and 10 Hz progress ticker.
//!
//! Defined in `docs/PLAN_V2.md` (§9.2).

use crossbeam_utils::CachePadded;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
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
    tick_count: u64,
    /// Aggregate confirmed-byte checkpoints `(tick_count, bytes_done)` seeded with `(0, cur)`
    /// on Stream entry so pipelined 8 MiB UnitCommit bursts and idle streams never double-count.
    history: VecDeque<(u64, u64)>,
    ticks_since_progress: u32,
    last_progress_gap_ticks: u32,
    max_recent_delta: u64,
    has_progress: bool,
}

/// Callback invoked on session lifecycle state transitions.
pub type StateChangeCallback = Arc<dyn Fn(SessionState) + Send + Sync>;

/// Per-stage bottleneck attribution summary computed from zero-alloc microsecond timers (#41c / B2).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct StageAttributionSummary {
    /// `"sender"` or `"receiver"`.
    pub role: String,
    /// Primary classified bottleneck: `"network"`, `"sender_cpu"`, `"receiver_cpu"`,
    /// `"receiver_disk"`, `"peer"`, or `"balanced"`.
    pub bottleneck: String,
    /// Percentage of accumulated stage time spent in each stage (0.0..=100.0).
    pub stage_pct: BTreeMap<String, f32>,
    /// Total accumulated stage time across workers in milliseconds.
    pub total_stage_ms: u64,
}

/// Zero-allocation lock-free microsecond stage accumulators (#41c / B2).
#[derive(Default)]
pub struct StageTimers {
    // Sender stages
    read_us: AtomicU64,
    compress_us: AtomicU64,
    encrypt_send_us: AtomicU64,
    ack_wait_us: AtomicU64,
    // Receiver stages
    recv_wait_us: AtomicU64,
    decrypt_us: AtomicU64,
    hash_us: AtomicU64,
    write_us: AtomicU64,
    journal_fsync_us: AtomicU64,
    commit_send_us: AtomicU64,
}

impl StageTimers {
    /// Accumulates sender source-read microseconds.
    #[inline]
    pub fn add_read_us(&self, us: u64) {
        self.read_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates sender Zstd compression microseconds.
    #[inline]
    pub fn add_compress_us(&self, us: u64) {
        self.compress_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates sender Noise encryption and socket write microseconds.
    #[inline]
    pub fn add_encrypt_send_us(&self, us: u64) {
        self.encrypt_send_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates sender wait time for receiver `UNIT_COMMIT` ACKs in microseconds.
    #[inline]
    pub fn add_ack_wait_us(&self, us: u64) {
        self.ack_wait_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver socket read and Noise decrypt wait microseconds.
    #[inline]
    pub fn add_recv_wait_us(&self, us: u64) {
        self.recv_wait_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver payload decompression microseconds.
    #[inline]
    pub fn add_decrypt_us(&self, us: u64) {
        self.decrypt_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver BLAKE3 verification microseconds.
    #[inline]
    pub fn add_hash_us(&self, us: u64) {
        self.hash_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver positional disk write microseconds.
    #[inline]
    pub fn add_write_us(&self, us: u64) {
        self.write_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver group-commit journal and `sync_data` microseconds.
    #[inline]
    pub fn add_journal_fsync_us(&self, us: u64) {
        self.journal_fsync_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Accumulates receiver `UNIT_COMMIT` frame send microseconds.
    #[inline]
    pub fn add_commit_send_us(&self, us: u64) {
        self.commit_send_us.fetch_add(us, Ordering::Relaxed);
    }

    /// Produces a normalized sender-side stage attribution summary.
    #[must_use]
    pub fn summarize_sender(&self) -> Option<StageAttributionSummary> {
        let read = self.read_us.load(Ordering::Relaxed);
        let compress = self.compress_us.load(Ordering::Relaxed);
        let encrypt_send = self.encrypt_send_us.load(Ordering::Relaxed);
        let ack_wait = self.ack_wait_us.load(Ordering::Relaxed);
        let total = read + compress + encrypt_send + ack_wait;
        if total == 0 {
            return None;
        }
        let pct = |v: u64| ((v as f64 / total as f64) * 1000.0).round() as f32 / 10.0;
        let read_p = pct(read);
        let comp_p = pct(compress);
        let send_p = pct(encrypt_send);
        let ack_p = pct(ack_wait);

        let bottleneck = if send_p >= 45.0 {
            "network"
        } else if ack_p >= 45.0 {
            "peer"
        } else if comp_p + read_p >= 45.0 {
            "sender_cpu"
        } else {
            "balanced"
        };

        let mut stage_pct = BTreeMap::new();
        stage_pct.insert("read".into(), read_p);
        stage_pct.insert("compress".into(), comp_p);
        stage_pct.insert("encrypt_send".into(), send_p);
        stage_pct.insert("ack_wait".into(), ack_p);

        Some(StageAttributionSummary {
            role: "sender".into(),
            bottleneck: bottleneck.into(),
            stage_pct,
            total_stage_ms: total / 1000,
        })
    }

    /// Produces a normalized receiver-side stage attribution summary.
    #[must_use]
    pub fn summarize_receiver(&self) -> Option<StageAttributionSummary> {
        let recv_wait = self.recv_wait_us.load(Ordering::Relaxed);
        let decrypt = self.decrypt_us.load(Ordering::Relaxed);
        let hash = self.hash_us.load(Ordering::Relaxed);
        let write = self.write_us.load(Ordering::Relaxed);
        let fsync = self.journal_fsync_us.load(Ordering::Relaxed);
        let commit_send = self.commit_send_us.load(Ordering::Relaxed);
        let total = recv_wait + decrypt + hash + write + fsync + commit_send;
        if total == 0 {
            return None;
        }
        let pct = |v: u64| ((v as f64 / total as f64) * 1000.0).round() as f32 / 10.0;
        let recv_p = pct(recv_wait);
        let dec_p = pct(decrypt);
        let hash_p = pct(hash);
        let write_p = pct(write);
        let fsync_p = pct(fsync);
        let commit_p = pct(commit_send);

        let bottleneck = if recv_p + commit_p >= 45.0 {
            "network"
        } else if write_p + fsync_p >= 40.0 {
            "receiver_disk"
        } else if dec_p + hash_p >= 40.0 {
            "receiver_cpu"
        } else {
            "balanced"
        };

        let mut stage_pct = BTreeMap::new();
        stage_pct.insert("recv_wait".into(), recv_p);
        stage_pct.insert("decrypt".into(), dec_p);
        stage_pct.insert("hash".into(), hash_p);
        stage_pct.insert("write".into(), write_p);
        stage_pct.insert("journal_fsync".into(), fsync_p);
        stage_pct.insert("commit_send".into(), commit_p);

        Some(StageAttributionSummary {
            role: "receiver".into(),
            bottleneck: bottleneck.into(),
            stage_pct,
            total_stage_ms: total / 1000,
        })
    }
}

/// Lock-free cache-padded telemetry counters supporting up to 16 parallel connections (§9.2).
pub struct TransferTelemetry {
    conn_bytes: [CachePadded<AtomicU64>; 16],
    files_done: AtomicU32,
    files_total: AtomicU32,
    bytes_total: AtomicU64,
    current_speed_bps: AtomicU64,
    stage_timers: StageTimers,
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
            stage_timers: StageTimers::default(),
            ema: Mutex::new(EmaState {
                instant_bps: 0.0,
                eta_bps: 0.0,
                last_bytes: 0,
                tick_count: 0,
                history: VecDeque::from([(0, 0)]),
                ticks_since_progress: 0,
                last_progress_gap_ticks: 0,
                max_recent_delta: 0,
                has_progress: false,
            }),
            state: Mutex::new(SessionState::Stream),
            state_callback: Mutex::new(None),
        }
    }

    /// Updates the session lifecycle state and fires the state callback if registered.
    pub fn set_state(&self, state: SessionState) {
        *self.state.lock().unwrap() = state;
        if state == SessionState::Stream {
            // Reset aggregate streaming window on Stream entry/resume so Offer/Manifest wait time
            // or reconnect pauses never skew confirmed throughput (#22c).
            let mut ema = self.ema.lock().unwrap();
            let cur = ema.last_bytes;
            ema.tick_count = 0;
            ema.history.clear();
            ema.history.push_back((0, cur));
            ema.ticks_since_progress = 0;
            ema.last_progress_gap_ticks = 0;
            ema.has_progress = false;
            ema.instant_bps = 0.0;
            ema.eta_bps = 0.0;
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

    /// Access zero-alloc per-stage bottleneck timers (#41c / B2).
    #[must_use]
    #[inline]
    pub fn stage_timers(&self) -> &StageTimers {
        &self.stage_timers
    }

    /// Executes a 10 Hz ticker step, computing aggregate sliding-window throughput
    /// anchored on actual progress checkpoints and generating a `ProgressTick` (§9.2, #22c).
    pub fn tick(&self, session: u32, state: SessionState, total_is_final: bool) -> ProgressTick {
        let mut current_bytes = 0u64;
        for c in &self.conn_bytes {
            current_bytes = current_bytes.saturating_add(c.load(Ordering::Relaxed));
        }
        let total_bytes = self.bytes_total();
        let f_done = self.files_done();
        let f_total = self.files_total();
        let internal_state = self.state();

        let mut ema = self.ema.lock().unwrap();
        let prev_bytes = ema.last_bytes;
        ema.last_bytes = current_bytes;

        if internal_state == SessionState::Stream {
            ema.tick_count = ema.tick_count.saturating_add(1);
            ema.ticks_since_progress = ema.ticks_since_progress.saturating_add(1);

            if current_bytes > prev_bytes {
                let delta = current_bytes - prev_bytes;
                if delta > ema.max_recent_delta {
                    ema.max_recent_delta = delta;
                }
                let is_coarse = ema.max_recent_delta >= 2 * 1024 * 1024;
                // Coarse 8 MiB UnitCommit senders use a >= 5.0 s aggregate window so pipelined
                // multi-stream ACK clusters never inflate speed; smooth 512 KiB chunk receivers
                // use a responsive 1.5 s window.
                let window_ticks: u64 = if is_coarse { 50 } else { 15 };
                let tick_now = ema.tick_count;

                // Pick the newest checkpoint at least `window_ticks` old; fall back to Stream start.
                let mut anchor_idx = 0usize;
                for (idx, &(t, _)) in ema.history.iter().enumerate() {
                    if tick_now.saturating_sub(t) >= window_ticks {
                        anchor_idx = idx;
                    } else {
                        break;
                    }
                }
                let (anchor_tick, anchor_bytes) =
                    ema.history.get(anchor_idx).copied().unwrap_or((0, 0));

                let raw_window_dt = tick_now.saturating_sub(anchor_tick).max(1) as f64 * 0.1;
                // Coarse 8 MiB UnitCommit senders can receive the first 1-2 ACKs early while
                // TCP buffers fill; floor the initial-fill divisor at 2.0 s to prevent spikes.
                let window_dt_secs = if is_coarse && anchor_tick == 0 {
                    raw_window_dt.max(2.0)
                } else {
                    raw_window_dt
                };
                let window_dbytes = current_bytes.saturating_sub(anchor_bytes);
                let window_bps = (window_dbytes as f64) * 8.0 / window_dt_secs;

                let step_dt_secs = ema.ticks_since_progress.max(1) as f64 * 0.1;
                if !ema.has_progress || anchor_tick == 0 {
                    ema.instant_bps = window_bps;
                    ema.eta_bps = window_bps;
                    ema.has_progress = true;
                } else {
                    let tau_inst = if is_coarse { 2.0 } else { 0.8 };
                    let alpha_inst = 1.0 - (-step_dt_secs / tau_inst).exp();
                    let alpha_eta = 1.0 - (-step_dt_secs / 2.5).exp();
                    ema.instant_bps =
                        alpha_inst * window_bps + (1.0 - alpha_inst) * ema.instant_bps;
                    ema.eta_bps = alpha_eta * window_bps + (1.0 - alpha_eta) * ema.eta_bps;
                }

                // Prune checkpoints strictly older than the active anchor.
                if anchor_idx > 0 {
                    ema.history.drain(..anchor_idx);
                }
                ema.history.push_back((tick_now, current_bytes));
                while ema.history.len() > 512 {
                    ema.history.pop_front();
                }

                ema.last_progress_gap_ticks = ema.ticks_since_progress;
                ema.ticks_since_progress = 0;
            } else if current_bytes < prev_bytes {
                // Corrupted segment rollback (SEGMENT_NACK): clamp checkpoint history so retry
                // never double-counts rolled-back bytes, and keep timer running.
                for (_, b) in &mut ema.history {
                    if *b > current_bytes {
                        *b = current_bytes;
                    }
                }
            } else if ema.has_progress {
                let is_coarse = ema.max_recent_delta >= 2 * 1024 * 1024;
                let expected_commit_ticks = if is_coarse && ema.eta_bps > 1_000.0 {
                    ((8.0 * 1024.0 * 1024.0 * 8.0) / ema.eta_bps) * 10.0
                } else {
                    10.0
                };
                let grace_ticks = (expected_commit_ticks * 2.2)
                    .max(ema.last_progress_gap_ticks as f64 * 2.0)
                    .clamp(25.0, 90.0) as u32;
                if ema.ticks_since_progress > grace_ticks {
                    ema.instant_bps *= 0.85;
                    ema.eta_bps *= 0.90;
                    if ema.instant_bps < 100.0 {
                        ema.instant_bps = 0.0;
                    }
                    if ema.eta_bps < 100.0 {
                        ema.eta_bps = 0.0;
                    }
                }
            }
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

    #[test]
    fn test_pipelined_unit_commit_ack_burst_no_bloated_peak() {
        let telem = TransferTelemetry::new();
        telem.set_bytes_total(128 * 1024 * 1024);
        telem.set_state(SessionState::Stream);

        // Simulate a 3.5 MB/s Wi-Fi link with 3 parallel streams where pipelined 8 MiB
        // UnitCommits land in tight 200 ms bursts and streams go idle between bursts.
        let seg_len = 8 * 1024 * 1024u64;
        let commit_schedule: &[(u32, usize)] = &[
            (45, 0),
            (47, 1),
            (72, 2),
            (118, 0),
            (120, 0), // Pipelined ACK burst 200 ms apart on same stream
            (122, 1),
            (170, 2),
            (172, 0),
            (218, 1),
            (220, 2),
        ];

        let mut peak_mbps = 0.0f64;
        for tick_idx in 1..=230 {
            for &(t, cid) in commit_schedule {
                if t == tick_idx {
                    telem.add_bytes(cid, seg_len);
                }
            }
            let snap = telem.tick(1, SessionState::Stream, true);
            let mb_per_sec = snap.speed_bps as f64 / 8.0 / 1_000_000.0;
            if mb_per_sec > peak_mbps {
                peak_mbps = mb_per_sec;
            }
        }

        // True average is ~3.8 MB/s; peak must stay truthful (< 6.0 MB/s), never 17+ MB/s.
        assert!(
            (3.0..6.0).contains(&peak_mbps),
            "expected truthful sender peak in 3.0..6.0 MB/s, got {peak_mbps:.2} MB/s"
        );
    }

    #[test]
    fn test_stage_timers_bottleneck_classification() {
        let sender = StageTimers::default();
        assert!(sender.summarize_sender().is_none());
        sender.add_read_us(10_000);
        sender.add_compress_us(5_000);
        sender.add_encrypt_send_us(80_000);
        sender.add_ack_wait_us(5_000);
        let s = sender.summarize_sender().expect("sender summary");
        assert_eq!(s.role, "sender");
        assert_eq!(s.bottleneck, "network");
        assert_eq!(s.total_stage_ms, 100);
        assert_eq!(s.stage_pct.get("encrypt_send"), Some(&80.0));

        let recv = StageTimers::default();
        recv.add_recv_wait_us(15_000);
        recv.add_decrypt_us(5_000);
        recv.add_hash_us(10_000);
        recv.add_write_us(40_000);
        recv.add_journal_fsync_us(25_000);
        recv.add_commit_send_us(5_000);
        let r = recv.summarize_receiver().expect("receiver summary");
        assert_eq!(r.role, "receiver");
        assert_eq!(r.bottleneck, "receiver_disk");
        assert_eq!(r.stage_pct.get("write"), Some(&40.0));
        assert_eq!(r.stage_pct.get("journal_fsync"), Some(&25.0));
    }
}
