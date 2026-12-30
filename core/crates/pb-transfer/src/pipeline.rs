// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Multi-stream transfer session engine (Sender and Receiver pipelines).
//!
//! Defined in `docs/ARCHITECTURE.md`.

use futures_util::future::BoxFuture;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pb_crypto::hash::reference_or_folded_root;
use pb_proto::limits::SEGMENT_LEN;
use pb_proto::messages::{
    CollisionPolicy, DestinationInfo, Entry, EntryDisposition, EntryKind, Lane, ManifestAckPayload,
    ManifestEndPayload, Offer, OfferFeatures, OfferLimits, OfferReply, OfferReplyFeatures,
    PackDesc, PerEntryDisposition, SessionEndPayload, SkipReason,
};
use pb_proto::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
use pb_storage::journal::{
    compute_file_key, compute_pack_key, is_segment_complete, Journal, JournalRecord,
    JournalRecordType,
};
use pb_storage::sanitize::{CollisionResolver, SafeRelativePath, TargetOsProfile};
use pb_storage::scoped::open_storage_provider;
use pb_storage::sink::{DurabilityMode, FileSink, StorageProvider};
use pb_storage::source::{SourceReader, SourceScanResult};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Mutex, RwLock};

use crate::compress::{decompress_bounded, is_known_compressed_path, ReusableZstdCompressor};
use crate::error::TransferError;
use crate::scheduler::{
    thermal_pressure_level, AdaptiveParallelismController, DeviceMemoryTier, LinkClass,
    ParallelismAction, WorkQueue, WorkUnit, WorkUnitKey,
};
use crate::telemetry::{SessionState, StageAttributionSummary, TransferTelemetry};
use crate::wire::FramedRecordStream;

/// Async callback used by the sender to dial an additional authenticated data stream (#21).
pub type DialDataStreamFn<S> = Arc<
    dyn Fn(u8) -> BoxFuture<'static, Result<FramedRecordStream<S>, TransferError>> + Send + Sync,
>;

/// Callback invoked whenever the active parallel stream count changes (#21).
pub type ActiveConnsChangedFn = Arc<dyn Fn(u8) + Send + Sync>;

/// Optional runtime hooks enabling live `AdaptiveParallelismController` scaling on the sender (#21).
pub struct SenderAdaptiveHooks<S> {
    /// Detected link class governing scaling thresholds.
    pub link_class: LinkClass,
    /// Hard upper limit on concurrent data streams (`<= 16`).
    pub max_connections: u8,
    /// Baseline handshake RTT in milliseconds.
    pub baseline_rtt_ms: u32,
    /// Maximum unacknowledged segments pipelined per data stream (`1` on 2.4 GHz, `2` on fast links).
    pub max_pending_acks: usize,
    /// Evaluation interval for `AdaptiveParallelismController` (default 2 s).
    pub eval_interval: Duration,
    /// Backoff hold window after a scale-down or failed dial (default 10 s).
    pub hold_duration: Duration,
    /// Callback to dial a new authenticated `JoinData` stream for `conn_index`.
    pub dial_stream: Option<DialDataStreamFn<S>>,
    /// Callback notified when the live stream count increases or decreases.
    pub on_active_conns_changed: Option<ActiveConnsChangedFn>,
    /// Bypass process-wide CPU throttling (false in production; used by in-process loopback tests).
    pub ignore_cpu_pressure: bool,
}

impl<S> SenderAdaptiveHooks<S> {
    /// Builds default adaptive hooks for `link_class`.
    #[must_use]
    pub fn for_link(
        link_class: LinkClass,
        max_connections: u8,
        baseline_rtt_ms: u32,
        dial_stream: Option<DialDataStreamFn<S>>,
        on_active_conns_changed: Option<ActiveConnsChangedFn>,
    ) -> Self {
        let tier = DeviceMemoryTier::native();
        let max_pending_acks = tier.default_max_pending_acks(link_class);
        let max_cap = max_connections.min(tier.max_streams()).clamp(1, 16);
        Self {
            link_class,
            max_connections: max_cap,
            baseline_rtt_ms: baseline_rtt_ms.max(1),
            max_pending_acks,
            eval_interval: Duration::from_secs(2),
            hold_duration: Duration::from_secs(10),
            dial_stream,
            on_active_conns_changed,
            ignore_cpu_pressure: false,
        }
    }
}

/// Optional runtime hooks allowing the receiver to accept mid-transfer `JoinData` streams (#21).
pub struct ReceiverAdaptiveHooks<S> {
    /// Channel delivering newly authenticated `JoinData` streams after session start.
    pub extra_data_rx: tokio::sync::mpsc::Receiver<FramedRecordStream<S>>,
    /// Callback notified when the receiver's active stream count changes.
    pub on_active_conns_changed: Option<ActiveConnsChangedFn>,
}

/// Sampled process CPU metrics: aggregate CPU % and hottest-thread % for single-core saturation (#41e / A8).
#[derive(Clone, Copy, Debug, Default)]
struct CpuSample {
    total_percent: f32,
    max_thread_percent: f32,
}

struct ProcessCpuSampler {
    last_cpu_secs: Option<f64>,
    last_at: tokio::time::Instant,
    num_cpus: f64,
    #[cfg(any(target_os = "linux", target_os = "android"))]
    last_thread_ticks: HashMap<u64, u64>,
}

impl ProcessCpuSampler {
    fn new() -> Self {
        Self {
            last_cpu_secs: Self::read_self_cpu_secs(),
            last_at: tokio::time::Instant::now(),
            num_cpus: std::thread::available_parallelism()
                .map(|n| n.get() as f64)
                .unwrap_or(1.0)
                .max(1.0),
            #[cfg(any(target_os = "linux", target_os = "android"))]
            last_thread_ticks: Self::read_thread_ticks(),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn parse_proc_stat_ticks(raw: &str) -> Option<u64> {
        let rparen = raw.rfind(')')?;
        let rest = raw.get(rparen + 1..)?.trim();
        let mut fields = rest.split_whitespace();
        let utime: u64 = fields.nth(11)?.parse().ok()?;
        let stime: u64 = fields.next()?.parse().ok()?;
        Some(utime.saturating_add(stime))
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn read_self_cpu_secs() -> Option<f64> {
        let raw = std::fs::read_to_string("/proc/self/stat").ok()?;
        let ticks = Self::parse_proc_stat_ticks(&raw)?;
        // Standard Linux USER_HZ = 100 ticks/sec across x86_64/arm64 kernels.
        Some(ticks as f64 / 100.0)
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn read_thread_ticks() -> HashMap<u64, u64> {
        let mut out = HashMap::new();
        let Ok(entries) = std::fs::read_dir("/proc/self/task") else {
            return out;
        };
        for entry in entries.flatten().take(128) {
            let Ok(tid) = entry.file_name().to_string_lossy().parse::<u64>() else {
                continue;
            };
            if let Ok(raw) = std::fs::read_to_string(entry.path().join("stat")) {
                if let Some(ticks) = Self::parse_proc_stat_ticks(&raw) {
                    out.insert(tid, ticks);
                }
            }
        }
        out
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn read_self_cpu_secs() -> Option<f64> {
        #[repr(C)]
        #[derive(Default)]
        struct Timeval {
            tv_sec: i64,
            tv_usec: i32,
            _pad: i32,
        }
        #[repr(C)]
        struct Rusage {
            ru_utime: Timeval,
            ru_stime: Timeval,
            _rest: [i64; 14],
        }
        extern "C" {
            fn getrusage(who: i32, usage: *mut Rusage) -> i32;
        }
        const RUSAGE_SELF: i32 = 0;
        let mut usage: Rusage = unsafe { std::mem::zeroed() };
        let rc = unsafe { getrusage(RUSAGE_SELF, &mut usage) };
        if rc != 0 {
            return None;
        }
        let u = usage.ru_utime.tv_sec as f64 + (usage.ru_utime.tv_usec as f64 / 1_000_000.0);
        let s = usage.ru_stime.tv_sec as f64 + (usage.ru_stime.tv_usec as f64 / 1_000_000.0);
        Some((u + s).max(0.0))
    }

    #[cfg(target_os = "windows")]
    fn read_self_cpu_secs() -> Option<f64> {
        #[repr(C)]
        #[derive(Default, Clone, Copy)]
        struct FileTime {
            dw_low_date_time: u32,
            dw_high_date_time: u32,
        }
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn GetProcessTimes(
                h_process: *mut std::ffi::c_void,
                lp_creation_time: *mut FileTime,
                lp_exit_time: *mut FileTime,
                lp_kernel_time: *mut FileTime,
                lp_user_time: *mut FileTime,
            ) -> i32;
        }
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            return None;
        }
        let to_100ns = |ft: FileTime| -> u64 {
            ((ft.dw_high_date_time as u64) << 32) | (ft.dw_low_date_time as u64)
        };
        let total_100ns = to_100ns(kernel).saturating_add(to_100ns(user));
        Some(total_100ns as f64 / 10_000_000.0)
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )))]
    fn read_self_cpu_secs() -> Option<f64> {
        None
    }

    fn sample(&mut self, now: tokio::time::Instant, active_streams: usize) -> CpuSample {
        let Some(cur) = Self::read_self_cpu_secs() else {
            return CpuSample::default();
        };
        let elapsed = now.duration_since(self.last_at).as_secs_f64();
        let prev = self.last_cpu_secs.replace(cur);
        self.last_at = now;
        let Some(prev_secs) = prev else {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            {
                self.last_thread_ticks = Self::read_thread_ticks();
            }
            return CpuSample::default();
        };
        if elapsed <= 0.05 {
            return CpuSample::default();
        }

        let delta_cpu_secs = (cur - prev_secs).max(0.0);
        let total_percent =
            ((delta_cpu_secs / (elapsed * self.num_cpus)) * 100.0).clamp(0.0, 100.0) as f32;

        #[cfg(any(target_os = "linux", target_os = "android"))]
        let max_thread_percent = {
            let cur_threads = Self::read_thread_ticks();
            let mut hottest = 0.0f64;
            for (&tid, &ticks) in &cur_threads {
                if let Some(&prev_t) = self.last_thread_ticks.get(&tid) {
                    let dt = ticks.saturating_sub(prev_t) as f64 / 100.0;
                    let pct = (dt / elapsed) * 100.0;
                    if pct > hottest {
                        hottest = pct;
                    }
                }
            }
            self.last_thread_ticks = cur_threads;
            hottest.clamp(0.0, 100.0) as f32
        };

        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let max_thread_percent = {
            let denom = (elapsed * (active_streams.max(1) as f64)).max(0.05);
            ((delta_cpu_secs / denom) * 100.0).clamp(0.0, 100.0) as f32
        };

        #[cfg(any(target_os = "linux", target_os = "android"))]
        let _ = active_streams;

        CpuSample {
            total_percent,
            max_thread_percent,
        }
    }
}

/// RAII tracker guarding the receiver's hard in-flight memory ceiling (#41e / A8).
struct InFlightMemGuard {
    counter: Arc<AtomicUsize>,
    held: usize,
    limit: usize,
}

impl InFlightMemGuard {
    fn new(counter: Arc<AtomicUsize>, limit: usize) -> Self {
        Self {
            counter,
            held: 0,
            limit,
        }
    }

    fn try_reserve(&mut self, bytes: usize) -> Result<(), TransferError> {
        if bytes == 0 {
            return Ok(());
        }
        let mut cur = self.counter.load(Ordering::Relaxed);
        loop {
            let next = cur.saturating_add(bytes);
            if next > self.limit {
                return Err(TransferError::Wire(WireErrorCode::Limit));
            }
            match self
                .counter
                .compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Relaxed)
            {
                Ok(_) => {
                    self.held = self.held.saturating_add(bytes);
                    return Ok(());
                }
                Err(actual) => cur = actual,
            }
        }
    }

    fn release(&mut self, bytes: usize) {
        let to_release = bytes.min(self.held);
        if to_release > 0 {
            self.held -= to_release;
            self.counter.fetch_sub(to_release, Ordering::AcqRel);
        }
    }
}

impl Drop for InFlightMemGuard {
    fn drop(&mut self) {
        if self.held > 0 {
            self.counter.fetch_sub(self.held, Ordering::AcqRel);
            self.held = 0;
        }
    }
}

/// Configuration parameters for a Sender session.
#[derive(Clone, Debug)]
pub struct SenderConfig {
    /// Maximum payload chunk size per L3 frame (default 512 KiB).
    pub chunk_size: usize,
    /// Estimated link speed in bytes per second for compression gating.
    pub link_speed_bps: u64,
    /// Zstandard compression level (1..=3).
    pub compression_level: i32,
    /// Whether to attempt compression.
    pub enable_compression: bool,
    /// Fault injection test hook: `(file_id, seg_index)` to corrupt once on first send.
    pub corrupt_segment_once: Option<(u32, u32)>,
    /// Optional explicit offer ID for reconnect-as-resume (§6.12).
    pub offer_id: Option<[u8; 16]>,
    /// Whether this transfer is an ephemeral clipboard payload.
    pub is_clipboard: bool,
}

impl Default for SenderConfig {
    fn default() -> Self {
        Self {
            chunk_size: 512 * 1024,
            link_speed_bps: 100_000_000,
            compression_level: 3,
            enable_compression: true,
            corrupt_segment_once: None,
            offer_id: None,
            is_clipboard: false,
        }
    }
}

/// Final summary outcome of a sender transfer session.
#[derive(Clone, Debug, PartialEq)]
pub struct SenderOutcome {
    /// Count of files successfully transferred.
    pub files_transferred: u64,
    /// Total logical bytes successfully transferred.
    pub bytes_transferred: u64,
    /// Count of failed files.
    pub failures: u64,
    /// Actual payload bytes sent on the wire (compressed when Zstd was applied).
    pub wire_bytes: u64,
    /// Whether at least one chunk/block used Zstd compression.
    pub zstd_used: bool,
    /// Number of segment NACK / hash retries during the session.
    pub hash_retries: u32,
    /// Logical bytes skipped because they were already resumed on the receiver.
    pub resumed_bytes: u64,
    /// Peak concurrent data streams active in this session.
    pub streams_peak: u8,
    /// Per-stage bottleneck attribution summary (#41c / B2).
    pub stage_attribution: Option<StageAttributionSummary>,
}

/// Decision returned by an offer gate callback.
#[derive(Clone, Debug)]
pub struct OfferDecision {
    /// Whether to accept the incoming offer.
    pub accept: bool,
    /// Optional destination directory override.
    pub dest_dir: Option<PathBuf>,
    /// Naming collision policy to apply.
    pub collision_policy: CollisionPolicy,
    /// Optional policy enforced against every incoming manifest entry when auto-accepted.
    pub auto_accept_policy: Option<pb_crypto::trust::AutoAcceptPolicy>,
}

/// Type alias for the async offer callback hook.
pub type OfferGateCallback = Arc<
    dyn Fn(Offer) -> futures_util::future::BoxFuture<'static, Result<OfferDecision, WireErrorCode>>
        + Send
        + Sync,
>;

/// Configuration parameters for a Receiver session.
#[derive(Clone)]
pub struct ReceiverConfig {
    /// Naming collision policy.
    pub collision_policy: CollisionPolicy,
    /// Minimum required free space reserve in bytes (default 256 MiB).
    pub reserve_bytes: u64,
    /// Disk sync durability policy.
    pub durability: DurabilityMode,
    /// Test hook: abort immediately after N segments are committed.
    pub abort_after_committed_segments: Option<usize>,
    /// Optional offer authorization hook called when an OFFER frame arrives.
    pub offer_gate: Option<OfferGateCallback>,
    /// Tag finalized files with OS quarantine metadata (Windows Zone.Identifier / macOS com.apple.quarantine).
    pub untrusted_quarantine: bool,
}

impl std::fmt::Debug for ReceiverConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiverConfig")
            .field("collision_policy", &self.collision_policy)
            .field("reserve_bytes", &self.reserve_bytes)
            .field("durability", &self.durability)
            .field(
                "abort_after_committed_segments",
                &self.abort_after_committed_segments,
            )
            .field("offer_gate", &self.offer_gate.as_ref().map(|_| "<gate>"))
            .field("untrusted_quarantine", &self.untrusted_quarantine)
            .finish()
    }
}

impl Default for ReceiverConfig {
    fn default() -> Self {
        Self {
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 256 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
            untrusted_quarantine: false,
        }
    }
}

/// Final summary outcome of a receiver transfer session.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceiverOutcome {
    /// Count of files successfully verified and stored.
    pub files_transferred: u64,
    /// Total logical bytes successfully stored.
    pub bytes_transferred: u64,
    /// Count of failed files.
    pub failures: u64,
    /// Actual payload bytes received on the wire (compressed when Zstd was applied).
    pub wire_bytes: u64,
    /// Whether at least one received chunk/block was Zstd-compressed.
    pub zstd_used: bool,
    /// Number of segment NACKs issued due to hash mismatch.
    pub hash_retries: u32,
    /// Logical bytes restored from existing partial `.part` files on resume.
    pub resumed_bytes: u64,
    /// Peak concurrent data streams active in this session.
    pub streams_peak: u8,
    /// Per-stage bottleneck attribution summary (#41c / B2).
    pub stage_attribution: Option<StageAttributionSummary>,
}

enum ReadUnitData {
    Segment {
        cv: [u8; 32],
        bytes: Vec<u8>,
    },
    Pack {
        outcome: pb_storage::source::PackReadOutcome,
        bytes: Vec<u8>,
    },
}

fn read_work_unit(reader: &SourceReader, unit: &WorkUnit) -> Result<ReadUnitData, TransferError> {
    match unit {
        WorkUnit::Segment {
            file_id, seg_index, ..
        } => {
            let mut buf = Vec::new();
            let cv = reader.read_segment(*file_id, *seg_index as u64, &mut buf)?;
            Ok(ReadUnitData::Segment { cv, bytes: buf })
        }
        WorkUnit::Pack { pack_id, .. } => {
            let mut buf = Vec::new();
            let outcome = reader.read_pack(*pack_id, &mut buf)?;
            Ok(ReadUnitData::Pack {
                outcome,
                bytes: buf,
            })
        }
    }
}

async fn recv_frame_with_liveness<S: AsyncRead + AsyncWrite + Unpin + Send>(
    stream: &mut FramedRecordStream<S>,
) -> Result<(FrameHeader, Vec<u8>), TransferError> {
    loop {
        let (hdr, payload) =
            match tokio::time::timeout(Duration::from_secs(30), stream.recv_frame()).await {
                Ok(Ok(Some(pair))) => pair,
                Ok(Ok(None)) => return Err(TransferError::SessionEnded),
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err(TransferError::Wire(WireErrorCode::Timeout)),
            };

        match hdr.ty {
            FrameType::Ping => {
                let pong_hdr = FrameHeader {
                    ty: FrameType::Pong,
                    flags: FrameFlags::empty(),
                    unit_id: hdr.unit_id,
                    offset: hdr.offset,
                    len: payload.len() as u32,
                };
                stream.send_frame(&pong_hdr, &payload).await?;
            }
            FrameType::Pong => {
                continue;
            }
            _ => return Ok((hdr, payload.to_vec())),
        }
    }
}

struct SenderSharedState {
    corrupted_once: HashSet<(u32, u32)>,
    completed_segments: HashMap<u32, BTreeMap<u32, [u8; 32]>>,
    /// Files whose segments are all committed and awaiting `FILE_END` -> `FILE_VERIFIED`.
    /// Stored in shared state so surviving streams rescue verification if a stream drops.
    pending_file_ends: BTreeMap<u32, u32>,
    /// Files confirmed finalized by `FILE_VERIFIED`.
    verified_files: HashSet<u32>,
}

/// Returns `true` only for recoverable single-stream transport drops.
/// Fatal storage, integrity, space, protocol, or cancellation errors must abort the session
/// immediately even when other data streams are still open.
fn is_recoverable_stream_drop(err: &TransferError) -> bool {
    matches!(
        err,
        TransferError::Io(_)
            | TransferError::SessionEnded
            | TransferError::Timeout
            | TransferError::Wire(WireErrorCode::Io | WireErrorCode::Timeout)
    )
}

/// Runs a sender session driver over control and data streams (§6.5–§6.12, §7.1).
///
/// Communicates `OFFER` -> `MANIFEST` -> parallel chunk streaming -> `FILE_END` -> `SESSION_END`.
pub async fn run_sender_session<S>(
    control_stream: FramedRecordStream<S>,
    data_streams: Vec<FramedRecordStream<S>>,
    scan_result: SourceScanResult,
    source_reader: Arc<SourceReader>,
    sender_peer_id: [u8; 16],
    telemetry: Arc<TransferTelemetry>,
    config: SenderConfig,
) -> Result<SenderOutcome, TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    run_sender_session_adaptive(
        control_stream,
        data_streams,
        scan_result,
        source_reader,
        sender_peer_id,
        telemetry,
        config,
        None,
    )
    .await
}

/// Runs a sender session driver with optional live `AdaptiveParallelismController` hooks (§7.3, #21).
#[allow(clippy::too_many_arguments)]
pub async fn run_sender_session_adaptive<S>(
    mut control_stream: FramedRecordStream<S>,
    data_streams: Vec<FramedRecordStream<S>>,
    scan_result: SourceScanResult,
    source_reader: Arc<SourceReader>,
    sender_peer_id: [u8; 16],
    telemetry: Arc<TransferTelemetry>,
    config: SenderConfig,
    adaptive: Option<SenderAdaptiveHooks<S>>,
) -> Result<SenderOutcome, TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let _ = sender_peer_id;
    let num_data = data_streams.len().max(1);
    let work_queue = WorkQueue::new(num_data);

    let total_files = scan_result
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .count() as u32;
    telemetry.set_files_total(total_files);
    telemetry.set_bytes_total(scan_result.summary.bytes_est);

    // 1. Send OFFER on control stream (§6.7)
    telemetry.set_state(SessionState::Offer);
    let offer = Offer {
        offer_id: config.offer_id.unwrap_or([42u8; 16]),
        summary: scan_result.summary.clone(),
        features: OfferFeatures {
            zstd: config.enable_compression,
            packs: true,
            clipboard: config.is_clipboard,
        },
    };
    control_stream
        .send_cbor(FrameType::Offer, 0, 0, &offer)
        .await?;

    // 2. Await OFFER_REPLY (§6.7) with up to 120s timeout for interactive human approval
    let (reply_hdr, reply) = match tokio::time::timeout(
        Duration::from_secs(120),
        control_stream.recv_cbor::<OfferReply>(),
    )
    .await
    {
        Ok(Ok(Some(pair))) => pair,
        Ok(Ok(None)) => return Err(TransferError::SessionEnded),
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(TransferError::Wire(WireErrorCode::Timeout)),
    };

    if reply_hdr.ty != FrameType::OfferReply {
        return Err(TransferError::Wire(WireErrorCode::Protocol));
    }

    if !reply.accept {
        return Err(TransferError::OfferRejected(reply.reject_reason));
    }

    let zstd_agreed = reply.features.zstd && config.enable_compression;

    // 3. Shared state and manifest exchange
    telemetry.set_state(SessionState::Manifest);
    let sender_wire_bytes = Arc::new(AtomicU64::new(0));
    let sender_zstd_used = Arc::new(AtomicBool::new(false));
    let sender_hash_retries = Arc::new(AtomicU32::new(0));
    let mut sender_resumed_bytes: u64 = 0;
    let initial_stream_count = data_streams.len().max(1);
    let sender_streams_peak = Arc::new(AtomicU8::new(
        initial_stream_count.clamp(1, u8::MAX as usize) as u8,
    ));
    let max_pending_acks = adaptive
        .as_ref()
        .map_or(2, |a| a.max_pending_acks.clamp(1, 2));
    let shared_state = Arc::new(Mutex::new(SenderSharedState {
        corrupted_once: HashSet::new(),
        completed_segments: HashMap::new(),
        pending_file_ends: BTreeMap::new(),
        verified_files: HashSet::new(),
    }));

    let mut entries_by_id = HashMap::new();
    for e in &scan_result.entries {
        entries_by_id.insert(e.id, e.clone());
    }
    let entries_by_id = Arc::new(entries_by_id);

    let total_pages = scan_result.manifest_pages.len() as u32;
    let total_entries = scan_result.entries.len() as u64;

    for page in &scan_result.manifest_pages {
        control_stream
            .send_cbor(FrameType::ManifestPage, page.page_no, 0, page)
            .await?;

        let (ack_hdr, ack_payload) = control_stream
            .recv_frame()
            .await?
            .ok_or(TransferError::SessionEnded)?;

        if ack_hdr.ty == FrameType::Error {
            if let Ok(err_pay) =
                pb_proto::decode_cbor::<pb_proto::messages::ErrorPayload>(&ack_payload)
            {
                return Err(TransferError::Wire(err_pay.code));
            }
            return Err(TransferError::Wire(WireErrorCode::Protocol));
        }

        if ack_hdr.ty != FrameType::ManifestAck {
            return Err(TransferError::Wire(WireErrorCode::Protocol));
        }
        let ack: ManifestAckPayload = pb_proto::decode_cbor(&ack_payload)?;
        if ack.page_no != page.page_no {
            return Err(TransferError::Wire(WireErrorCode::Protocol));
        }

        // If resuming segments, pre-calculate their CVs in parallel with buffer reuse
        // so large resumed transfers start streaming quickly on Android and desktop.
        let mut resume_jobs: Vec<(u32, u32)> = Vec::new();
        let mut resumed_segmented_files: Vec<(u32, u32)> = Vec::new();
        for disp in &ack.dispositions {
            if let EntryDisposition::Resume { ref bitmap } = disp.disposition {
                if let Some(entry) = entries_by_id.get(&disp.entry_id) {
                    if entry.kind != EntryKind::File || entry.lane != Lane::Segmented {
                        continue;
                    }
                    let total_segments = if entry.size == 0 {
                        0
                    } else {
                        entry.size.div_ceil(SEGMENT_LEN) as u32
                    };
                    resumed_segmented_files.push((entry.id, total_segments));
                    for seg_idx in 0..total_segments {
                        if pb_storage::is_segment_complete(bitmap, seg_idx) {
                            resume_jobs.push((entry.id, seg_idx));
                        }
                    }
                }
            }
        }
        if !resume_jobs.is_empty() {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().clamp(1, 4))
                .unwrap_or(2)
                .min(resume_jobs.len());
            let jobs_arc = Arc::new(resume_jobs);
            let next_idx = Arc::new(AtomicUsize::new(0));
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let reader = source_reader.clone();
                let jobs = Arc::clone(&jobs_arc);
                let cursor = Arc::clone(&next_idx);
                handles.push(tokio::task::spawn_blocking(move || {
                    let mut buf = Vec::with_capacity(SEGMENT_LEN as usize);
                    let mut results: Vec<(u32, u32, [u8; 32], u64)> = Vec::new();
                    loop {
                        let i = cursor.fetch_add(1, Ordering::Relaxed);
                        if i >= jobs.len() {
                            break;
                        }
                        let (fid, seg_idx) = jobs[i];
                        let h = reader.read_segment(fid, seg_idx as u64, &mut buf)?;
                        results.push((fid, seg_idx, h, buf.len() as u64));
                    }
                    Ok::<_, TransferError>(results)
                }));
            }
            let mut s = shared_state.lock().await;
            for handle in handles {
                let batch = handle
                    .await
                    .map_err(|e| TransferError::Protocol(e.to_string()))??;
                for (fid, seg_idx, cv, seg_len) in batch {
                    sender_resumed_bytes = sender_resumed_bytes.saturating_add(seg_len);
                    s.completed_segments
                        .entry(fid)
                        .or_default()
                        .insert(seg_idx, cv);
                }
            }
        }
        // Any segmented file whose segments are already 100% present on resume
        // will enqueue zero UnitCommit work units, so queue FileEnd explicitly.
        if !resumed_segmented_files.is_empty() {
            let mut s = shared_state.lock().await;
            for (fid, total_segments) in resumed_segmented_files {
                let all_segments_done = if total_segments == 0 {
                    s.completed_segments.entry(fid).or_default();
                    true
                } else {
                    s.completed_segments
                        .get(&fid)
                        .is_some_and(|m| m.len() as u32 == total_segments)
                };
                if all_segments_done && !s.verified_files.contains(&fid) {
                    s.pending_file_ends.insert(fid, total_segments);
                }
            }
        }

        work_queue
            .enqueue_page(&page.entries, &page.packs, &ack)
            .await;
    }

    // Send MANIFEST_END (§6.4, §6.8)
    let manifest_end = ManifestEndPayload {
        total_pages,
        total_entries,
    };
    control_stream
        .send_cbor(
            FrameType::ManifestEnd,
            total_pages,
            total_entries,
            &manifest_end,
        )
        .await?;
    work_queue.mark_manifest_finished().await;

    telemetry.set_state(SessionState::Stream);

    let mut join_set: tokio::task::JoinSet<Result<(), TransferError>> = tokio::task::JoinSet::new();
    let mut worker_abort_guard = AbortHandlesGuard(Vec::new());
    let mut worker_retire_txs: Vec<(usize, tokio::sync::watch::Sender<bool>)> = Vec::new();
    let active_workers = Arc::new(AtomicUsize::new(initial_stream_count));
    let retained_streams: Arc<Mutex<Vec<FramedRecordStream<S>>>> =
        Arc::new(Mutex::new(Vec::with_capacity(initial_stream_count)));
    let on_conns_changed = adaptive
        .as_ref()
        .and_then(|a| a.on_active_conns_changed.clone());

    #[allow(clippy::too_many_arguments)]
    fn spawn_sender_worker<S>(
        join_set: &mut tokio::task::JoinSet<Result<(), TransferError>>,
        abort_guard: &mut AbortHandlesGuard,
        conn_id: usize,
        mut data_stream: FramedRecordStream<S>,
        mut retire_rx: tokio::sync::watch::Receiver<bool>,
        q: WorkQueue,
        reader: Arc<SourceReader>,
        cfg: SenderConfig,
        zstd_agreed: bool,
        max_pending_acks: usize,
        telem: Arc<TransferTelemetry>,
        shared: Arc<Mutex<SenderSharedState>>,
        entries: Arc<HashMap<u32, Entry>>,
        active_workers: Arc<AtomicUsize>,
        retained: Arc<Mutex<Vec<FramedRecordStream<S>>>>,
        wire_bytes_c: Arc<AtomicU64>,
        zstd_used_c: Arc<AtomicBool>,
        hash_retries_c: Arc<AtomicU32>,
        on_conns_changed: Option<ActiveConnsChangedFn>,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let abort_handle = join_set.spawn(async move {
            let mut retired_early = false;
            let worker_res: Result<(), TransferError> = async {
                let mut incompressible_files: HashSet<u32> = HashSet::new();
                let worker_zstd: Arc<std::sync::Mutex<Option<ReusableZstdCompressor>>> =
                    Arc::new(std::sync::Mutex::new(
                        ReusableZstdCompressor::new(cfg.compression_level).ok(),
                    ));
                let mut pending_acks: std::collections::VecDeque<PendingSegAck> =
                    std::collections::VecDeque::new();
                let mut ready_files: Vec<(u32, [u8; 32], u32)> = Vec::new();

                if *retire_rx.borrow() && active_workers.load(Ordering::SeqCst) > 1 {
                    retired_early = true;
                    return Ok(());
                }

                let mut current_unit = match q.next_unit(conn_id).await? {
                    Some(u) => u,
                    None => return Ok(()),
                };

                let r_clone = reader.clone();
                let u_clone = current_unit.clone();
                let t_telem = telem.clone();
                let mut current_read = tokio::task::spawn_blocking(move || {
                    let t_read = Instant::now();
                    let res = read_work_unit(&r_clone, &u_clone);
                    t_telem
                        .stage_timers()
                        .add_read_us(t_read.elapsed().as_micros() as u64);
                    res
                })
                .await
                .map_err(|e| TransferError::Protocol(e.to_string()))??;

                loop {
                    let should_retire_before_prefetch =
                        *retire_rx.borrow() && active_workers.load(Ordering::SeqCst) > 1;
                    // Pre-fetch next unit non-blocking while sending current_unit in parallel
                    let next_unit_opt = if should_retire_before_prefetch {
                        None
                    } else {
                        q.try_next_unit(conn_id).await
                    };
                    let next_read_handle = if let Some(ref next_u) = next_unit_opt {
                        let r_clone = reader.clone();
                        let u_clone = next_u.clone();
                        let t_telem = telem.clone();
                        Some(tokio::task::spawn_blocking(move || {
                            let t_read = Instant::now();
                            let res = read_work_unit(&r_clone, &u_clone);
                            t_telem
                                .stage_timers()
                                .add_read_us(t_read.elapsed().as_micros() as u64);
                            res
                        }))
                    } else {
                        None
                    };

                    match current_unit {
                        WorkUnit::Segment {
                            file_id,
                            seg_index,
                            offset,
                            len: _,
                            is_last_segment: _,
                            total_segments,
                        } => {
                            let (cv, seg_bytes) = match current_read {
                                ReadUnitData::Segment { cv, bytes } => (cv, bytes),
                                _ => unreachable!(),
                            };

                            let mut bytes_to_send = seg_bytes;
                            if let Some((corrupt_fid, corrupt_sidx)) = cfg.corrupt_segment_once {
                                if corrupt_fid == file_id && corrupt_sidx == seg_index {
                                    let mut s = shared.lock().await;
                                    if !s.corrupted_once.contains(&(file_id, seg_index)) {
                                        s.corrupted_once.insert((file_id, seg_index));
                                        if !bytes_to_send.is_empty() {
                                            bytes_to_send[0] ^= 0xFF;
                                        }
                                    }
                                }
                            }

                            let chunk_size = cfg.chunk_size.max(4096);
                            let mut chunk_offset = offset;
                            let mut sent_in_seg = 0;

                            let known_compressed = entries
                                .get(&file_id)
                                .is_some_and(|e| is_known_compressed_path(&e.path));
                            let mut try_zstd = zstd_agreed
                                && !known_compressed
                                && !incompressible_files.contains(&file_id);
                            let mut missed_zstd: u8 = 0;

                            while sent_in_seg < bytes_to_send.len() {
                                let cur_chunk_len =
                                    std::cmp::min(chunk_size, bytes_to_send.len() - sent_in_seg);
                                let raw_chunk =
                                    &bytes_to_send[sent_in_seg..sent_in_seg + cur_chunk_len];

                                let compressed_opt = if try_zstd && thermal_pressure_level() < 2 {
                                    let effective_goodput_bytes_s =
                                        match telem.current_goodput_bytes_per_sec() {
                                            0 => cfg.link_speed_bps,
                                            live => live,
                                        };
                                    let zstd_lock = Arc::clone(&worker_zstd);
                                    let raw_owned = raw_chunk.to_vec();
                                    let comp_level = cfg.compression_level;
                                    let t_comp = Instant::now();
                                    let (payload, is_comp) = tokio::task::spawn_blocking(move || {
                                        let mut guard = zstd_lock.lock().unwrap_or_else(|e| e.into_inner());
                                        if let Some(ref mut comp) = *guard {
                                            comp.maybe_compress_unit(
                                                &raw_owned,
                                                false,
                                                effective_goodput_bytes_s,
                                                comp_level,
                                            )
                                        } else {
                                            (raw_owned, false)
                                        }
                                    })
                                    .await
                                    .map_err(|e| TransferError::Protocol(e.to_string()))?;
                                    telem.stage_timers().add_compress_us(t_comp.elapsed().as_micros() as u64);
                                    if is_comp {
                                        missed_zstd = 0;
                                        Some(payload)
                                    } else {
                                        missed_zstd += 1;
                                        if missed_zstd >= 2 {
                                            incompressible_files.insert(file_id);
                                            try_zstd = false;
                                        }
                                        None
                                    }
                                } else {
                                    None
                                };

                                let (payload_slice, flags): (&[u8], FrameFlags) =
                                    if let Some(ref comp) = compressed_opt {
                                        (comp.as_slice(), FrameFlags(FrameFlags::ZSTD))
                                    } else {
                                        (raw_chunk, FrameFlags::empty())
                                    };

                                let chunk_hdr = FrameHeader {
                                    ty: FrameType::FileChunk,
                                    flags,
                                    unit_id: file_id,
                                    offset: chunk_offset,
                                    len: payload_slice.len() as u32,
                                };

                                if flags.is_zstd() {
                                    zstd_used_c.store(true, Ordering::Relaxed);
                                }
                                wire_bytes_c
                                    .fetch_add(payload_slice.len() as u64, Ordering::Relaxed);
                                let t_send = Instant::now();
                                data_stream
                                    .send_frame(&chunk_hdr, payload_slice)
                                    .await?;
                                telem.stage_timers().add_encrypt_send_us(t_send.elapsed().as_micros() as u64);

                                chunk_offset += cur_chunk_len as u64;
                                sent_in_seg += cur_chunk_len;
                            }

                            let seg_end_hdr = FrameHeader {
                                ty: FrameType::SegmentEnd,
                                flags: FrameFlags::empty(),
                                unit_id: file_id,
                                offset,
                                len: 32,
                            };
                            data_stream.send_frame(&seg_end_hdr, &cv).await?;

                            pending_acks.push_back(PendingSegAck {
                                file_id,
                                seg_index,
                                seg_len: bytes_to_send.len() as u64,
                                cv,
                                total_segments,
                            });

                            if pending_acks.len() >= max_pending_acks {
                                recv_one_seg_ack(
                                    &mut data_stream,
                                    &mut pending_acks,
                                    &mut ready_files,
                                    &q,
                                    &shared,
                                    conn_id,
                                    &telem,
                                    &hash_retries_c,
                                )
                                .await?;
                            }

                            if !ready_files.is_empty() {
                                drain_pending_and_verify(
                                    &mut data_stream,
                                    &mut pending_acks,
                                    &mut ready_files,
                                    &q,
                                    &shared,
                                    &entries,
                                    &telem,
                                    conn_id,
                                    &hash_retries_c,
                                )
                                .await?;
                            }
                        }
                        WorkUnit::Pack {
                            pack_id,
                            total_bytes,
                            members,
                        } => {
                            if !pending_acks.is_empty() || !ready_files.is_empty() {
                                drain_pending_and_verify(
                                    &mut data_stream,
                                    &mut pending_acks,
                                    &mut ready_files,
                                    &q,
                                    &shared,
                                    &entries,
                                    &telem,
                                    conn_id,
                                    &hash_retries_c,
                                )
                                .await?;
                            }

                            let (outcome, pack_bytes) = match current_read {
                                ReadUnitData::Pack { outcome, bytes } => (outcome, bytes),
                                _ => unreachable!(),
                            };

                            if !outcome.changed_entries.is_empty() {
                                return Err(TransferError::SourceChanged(outcome.changed_entries[0]));
                            }

                            let chunk_size = cfg.chunk_size.max(4096);
                            let mut block_offset = 0u64;
                            let mut sent_in_pack = 0;

                            while sent_in_pack < pack_bytes.len() {
                                let cur_len =
                                    std::cmp::min(chunk_size, pack_bytes.len() - sent_in_pack);
                                let raw_block = &pack_bytes[sent_in_pack..sent_in_pack + cur_len];

                                let pack_all_precompressed = !members.is_empty()
                                    && members.iter().all(|eid| {
                                        entries
                                            .get(eid)
                                            .is_some_and(|e| is_known_compressed_path(&e.path))
                                    });
                                let (payload_to_send, is_comp) = if zstd_agreed
                                    && !pack_all_precompressed
                                    && thermal_pressure_level() < 2
                                {
                                    let effective_goodput_bytes_s =
                                        match telem.current_goodput_bytes_per_sec() {
                                            0 => cfg.link_speed_bps,
                                            live => live,
                                        };
                                    let zstd_lock = Arc::clone(&worker_zstd);
                                    let raw_owned = raw_block.to_vec();
                                    let comp_level = cfg.compression_level;
                                    let t_comp = Instant::now();
                                    let res = tokio::task::spawn_blocking(move || {
                                        let mut guard = zstd_lock.lock().unwrap_or_else(|e| e.into_inner());
                                        if let Some(ref mut comp) = *guard {
                                            comp.maybe_compress_unit(
                                                &raw_owned,
                                                false,
                                                effective_goodput_bytes_s,
                                                comp_level,
                                            )
                                        } else {
                                            (raw_owned, false)
                                        }
                                    })
                                    .await
                                    .map_err(|e| TransferError::Protocol(e.to_string()))?;
                                    telem.stage_timers().add_compress_us(t_comp.elapsed().as_micros() as u64);
                                    res
                                } else {
                                    (raw_block.to_vec(), false)
                                };

                                let flags = if is_comp {
                                    FrameFlags(FrameFlags::ZSTD)
                                } else {
                                    FrameFlags::empty()
                                };

                                let block_hdr = FrameHeader {
                                    ty: FrameType::PackBlock,
                                    flags,
                                    unit_id: pack_id,
                                    offset: block_offset,
                                    len: payload_to_send.len() as u32,
                                };

                                if is_comp {
                                    zstd_used_c.store(true, Ordering::Relaxed);
                                }
                                wire_bytes_c
                                    .fetch_add(payload_to_send.len() as u64, Ordering::Relaxed);
                                let t_send = Instant::now();
                                data_stream
                                    .send_frame(&block_hdr, &payload_to_send)
                                    .await?;
                                telem.stage_timers().add_encrypt_send_us(t_send.elapsed().as_micros() as u64);

                                block_offset += cur_len as u64;
                                sent_in_pack += cur_len;
                            }

                            let pack_end_hdr = FrameHeader {
                                ty: FrameType::PackEnd,
                                flags: FrameFlags::empty(),
                                unit_id: pack_id,
                                offset: total_bytes,
                                len: 32,
                            };
                            data_stream
                                .send_frame(&pack_end_hdr, &outcome.pack_hash)
                                .await?;

                            let t_ack = Instant::now();
                            let (resp_hdr, _) = recv_frame_with_liveness(&mut data_stream).await?;
                            telem.stage_timers().add_ack_wait_us(t_ack.elapsed().as_micros() as u64);
                            if resp_hdr.ty != FrameType::UnitCommit {
                                return Err(TransferError::Protocol(format!(
                                    "Unexpected frame after PACK_END: {resp_hdr:?}"
                                )));
                            }

                            q.mark_completed(&WorkUnitKey::Pack { pack_id }).await;
                            telem.add_bytes(conn_id, pack_bytes.len() as u64);
                            for _ in &members {
                                telem.inc_files_done();
                            }
                        }
                    }

                    // Graceful scale-down retirement (#21): drain in-flight ACKs and return any
                    // prefetched unit back to the shared WorkQueue before closing this stream.
                    if *retire_rx.borrow() && active_workers.load(Ordering::SeqCst) > 1 {
                        if !pending_acks.is_empty() || !ready_files.is_empty() {
                            drain_pending_and_verify(
                                &mut data_stream,
                                &mut pending_acks,
                                &mut ready_files,
                                &q,
                                &shared,
                                &entries,
                                &telem,
                                conn_id,
                                &hash_retries_c,
                            )
                            .await?;
                        }
                        if next_unit_opt.is_some() {
                            q.requeue_in_flight(conn_id).await;
                        }
                        retired_early = true;
                        break;
                    }

                    if let Some(next_u) = next_unit_opt {
                        current_unit = next_u;
                        current_read = next_read_handle
                            .unwrap()
                            .await
                            .map_err(|e| TransferError::Protocol(e.to_string()))??;
                    } else {
                        if !pending_acks.is_empty() || !ready_files.is_empty() {
                            drain_pending_and_verify(
                                &mut data_stream,
                                &mut pending_acks,
                                &mut ready_files,
                                &q,
                                &shared,
                                &entries,
                                &telem,
                                conn_id,
                                &hash_retries_c,
                            )
                            .await?;
                        }

                        let next_u = loop {
                            tokio::select! {
                                res = q.next_unit(conn_id) => break res?,
                                changed = retire_rx.changed() => {
                                    if changed.is_ok()
                                        && *retire_rx.borrow()
                                        && active_workers.load(Ordering::SeqCst) > 1
                                    {
                                        retired_early = true;
                                        break None;
                                    }
                                }
                                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                                    let now_ts = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .unwrap_or_default()
                                        .as_nanos() as u64;
                                    let ping_hdr = FrameHeader {
                                        ty: FrameType::Ping,
                                        flags: FrameFlags::empty(),
                                        unit_id: 0,
                                        offset: now_ts,
                                        len: 8,
                                    };
                                    data_stream
                                        .send_frame(&ping_hdr, &now_ts.to_be_bytes())
                                        .await?;
                                    // Consume the matching PONG so unread bytes never trigger TCP RST on close
                                    loop {
                                        let (resp_hdr, resp_pay) = match tokio::time::timeout(
                                            Duration::from_secs(10),
                                            data_stream.recv_frame(),
                                        )
                                        .await
                                        {
                                            Ok(Ok(Some(pair))) => pair,
                                            Ok(Ok(None)) => return Err(TransferError::SessionEnded),
                                            Ok(Err(e)) => return Err(e),
                                            Err(_) => {
                                                return Err(TransferError::Wire(
                                                    WireErrorCode::Timeout,
                                                ))
                                            }
                                        };
                                        match resp_hdr.ty {
                                            FrameType::Pong => break,
                                            FrameType::Ping => {
                                                let pong_hdr = FrameHeader {
                                                    ty: FrameType::Pong,
                                                    flags: FrameFlags::empty(),
                                                    unit_id: resp_hdr.unit_id,
                                                    offset: resp_hdr.offset,
                                                    len: resp_pay.len() as u32,
                                                };
                                                data_stream.send_frame(&pong_hdr, &resp_pay).await?;
                                            }
                                            other => {
                                                return Err(TransferError::Protocol(format!(
                                                    "Unexpected frame while awaiting PONG: {other:?}"
                                                )));
                                            }
                                        }
                                    }
                                }
                            }
                        };

                        match next_u {
                            Some(u) => {
                                let r_clone = reader.clone();
                                let u_clone = u.clone();
                                let t_telem = telem.clone();
                                current_unit = u;
                                current_read = tokio::task::spawn_blocking(move || {
                                    let t_read = Instant::now();
                                    let res = read_work_unit(&r_clone, &u_clone);
                                    t_telem
                                        .stage_timers()
                                        .add_read_us(t_read.elapsed().as_micros() as u64);
                                    res
                                })
                                .await
                                .map_err(|e| TransferError::Protocol(e.to_string()))??;
                            }
                            None => break,
                        }
                    }
                }
                Ok::<_, TransferError>(())
            }
            .await;

            if let Err(e) = worker_res {
                q.requeue_in_flight(conn_id).await;
                let rem = active_workers
                    .fetch_sub(1, Ordering::SeqCst)
                    .saturating_sub(1);
                q.set_active_connections(rem.max(1)).await;
                if let Some(ref cb) = on_conns_changed {
                    cb(rem.clamp(1, u8::MAX as usize) as u8);
                }
                if rem > 0 && is_recoverable_stream_drop(&e) {
                    // Surviving connection(s) will finish the remaining work seamlessly (§6.12)
                    Ok(())
                } else {
                    Err(e)
                }
            } else if retired_early {
                // Drop data_stream cleanly (TCP FIN) so receiver worker exits immediately
                // without hitting its 10s idle timeout (#21).
                drop(data_stream);
                let rem = active_workers
                    .fetch_sub(1, Ordering::SeqCst)
                    .saturating_sub(1);
                q.set_active_connections(rem.max(1)).await;
                if let Some(ref cb) = on_conns_changed {
                    cb(rem.clamp(1, u8::MAX as usize) as u8);
                }
                Ok(())
            } else {
                // Keep data stream open until SessionEnd completes on the control stream
                retained.lock().await.push(data_stream);
                let _ = active_workers.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            }
        });

        abort_guard.0.push(abort_handle);
    }

    for (conn_id, data_stream) in data_streams.into_iter().enumerate() {
        let (retire_tx, retire_rx) = tokio::sync::watch::channel(false);
        worker_retire_txs.push((conn_id, retire_tx));
        spawn_sender_worker(
            &mut join_set,
            &mut worker_abort_guard,
            conn_id,
            data_stream,
            retire_rx,
            work_queue.clone(),
            source_reader.clone(),
            config.clone(),
            zstd_agreed,
            max_pending_acks,
            telemetry.clone(),
            shared_state.clone(),
            entries_by_id.clone(),
            active_workers.clone(),
            retained_streams.clone(),
            Arc::clone(&sender_wire_bytes),
            Arc::clone(&sender_zstd_used),
            Arc::clone(&sender_hash_retries),
            on_conns_changed.clone(),
        );
    }

    // Live AdaptiveParallelismController loop (§7.3, #21)
    struct SenderAdaptiveLoopState<S> {
        ctrl: AdaptiveParallelismController,
        dial_fn: DialDataStreamFn<S>,
        baseline_rtt_ms: u32,
        eval_ticker: tokio::time::Interval,
        last_sample_at: tokio::time::Instant,
        last_sample_bytes: u64,
        last_retries: u32,
        cpu_sampler: ProcessCpuSampler,
        ignore_cpu_pressure: bool,
    }

    let mut next_conn_id: usize = initial_stream_count;
    let mut next_wire_conn_index: u8 = (initial_stream_count.clamp(1, 16) as u8).saturating_add(1);
    let mut adaptive_state = adaptive.and_then(|hooks| {
        let initial_u8 = initial_stream_count.clamp(1, 16) as u8;
        let max_u8 = hooks.max_connections.clamp(initial_u8, 16);
        let dial_fn = hooks.dial_stream?;
        if max_u8 <= initial_u8 {
            return None;
        }
        let ctrl =
            AdaptiveParallelismController::new_with_bounds(hooks.link_class, initial_u8, max_u8)
                .with_intervals(hooks.eval_interval, hooks.hold_duration);
        let mut eval_ticker = tokio::time::interval(hooks.eval_interval);
        eval_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        Some(SenderAdaptiveLoopState {
            ctrl,
            dial_fn,
            baseline_rtt_ms: hooks.baseline_rtt_ms,
            eval_ticker,
            last_sample_at: tokio::time::Instant::now(),
            last_sample_bytes: telemetry.bytes_done(),
            last_retries: sender_hash_retries.load(Ordering::Relaxed),
            cpu_sampler: ProcessCpuSampler::new(),
            ignore_cpu_pressure: hooks.ignore_cpu_pressure,
        })
    });
    if let Some(ref mut st) = adaptive_state {
        // Consume immediate first tick so first evaluation occurs after one full eval_interval.
        st.eval_ticker.tick().await;
    }

    async fn wait_adaptive_tick<S>(state: &mut Option<SenderAdaptiveLoopState<S>>) {
        match state {
            Some(st) => {
                st.eval_ticker.tick().await;
            }
            None => std::future::pending().await,
        }
    }

    // Wait for all workers to finish while evaluating adaptive stream scaling every eval_interval
    // and watching the control stream for immediate remote cancel / disconnect.
    while !join_set.is_empty() {
        tokio::select! {
            Some(res) = join_set.join_next() => {
                res.map_err(|e| TransferError::Protocol(e.to_string()))??;
            }
            ctrl_res = control_stream.recv_frame() => {
                match ctrl_res {
                    Ok(None) => return Err(TransferError::SessionEnded),
                    Ok(Some((hdr, _)))
                        if hdr.ty == FrameType::Error || hdr.ty == FrameType::SessionEnd =>
                    {
                        return Err(TransferError::Cancelled);
                    }
                    Ok(Some(_)) => return Err(TransferError::Wire(WireErrorCode::Protocol)),
                    Err(e) => return Err(e),
                }
            }
            _ = wait_adaptive_tick(&mut adaptive_state) => {
                if work_queue.is_done().await {
                    continue;
                }
                let Some(SenderAdaptiveLoopState {
                    ctrl,
                    dial_fn,
                    baseline_rtt_ms,
                    last_sample_at,
                    last_sample_bytes,
                    last_retries,
                    cpu_sampler,
                    ignore_cpu_pressure,
                    ..
                }) = adaptive_state.as_mut()
                else {
                    continue;
                };
                let baseline_rtt_ms = *baseline_rtt_ms;

                let now = tokio::time::Instant::now();
                let bytes_now = telemetry.bytes_done();
                let delta_bytes = bytes_now.saturating_sub(*last_sample_bytes);
                if delta_bytes == 0 {
                    continue;
                }
                let dt_secs = now.duration_since(*last_sample_at).as_secs_f64().max(0.05);
                let interval_goodput_bps = ((delta_bytes as f64) * 8.0 / dt_secs).round() as u64;
                *last_sample_at = now;
                *last_sample_bytes = bytes_now;

                let retries_now = sender_hash_retries.load(Ordering::Relaxed);
                let new_retries = retries_now.saturating_sub(*last_retries);
                *last_retries = retries_now;
                let effective_rtt_ms = if new_retries > 0 {
                    baseline_rtt_ms.saturating_mul(2).max(2)
                } else {
                    baseline_rtt_ms
                };
                let (cpu_pct, max_thread_pct, thermal_lvl) = if *ignore_cpu_pressure {
                    (0.0, 0.0, 0)
                } else {
                    let s = cpu_sampler.sample(now, active_workers.load(Ordering::Relaxed));
                    (s.total_percent, s.max_thread_percent, thermal_pressure_level())
                };

                match ctrl.evaluate_with_pressure(
                    now,
                    interval_goodput_bps,
                    effective_rtt_ms,
                    cpu_pct,
                    max_thread_pct,
                    thermal_lvl,
                ) {
                    ParallelismAction::Increase => {
                        if next_wire_conn_index <= 16 {
                            let conn_idx = next_wire_conn_index;
                            next_wire_conn_index = next_wire_conn_index.saturating_add(1);
                            match dial_fn(conn_idx).await {
                                Ok(new_stream) => {
                                    let conn_id = next_conn_id;
                                    next_conn_id += 1;
                                    let cur_active =
                                        active_workers.fetch_add(1, Ordering::SeqCst) + 1;
                                    let cur_u8 = cur_active.clamp(1, u8::MAX as usize) as u8;
                                    sender_streams_peak.fetch_max(cur_u8, Ordering::Relaxed);
                                    work_queue.set_active_connections(cur_active).await;
                                    if let Some(ref cb) = on_conns_changed {
                                        cb(cur_u8);
                                    }
                                    let (retire_tx, retire_rx) =
                                        tokio::sync::watch::channel(false);
                                    worker_retire_txs.push((conn_id, retire_tx));
                                    spawn_sender_worker(
                                        &mut join_set,
                                        &mut worker_abort_guard,
                                        conn_id,
                                        new_stream,
                                        retire_rx,
                                        work_queue.clone(),
                                        source_reader.clone(),
                                        config.clone(),
                                        zstd_agreed,
                                        max_pending_acks,
                                        telemetry.clone(),
                                        shared_state.clone(),
                                        entries_by_id.clone(),
                                        active_workers.clone(),
                                        retained_streams.clone(),
                                        Arc::clone(&sender_wire_bytes),
                                        Arc::clone(&sender_zstd_used),
                                        Arc::clone(&sender_hash_retries),
                                        on_conns_changed.clone(),
                                    );
                                    tracing::info!(
                                        "Adaptive parallelism scaled UP to {} streams (conn_index={}, goodput={} Mbps, cpu={:.1}%)",
                                        cur_active,
                                        conn_idx,
                                        interval_goodput_bps / 1_000_000,
                                        cpu_pct
                                    );
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "Adaptive stream scale-up dial (conn_index={}) failed; holding: {}",
                                        conn_idx,
                                        e
                                    );
                                    ctrl.revert_increase(tokio::time::Instant::now());
                                }
                            }
                        }
                    }
                    ParallelismAction::Decrease => {
                        if worker_retire_txs.len() > 1 && active_workers.load(Ordering::SeqCst) > 1
                        {
                            if let Some((retired_id, tx)) = worker_retire_txs.pop() {
                                let _ = tx.send(true);
                                tracing::info!(
                                    "Adaptive parallelism scaling DOWN: retiring sender worker {} (goodput={} Mbps)",
                                    retired_id,
                                    interval_goodput_bps / 1_000_000
                                );
                            }
                        }
                    }
                    ParallelismAction::Hold => {}
                }
            }
        }
    }

    telemetry.set_state(SessionState::Verify);

    // Rescue any files whose worker dropped between UnitCommit and FileVerified
    // so SessionEnd can never succeed while a file remains unfinalized.
    loop {
        let next_pending = {
            let st = shared_state.lock().await;
            st.pending_file_ends
                .iter()
                .next()
                .map(|(&fid, &tot)| (fid, tot))
        };
        let Some((file_id, total_segments)) = next_pending else {
            break;
        };

        let mut verified = false;
        let mut last_err: Option<TransferError> = None;
        loop {
            let stream_opt = retained_streams.lock().await.pop();
            let Some(mut stream) = stream_opt else {
                break;
            };
            match send_and_verify_file_end(
                &mut stream,
                file_id,
                total_segments,
                &shared_state,
                &entries_by_id,
                &telemetry,
            )
            .await
            {
                Ok(()) => {
                    retained_streams.lock().await.push(stream);
                    verified = true;
                    break;
                }
                Err(e) if is_recoverable_stream_drop(&e) => {
                    last_err = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        if !verified {
            return Err(last_err.unwrap_or(TransferError::SessionEnded));
        }
    }

    // 5. Clean session termination via SESSION_END (§6.4)
    let total_done_bytes = telemetry.bytes_done();
    let total_done_files = telemetry.files_done() as u64;

    let session_end = SessionEndPayload {
        files_transferred: total_done_files,
        bytes_transferred: total_done_bytes,
        failures: 0,
    };
    control_stream
        .send_cbor(FrameType::SessionEnd, 0, 0, &session_end)
        .await?;

    let (recv_end_hdr, recv_end) = control_stream
        .recv_cbor::<SessionEndPayload>()
        .await?
        .ok_or(TransferError::SessionEnded)?;

    if recv_end_hdr.ty != FrameType::SessionEnd {
        return Err(TransferError::Wire(WireErrorCode::Protocol));
    }

    drop(retained_streams);
    telemetry.set_state(SessionState::Finish);

    Ok(SenderOutcome {
        files_transferred: total_done_files,
        bytes_transferred: total_done_bytes,
        failures: recv_end.failures,
        wire_bytes: sender_wire_bytes.load(Ordering::Relaxed),
        zstd_used: sender_zstd_used.load(Ordering::Relaxed),
        hash_retries: sender_hash_retries.load(Ordering::Relaxed),
        resumed_bytes: sender_resumed_bytes,
        streams_peak: sender_streams_peak.load(Ordering::Relaxed),
        stage_attribution: telemetry.stage_timers().summarize_sender(),
    })
}

struct PendingSegAck {
    file_id: u32,
    seg_index: u32,
    seg_len: u64,
    cv: [u8; 32],
    total_segments: u32,
}

#[allow(clippy::too_many_arguments)]
async fn recv_one_seg_ack<S>(
    data_stream: &mut FramedRecordStream<S>,
    pending_acks: &mut std::collections::VecDeque<PendingSegAck>,
    ready_files: &mut Vec<(u32, [u8; 32], u32)>,
    q: &WorkQueue,
    shared: &Arc<Mutex<SenderSharedState>>,
    conn_id: usize,
    telem: &TransferTelemetry,
    hash_retries: &AtomicU32,
) -> Result<(), TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let ack = match pending_acks.pop_front() {
        Some(a) => a,
        None => return Ok(()),
    };

    let t_ack = Instant::now();
    let (resp_hdr, _) = recv_frame_with_liveness(data_stream).await?;
    telem
        .stage_timers()
        .add_ack_wait_us(t_ack.elapsed().as_micros() as u64);
    match resp_hdr.ty {
        FrameType::SegmentNack => {
            hash_retries.fetch_add(1, Ordering::Relaxed);
            q.requeue_unit_on_nack(&WorkUnitKey::Segment {
                file_id: ack.file_id,
                seg_index: ack.seg_index,
            })
            .await
            .map_err(TransferError::Wire)?;
        }
        FrameType::UnitCommit => {
            q.mark_completed(&WorkUnitKey::Segment {
                file_id: ack.file_id,
                seg_index: ack.seg_index,
            })
            .await;
            let mut st = shared.lock().await;
            let map = st.completed_segments.entry(ack.file_id).or_default();
            let inserted = map.insert(ack.seg_index, ack.cv).is_none();
            if inserted {
                telem.add_bytes(conn_id, ack.seg_len);
                if map.len() as u32 == ack.total_segments
                    && !st.verified_files.contains(&ack.file_id)
                {
                    st.pending_file_ends.insert(ack.file_id, ack.total_segments);
                    ready_files.push((ack.file_id, ack.cv, ack.total_segments));
                }
            }
        }
        other => {
            return Err(TransferError::Protocol(format!(
                "Unexpected frame after SEGMENT_END: {other:?}"
            )));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn drain_pending_and_verify<S>(
    data_stream: &mut FramedRecordStream<S>,
    pending_acks: &mut std::collections::VecDeque<PendingSegAck>,
    ready_files: &mut Vec<(u32, [u8; 32], u32)>,
    q: &WorkQueue,
    shared: &Arc<Mutex<SenderSharedState>>,
    entries: &HashMap<u32, Entry>,
    telem: &TransferTelemetry,
    conn_id: usize,
    hash_retries: &AtomicU32,
) -> Result<(), TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    while !pending_acks.is_empty() {
        recv_one_seg_ack(
            data_stream,
            pending_acks,
            ready_files,
            q,
            shared,
            conn_id,
            telem,
            hash_retries,
        )
        .await?;
    }

    for (file_id, _last_cv, total_segments) in ready_files.drain(..) {
        send_and_verify_file_end(data_stream, file_id, total_segments, shared, entries, telem)
            .await?;
    }
    Ok(())
}

async fn send_and_verify_file_end<S>(
    data_stream: &mut FramedRecordStream<S>,
    file_id: u32,
    total_segments: u32,
    shared: &Arc<Mutex<SenderSharedState>>,
    entries: &HashMap<u32, Entry>,
    telem: &TransferTelemetry,
) -> Result<(), TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let cvs: Vec<[u8; 32]> = {
        let st = shared.lock().await;
        if st.verified_files.contains(&file_id) {
            return Ok(());
        }
        let map = st
            .completed_segments
            .get(&file_id)
            .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
        map.values().copied().collect()
    };

    let entry = entries
        .get(&file_id)
        .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
    let root = if entry.size == 0 {
        *blake3::hash(&[]).as_bytes()
    } else if total_segments <= 1 {
        *cvs.first()
            .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
    } else {
        reference_or_folded_root(entry.size, None, &cvs)?
    };

    let file_end_hdr = FrameHeader {
        ty: FrameType::FileEnd,
        flags: FrameFlags::empty(),
        unit_id: file_id,
        offset: entry.size,
        len: 32,
    };
    data_stream.send_frame(&file_end_hdr, &root).await?;

    let (ver_hdr, ver_pay) = recv_frame_with_liveness(data_stream).await?;
    if ver_hdr.ty != FrameType::FileVerified || ver_pay.is_empty() {
        return Err(TransferError::Wire(WireErrorCode::Protocol));
    }
    if ver_pay[0] != 0 {
        return Err(TransferError::Wire(WireErrorCode::HashMismatch));
    }

    let first_verify = {
        let mut st = shared.lock().await;
        st.pending_file_ends.remove(&file_id);
        st.verified_files.insert(file_id)
    };
    if first_verify {
        telem.inc_files_done();
    }
    Ok(())
}

struct AbortHandlesGuard(Vec<tokio::task::AbortHandle>);

impl Drop for AbortHandlesGuard {
    fn drop(&mut self) {
        for h in &self.0 {
            h.abort();
        }
    }
}

/// Computes the preflight free-space requirement for an incoming `Offer` (#41e / E2).
///
/// Enforces a safety margin of `max(reserve_bytes, 100 MiB, 1% of destination volume)` above
/// `bytes_est` so incoming transfers never exhaust the host OS volume.
#[must_use]
pub fn compute_preflight_required_bytes(
    bytes_est: u64,
    reserve_bytes: u64,
    total_volume_bytes: Option<u64>,
) -> u64 {
    const MIN_SAFETY_MARGIN_BYTES: u64 = 100 * 1024 * 1024;
    let pct_margin = total_volume_bytes.map_or(0, |total| total / 100);
    let safety_margin = reserve_bytes.max(MIN_SAFETY_MARGIN_BYTES).max(pct_margin);
    bytes_est.saturating_add(safety_margin)
}

/// Returns the number of bytes already allocated on disk for a verified resumable `.pbpart` file.
///
/// Uses `st_blocks * 512` on Unix so sparse fallbacks (e.g. exFAT/FUSE without native `fallocate`)
/// are credited only for blocks actually allocated rather than their logical EOF.
fn allocated_disk_bytes(file: &std::fs::File, logical_size: u64) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        file.metadata()
            .map(|m| m.blocks().saturating_mul(512).min(logical_size))
            .unwrap_or(0)
    }
    #[cfg(windows)]
    {
        // Windows `preallocate_file` uses `FileAllocationInfo` + `SetEndOfFile` without
        // `FSCTL_SET_SPARSE`, so a verified `.pbpart` already holds full cluster allocation.
        file.metadata()
            .map(|m| m.len().min(logical_size))
            .unwrap_or(0)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, logical_size);
        0
    }
}

type SharedSink = Arc<RwLock<Option<Box<dyn FileSink>>>>;

struct ReceiverSharedState {
    entries: HashMap<u32, Entry>,
    packs: HashMap<u32, PackDesc>,
    safe_paths: HashMap<u32, SafeRelativePath>,
    sinks: HashMap<u32, SharedSink>,
    file_keys: HashMap<u32, [u8; 16]>,
    received_cvs: HashMap<u32, BTreeMap<u32, [u8; 32]>>,
    file_bytes_received: HashMap<u32, u64>,
    session_bytes_received: u64,
    declared_session_bytes: u64,
    completed_segments_count: usize,
    duplicate_segment_retries: u32,
    committed_files: HashSet<u32>,
    committed_packs: HashSet<u32>,
    unflushed_bytes: usize,
    last_flush: Instant,
    pending_records: Vec<JournalRecord>,
    /// Verified segments buffered in the Windows sequential reorder buffer, awaiting OS write.
    pending_seg_journal: HashMap<(u32, u64), JournalRecord>,
    /// Offsets already written to the OS file handle (paired with `pending_seg_journal` for race-free handoff).
    flushed_seg_offsets: HashMap<u32, HashSet<u64>>,
    touched_sinks: HashSet<u32>,
    pending_flush: Option<tokio::task::JoinHandle<Result<(), TransferError>>>,
}

impl ReceiverSharedState {
    fn drain_ready_seg_records(&mut self, file_id: u32) -> Vec<JournalRecord> {
        let mut ready_offsets: Vec<u64> = Vec::new();
        if let Some(offsets) = self.flushed_seg_offsets.get(&file_id) {
            for &off in offsets {
                if self.pending_seg_journal.contains_key(&(file_id, off)) {
                    ready_offsets.push(off);
                }
            }
        }
        ready_offsets.sort_unstable();
        let mut records = Vec::with_capacity(ready_offsets.len());
        if let Some(offsets) = self.flushed_seg_offsets.get_mut(&file_id) {
            for off in ready_offsets {
                offsets.remove(&off);
                if let Some(rec) = self.pending_seg_journal.remove(&(file_id, off)) {
                    records.push(rec);
                }
            }
            if offsets.is_empty() {
                self.flushed_seg_offsets.remove(&file_id);
            }
        }
        records
    }
}

async fn flush_group_commit_if_needed(
    shared: &Arc<Mutex<ReceiverSharedState>>,
    journal: &Arc<tokio::sync::Mutex<Journal>>,
    durability: DurabilityMode,
    force: bool,
) -> Result<bool, TransferError> {
    if force {
        let prev_flush = {
            let mut s = shared.lock().await;
            s.pending_flush.take()
        };
        if let Some(handle) = prev_flush {
            handle
                .await
                .map_err(|e| TransferError::Protocol(e.to_string()))??;
        }

        let (touched_sink_entries, mut records, pending_keys_before_flush) = {
            let mut s = shared.lock().await;
            if s.unflushed_bytes == 0
                && s.pending_records.is_empty()
                && s.pending_seg_journal.is_empty()
            {
                return Ok(false);
            }

            let mut sink_ids: HashSet<u32> = std::mem::take(&mut s.touched_sinks);
            let pending_keys_before_flush: Vec<(u32, u64)> =
                s.pending_seg_journal.keys().copied().collect();
            for &(fid, _) in &pending_keys_before_flush {
                sink_ids.insert(fid);
            }
            let touched_sink_entries: Vec<(u32, SharedSink)> = sink_ids
                .into_iter()
                .filter_map(|id| s.sinks.get(&id).cloned().map(|arc| (id, arc)))
                .collect();
            let records = std::mem::take(&mut s.pending_records);
            s.unflushed_bytes = 0;
            s.last_flush = Instant::now();
            (touched_sink_entries, records, pending_keys_before_flush)
        };

        // 1. Drain all buffered writes to OS page cache (even in Fast mode) and sync data before journaling.
        let (flushed_ranges, flushed_sink_ids) = tokio::task::spawn_blocking(move || {
            let mut flushed: Vec<(u32, u64)> = Vec::new();
            let mut flushed_sinks: HashSet<u32> = HashSet::new();
            for (fid, sink_arc) in touched_sink_entries {
                let guard = sink_arc.blocking_read();
                if let Some(ref sink) = *guard {
                    for (off, _len) in sink.flush_buffered_tracked()? {
                        flushed.push((fid, off));
                    }
                    if durability != DurabilityMode::Fast {
                        sink.sync_committed_data()?;
                    }
                    flushed_sinks.insert(fid);
                }
            }
            Ok::<_, TransferError>((flushed, flushed_sinks))
        })
        .await
        .map_err(|e| TransferError::Protocol(e.to_string()))??;

        if !flushed_ranges.is_empty() || !pending_keys_before_flush.is_empty() {
            let mut s = shared.lock().await;
            let mut affected_files: HashSet<u32> = HashSet::new();
            for (fid, off) in flushed_ranges {
                s.flushed_seg_offsets.entry(fid).or_default().insert(off);
                affected_files.insert(fid);
            }
            // Any segment already in pending_seg_journal before flush_buffered_tracked() ran
            // is guaranteed written to the OS (and synced if !Fast) even if a concurrent
            // worker drained the reorder buffer milliseconds earlier.
            for (fid, off) in pending_keys_before_flush {
                if flushed_sink_ids.contains(&fid) {
                    s.flushed_seg_offsets.entry(fid).or_default().insert(off);
                    affected_files.insert(fid);
                }
            }
            for fid in affected_files {
                records.extend(s.drain_ready_seg_records(fid));
            }
        }

        // 2. Persist journal records & sync journal after file data is flushed/synced.
        let j_arc = journal.clone();
        tokio::task::spawn_blocking(move || {
            if !records.is_empty() {
                let mut j = j_arc.blocking_lock();
                let sync_journal = durability != DurabilityMode::Fast;
                j.append_batch(&records, sync_journal)?;
            } else if durability != DurabilityMode::Fast {
                let j = j_arc.blocking_lock();
                j.sync_data()?;
            }

            Ok::<_, TransferError>(())
        })
        .await
        .map_err(|e| TransferError::Protocol(e.to_string()))??;

        return Ok(true);
    }

    // Non-forced periodic checkpoint: run fdatasync + journal batch in the background
    // so incoming data streams never stall waiting to send UNIT_COMMIT.
    let finished_prev = {
        let mut s = shared.lock().await;
        let prev = if s.pending_flush.as_ref().is_some_and(|h| h.is_finished()) {
            s.pending_flush.take()
        } else {
            None
        };

        if s.pending_flush.is_none() {
            #[cfg(target_os = "android")]
            const PERIODIC_FLUSH_BYTES: usize = 16 * 1024 * 1024;
            #[cfg(target_os = "android")]
            const PERIODIC_FLUSH_INTERVAL: Duration = Duration::from_secs(1);
            #[cfg(not(target_os = "android"))]
            const PERIODIC_FLUSH_BYTES: usize = 64 * 1024 * 1024;
            #[cfg(not(target_os = "android"))]
            const PERIODIC_FLUSH_INTERVAL: Duration = Duration::from_secs(2);

            let needs_flush = s.unflushed_bytes >= PERIODIC_FLUSH_BYTES
                || s.last_flush.elapsed() >= PERIODIC_FLUSH_INTERVAL;

            if needs_flush && !(s.unflushed_bytes == 0 && s.pending_records.is_empty()) {
                let touched_sink_arcs: Vec<SharedSink> = s
                    .touched_sinks
                    .iter()
                    .filter_map(|id| s.sinks.get(id).cloned())
                    .collect();
                let records = std::mem::take(&mut s.pending_records);
                s.touched_sinks.clear();
                s.unflushed_bytes = 0;
                s.last_flush = Instant::now();

                let j_arc = journal.clone();
                s.pending_flush = Some(tokio::task::spawn_blocking(move || {
                    if durability != DurabilityMode::Fast {
                        for sink_arc in touched_sink_arcs {
                            let guard = sink_arc.blocking_read();
                            if let Some(ref sink) = *guard {
                                // Sync already-written sequential data without forcing buffered
                                // Windows out-of-order writes ahead of NTFS VDL.
                                sink.sync_committed_data()?;
                            }
                        }
                    }

                    if !records.is_empty() {
                        let mut j = j_arc.blocking_lock();
                        let sync_journal = durability != DurabilityMode::Fast;
                        j.append_batch(&records, sync_journal)?;
                    } else if durability != DurabilityMode::Fast {
                        let j = j_arc.blocking_lock();
                        j.sync_data()?;
                    }

                    Ok::<_, TransferError>(())
                }));
            }
        }
        prev
    };

    if let Some(handle) = finished_prev {
        handle
            .await
            .map_err(|e| TransferError::Protocol(e.to_string()))??;
    }

    Ok(false)
}

/// Runs a receiver session driver over control and data streams (§6.5–§6.12, §7.2, §7.6).
///
/// Preflights space, handles streaming manifest pages, dispatches positional writes
/// to writer pools via `tokio::task::spawn_blocking`, commits to journal, and replies `SESSION_END`.
#[allow(clippy::too_many_arguments)]
pub async fn run_receiver_session<S>(
    control_stream: FramedRecordStream<S>,
    data_streams: Vec<FramedRecordStream<S>>,
    storage_provider: Arc<dyn StorageProvider>,
    journal: Arc<Mutex<Journal>>,
    destination_root: PathBuf,
    sender_peer_id: [u8; 16],
    telemetry: Arc<TransferTelemetry>,
    config: ReceiverConfig,
) -> Result<ReceiverOutcome, TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    run_receiver_session_adaptive(
        control_stream,
        data_streams,
        storage_provider,
        journal,
        destination_root,
        sender_peer_id,
        telemetry,
        config,
        None,
    )
    .await
}

/// Runs a receiver session driver with optional dynamic mid-transfer `JoinData` stream acceptance (#21).
#[allow(clippy::too_many_arguments)]
pub async fn run_receiver_session_adaptive<S>(
    mut control_stream: FramedRecordStream<S>,
    mut data_streams: Vec<FramedRecordStream<S>>,
    storage_provider: Arc<dyn StorageProvider>,
    journal: Arc<Mutex<Journal>>,
    destination_root: PathBuf,
    sender_peer_id: [u8; 16],
    telemetry: Arc<TransferTelemetry>,
    mut config: ReceiverConfig,
    adaptive: Option<ReceiverAdaptiveHooks<S>>,
) -> Result<ReceiverOutcome, TransferError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // 1. Receive OFFER on control stream (§6.7) with up to 120s timeout for interactive human approval
    telemetry.set_state(SessionState::Offer);
    let (offer_hdr, offer) = match tokio::time::timeout(
        Duration::from_secs(120),
        control_stream.recv_cbor::<Offer>(),
    )
    .await
    {
        Ok(Ok(Some(pair))) => pair,
        Ok(Ok(None)) => return Err(TransferError::SessionEnded),
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(TransferError::Wire(WireErrorCode::Timeout)),
    };

    if offer_hdr.ty != FrameType::Offer {
        return Err(TransferError::Wire(WireErrorCode::Protocol));
    }

    // Seed receiver progress totals from the Offer summary so ProgressTick shows
    // accurate files_done / files_total immediately while manifest pages stream (#26).
    telemetry.set_files_total(offer.summary.files_est.min(u32::MAX as u64) as u32);
    telemetry.set_bytes_total(offer.summary.bytes_est);

    let mut storage_provider = storage_provider;
    let mut _destination_root = destination_root;

    let mut enforced_auto_accept: Option<pb_crypto::trust::AutoAcceptPolicy> = None;
    if let Some(ref gate) = config.offer_gate {
        let decision = tokio::select! {
            gate_res = gate(offer.clone()) => {
                match gate_res {
                    Ok(d) => d,
                    Err(code) => {
                        let reply = OfferReply {
                            accept: false,
                            reject_reason: Some(code),
                            dest: None,
                            limits: None,
                            features: OfferReplyFeatures { zstd: false },
                        };
                        let _ = control_stream
                            .send_cbor(FrameType::OfferReply, 0, 0, &reply)
                            .await;
                        return Err(TransferError::OfferRejected(Some(code)));
                    }
                }
            }
            remote_res = control_stream.recv_frame() => {
                match remote_res {
                    Ok(None) | Err(_) => return Err(TransferError::Cancelled),
                    Ok(Some((hdr, _)))
                        if hdr.ty == FrameType::SessionEnd
                            || hdr.ty == FrameType::Error =>
                    {
                        return Err(TransferError::Cancelled);
                    }
                    Ok(Some(_)) => return Err(TransferError::Wire(WireErrorCode::Protocol)),
                }
            }
        };
        if !decision.accept {
            let reply = OfferReply {
                accept: false,
                reject_reason: Some(WireErrorCode::Rejected),
                dest: None,
                limits: None,
                features: OfferReplyFeatures { zstd: false },
            };
            control_stream
                .send_cbor(FrameType::OfferReply, 0, 0, &reply)
                .await?;
            return Err(TransferError::OfferRejected(Some(WireErrorCode::Rejected)));
        }
        if let Some(new_dest) = decision.dest_dir {
            storage_provider = open_storage_provider(&new_dest)
                .map_err(|e| TransferError::Protocol(e.to_string()))?;
            _destination_root = new_dest;
        }
        config.collision_policy = decision.collision_policy;
        enforced_auto_accept = decision.auto_accept_policy;
    }

    // Device-tier entry budget preflight (#41e / E2)
    let max_entries_limit = DeviceMemoryTier::native().max_offer_entries();
    let estimated_entries = offer
        .summary
        .files_est
        .saturating_add(offer.summary.dirs_est);
    if estimated_entries > max_entries_limit {
        let reply = OfferReply {
            accept: false,
            reject_reason: Some(WireErrorCode::Limit),
            dest: None,
            limits: Some(OfferLimits {
                max_entries: max_entries_limit,
                max_depth: 128,
            }),
            features: OfferReplyFeatures { zstd: false },
        };
        control_stream
            .send_cbor(FrameType::OfferReply, 0, 0, &reply)
            .await?;
        return Err(TransferError::Wire(WireErrorCode::Limit));
    }

    // Space preflight: check available space with max(100 MiB, 1% of volume) margin (#41e / E2)
    let prov = storage_provider.clone();
    let (free_space, total_space) = tokio::task::spawn_blocking(move || {
        let free = prov.free_space()?;
        let total = prov.total_space().ok();
        Ok::<_, pb_storage::StorageError>((free, total))
    })
    .await
    .map_err(|e| TransferError::Protocol(e.to_string()))??;

    let required = compute_preflight_required_bytes(
        offer.summary.bytes_est,
        config.reserve_bytes,
        total_space,
    );
    let safety_margin = required.saturating_sub(offer.summary.bytes_est);
    // Only fast-fail at Offer time when there is zero possibility of crediting already-allocated
    // `.pbpart` resumes or skipped files; otherwise enforce exact net-new bytes during Manifest.
    let may_credit_existing_space = {
        let j = journal.lock().await;
        let st = j.state();
        config.collision_policy == CollisionPolicy::Skip
            || !st.completed_segments.is_empty()
            || (config.collision_policy != CollisionPolicy::Overwrite
                && !st.completed_files.is_empty())
    };
    if !may_credit_existing_space && free_space < required {
        let reply = OfferReply {
            accept: false,
            reject_reason: Some(WireErrorCode::NoSpace),
            dest: None,
            limits: None,
            features: OfferReplyFeatures { zstd: false },
        };
        control_stream
            .send_cbor(FrameType::OfferReply, 0, 0, &reply)
            .await?;
        return Err(TransferError::NoSpace {
            required,
            free: free_space,
        });
    }

    // Send positive OFFER_REPLY
    let reply = OfferReply {
        accept: true,
        reject_reason: None,
        dest: Some(DestinationInfo {
            collision_policy: config.collision_policy,
            free_bytes: free_space,
            fs: storage_provider.fs_caps(),
        }),
        limits: Some(OfferLimits {
            max_entries: max_entries_limit,
            max_depth: 128,
        }),
        features: OfferReplyFeatures {
            zstd: offer.features.zstd,
        },
    };
    control_stream
        .send_cbor(FrameType::OfferReply, 0, 0, &reply)
        .await?;

    telemetry.set_state(SessionState::Manifest);

    // 2. Process MANIFEST_PAGEs until MANIFEST_END (§6.8)
    let recv_wire_bytes = Arc::new(AtomicU64::new(0));
    let recv_zstd_used = Arc::new(AtomicBool::new(false));
    let recv_hash_retries = Arc::new(AtomicU32::new(0));
    let mut recv_resumed_bytes: u64 = 0;
    let recv_streams_peak = Arc::new(AtomicU8::new(
        data_streams.len().clamp(1, u8::MAX as usize) as u8
    ));
    let (mut extra_data_rx, on_recv_conns_changed) = match adaptive {
        Some(h) => (Some(h.extra_data_rx), h.on_active_conns_changed),
        None => (None, None),
    };
    let shared = Arc::new(Mutex::new(ReceiverSharedState {
        entries: HashMap::new(),
        packs: HashMap::new(),
        safe_paths: HashMap::new(),
        sinks: HashMap::new(),
        file_keys: HashMap::new(),
        received_cvs: HashMap::new(),
        file_bytes_received: HashMap::new(),
        session_bytes_received: 0,
        declared_session_bytes: 0,
        completed_segments_count: 0,
        duplicate_segment_retries: 0,
        committed_files: HashSet::new(),
        committed_packs: HashSet::new(),
        unflushed_bytes: 0,
        last_flush: Instant::now(),
        pending_records: Vec::new(),
        pending_seg_journal: HashMap::new(),
        flushed_seg_offsets: HashMap::new(),
        touched_sinks: HashSet::new(),
        pending_flush: None,
    }));

    let fs_caps = storage_provider.fs_caps();
    let mut resolver =
        CollisionResolver::new(fs_caps.case_sensitive, fs_caps.normalization_insensitive);
    let mut _total_session_entries = 0u64;
    let mut manifest_entries_seen = 0u64;
    let mut manifest_files_total = 0u32;
    let mut manifest_bytes_total = 0u64;
    let mut manifest_additional_bytes = 0u64;
    let mut newly_created_sink_ids: Vec<u32> = Vec::new();
    let offer_bytes_est = offer.summary.bytes_est;
    let offer_estimate_final = offer.summary.estimate_final;

    loop {
        let (hdr, payload) = control_stream
            .recv_frame()
            .await?
            .ok_or(TransferError::SessionEnded)?;

        if hdr.ty == FrameType::ManifestEnd {
            let end_payload: ManifestEndPayload = pb_proto::decode_cbor(&payload)?;
            _total_session_entries = end_payload.total_entries;
            if manifest_files_total > 0 || manifest_bytes_total > 0 {
                telemetry.set_files_total(manifest_files_total);
                telemetry.set_bytes_total(manifest_bytes_total);
            }
            break;
        }

        if hdr.ty != FrameType::ManifestPage {
            return Err(TransferError::Wire(WireErrorCode::Protocol));
        }

        let page: pb_proto::messages::ManifestPagePayload = pb_proto::decode_cbor(&payload)?;

        // Batched per-manifest-page directory tree, collision, resume, and sink setup (#41e / D1 + E2).
        // Collapses up to 3*N blocking-pool dispatches per page into a single spawn_blocking round trip.
        type SegSinkPrep = (
            u32,
            SafeRelativePath,
            [u8; 16],
            Box<dyn FileSink>,
            Vec<(u32, [u8; 32])>,
            u64,
            bool,
        );
        struct ManifestPageBatchOut {
            resolver: CollisionResolver,
            dispositions: Vec<PerEntryDisposition>,
            entries_seen: u64,
            files_added: u32,
            manifest_bytes_total: u64,
            additional_bytes_total: u64,
            accepted_bytes: u64,
            resumed_bytes: u64,
            recorded_entries: Vec<Entry>,
            pack_meta: Vec<(u32, SafeRelativePath, [u8; 16])>,
            seg_sinks: Vec<SegSinkPrep>,
        }

        let prov_batch = storage_provider.clone();
        let auto_policy_batch = enforced_auto_accept.clone();
        let journal_batch = journal.clone();
        let page_entries = page.entries;
        let fs_max_file_size = fs_caps.max_file_size;
        let collision_policy = config.collision_policy;
        let durability_cfg = config.durability;
        let entries_seen_start = manifest_entries_seen;
        let manifest_bytes_start = manifest_bytes_total;
        let additional_bytes_start = manifest_additional_bytes;

        let batch_res =
            tokio::task::spawn_blocking(move || -> Result<ManifestPageBatchOut, TransferError> {
                let mut dispositions = Vec::with_capacity(page_entries.len());
                let mut recorded_entries = Vec::new();
                let mut pack_meta = Vec::new();
                let mut seg_sinks: Vec<SegSinkPrep> = Vec::new();
                let mut verified_dirs: HashSet<PathBuf> = HashSet::new();
                let mut entries_seen = entries_seen_start;
                let mut files_added = 0u32;
                let mut running_manifest_bytes = manifest_bytes_start;
                let mut running_additional_bytes = additional_bytes_start;
                let mut accepted_bytes = 0u64;
                let mut resumed_bytes = 0u64;
                let journal_guard = journal_batch.blocking_lock();

                for entry in page_entries {
                    entries_seen = entries_seen.saturating_add(1);
                    if entries_seen > max_entries_limit {
                        return Err(TransferError::Wire(WireErrorCode::Limit));
                    }

                    // Validate wire path
                    let safe_path = match SafeRelativePath::from_wire_path(
                        &entry.path,
                        TargetOsProfile::native(),
                    ) {
                        Ok(p) => p,
                        Err(_) => {
                            dispositions.push(PerEntryDisposition {
                                entry_id: entry.id,
                                disposition: EntryDisposition::Reject(WireErrorCode::PathInvalid),
                            });
                            continue;
                        }
                    };

                    // Enforce AutoAcceptPolicy on every nested manifest entry & MODE_EXECUTABLE (APP-SEC-03)
                    if let Some(ref policy) = auto_policy_batch {
                        if entry.kind == EntryKind::File {
                            let leaf_name = safe_path
                                .components()
                                .last()
                                .map(|s| s.as_str())
                                .unwrap_or(entry.path.as_str());
                            let next_bytes = running_manifest_bytes.saturating_add(entry.size);
                            if (entry.mode_flags & Entry::MODE_EXECUTABLE) != 0
                                || !policy.check_offer(next_bytes, &[leaf_name])
                            {
                                return Err(TransferError::Wire(WireErrorCode::Rejected));
                            }
                        }
                    }

                    // Check destination filesystem max file size capability (§6.7, §7.6, §11.2 Corpus C9)
                    if entry.kind == EntryKind::File && entry.size > fs_max_file_size {
                        dispositions.push(PerEntryDisposition {
                            entry_id: entry.id,
                            disposition: EntryDisposition::Reject(WireErrorCode::Unsupported),
                        });
                        continue;
                    }

                    // Directories merge in-place inside the capability sandbox (blocking symlink traversal)
                    if entry.kind == EntryKind::Dir {
                        let dir_path = safe_path.as_path().to_path_buf();
                        let create_res = if verified_dirs.contains(&dir_path) {
                            Ok(())
                        } else {
                            prov_batch
                                .reject_symlink_components(&dir_path)
                                .and_then(|()| prov_batch.create_dir_all(&dir_path))
                        };
                        match create_res {
                            Ok(()) => {
                                verified_dirs.insert(dir_path);
                                dispositions.push(PerEntryDisposition {
                                    entry_id: entry.id,
                                    disposition: EntryDisposition::New,
                                });
                            }
                            Err(_) => dispositions.push(PerEntryDisposition {
                                entry_id: entry.id,
                                disposition: EntryDisposition::Reject(WireErrorCode::PathInvalid),
                            }),
                        }
                        continue;
                    }

                    // Enforce strict manifest byte ceiling against Offer summary / free space (#41e / E2)
                    files_added = files_added.saturating_add(1);
                    running_manifest_bytes = running_manifest_bytes
                        .checked_add(entry.size)
                        .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                    if offer_estimate_final && running_manifest_bytes > offer_bytes_est {
                        return Err(TransferError::Wire(WireErrorCode::Limit));
                    }

                    // Record manifest entry metadata even if skipped so mixed small-file packs stay offset-aligned
                    recorded_entries.push(entry.clone());

                    // Reject pre-existing symlink components before collision check or allocation
                    if prov_batch
                        .reject_symlink_components(safe_path.as_path())
                        .is_err()
                    {
                        dispositions.push(PerEntryDisposition {
                            entry_id: entry.id,
                            disposition: EntryDisposition::Reject(WireErrorCode::PathInvalid),
                        });
                        continue;
                    }

                    let file_key =
                        compute_file_key(&sender_peer_id, &entry.path, entry.size, entry.mtime_ns);

                    // Crash-resume idempotency (§6.11)
                    if collision_policy != CollisionPolicy::Overwrite
                        && journal_guard.state().completed_files.contains(&file_key)
                    {
                        if let Ok(meta) = prov_batch.file_metadata(safe_path.as_path()) {
                            if meta.is_file() && meta.len() == entry.size {
                                dispositions.push(PerEntryDisposition {
                                    entry_id: entry.id,
                                    disposition: EntryDisposition::Skip(SkipReason::Identical),
                                });
                                continue;
                            }
                        }
                    }

                    // Resolve file naming collisions against both in-session allocations and existing disk files
                    let resolved_path = match resolver.resolve_path_with_disk(
                        &safe_path,
                        collision_policy,
                        |candidate| prov_batch.path_exists(candidate),
                    ) {
                        Ok(p) => p,
                        Err(pb_storage::StorageError::CollisionSkip(_)) => {
                            let mut reason = SkipReason::Exists;
                            if let Ok(meta) = prov_batch.file_metadata(safe_path.as_path()) {
                                if meta.is_file() && meta.len() == entry.size {
                                    if let Ok(modified) = meta.modified() {
                                        let std_sys = modified;
                                        if let Ok(dur) =
                                            std_sys.duration_since(std::time::UNIX_EPOCH)
                                        {
                                            let disk_secs = dur.as_secs() as i64;
                                            let entry_secs = entry.mtime_ns / 1_000_000_000;
                                            if disk_secs == entry_secs {
                                                reason = SkipReason::Identical;
                                            }
                                        }
                                    }
                                }
                            }
                            dispositions.push(PerEntryDisposition {
                                entry_id: entry.id,
                                disposition: EntryDisposition::Skip(reason),
                            });
                            continue;
                        }
                        Err(e) => return Err(TransferError::Storage(e)),
                    };

                    // Pack-lane small files are written and finalized atomically on PackEnd
                    if entry.lane == Lane::Pack {
                        if entry.size > 0 {
                            let next_additional = running_additional_bytes
                                .checked_add(entry.size)
                                .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                            let req = next_additional.saturating_add(safety_margin);
                            if req > free_space {
                                for (_, _, _, s, _, _, was_resumed) in seg_sinks {
                                    if !was_resumed {
                                        let _ = s.abort(false);
                                    }
                                }
                                return Err(TransferError::NoSpace {
                                    required: req,
                                    free: free_space,
                                });
                            }
                            running_additional_bytes = next_additional;
                        }
                        accepted_bytes = accepted_bytes.saturating_add(entry.size);
                        pack_meta.push((entry.id, resolved_path, file_key));
                        dispositions.push(PerEntryDisposition {
                            entry_id: entry.id,
                            disposition: EntryDisposition::New,
                        });
                        continue;
                    }

                    let mut is_resumed = false;
                    let mut resume_bitmap = None;
                    let mut resumed_cvs = Vec::new();
                    let mut file_resumed_bytes = 0u64;
                    let mut resumed_allocated_bytes = 0u64;

                    // Check if .part file exists for resume strictly inside cap_std root (§6.11)
                    let mut part_os = resolved_path.as_path().as_os_str().to_os_string();
                    part_os.push(".pbpart");
                    let part_rel_path = PathBuf::from(part_os);

                    if let Ok(part_file) = prov_batch.open_existing_file(&part_rel_path) {
                        if let Ok(Some(bitmap)) =
                            journal_guard.verify_resume_bitmap(&file_key, &part_file, entry.size)
                        {
                            is_resumed = true;
                            resumed_allocated_bytes = allocated_disk_bytes(&part_file, entry.size);
                            if let Some(map) =
                                journal_guard.state().completed_segments.get(&file_key)
                            {
                                for (&idx, &hash) in map {
                                    if is_segment_complete(&bitmap, idx) {
                                        resumed_cvs.push((idx, hash));
                                    }
                                }
                            }
                            let total_segs = if entry.size == 0 {
                                0
                            } else {
                                entry.size.div_ceil(SEGMENT_LEN) as u32
                            };
                            for seg_idx in 0..total_segs {
                                if is_segment_complete(&bitmap, seg_idx) {
                                    let seg_start = seg_idx as u64 * SEGMENT_LEN;
                                    let seg_len = std::cmp::min(
                                        SEGMENT_LEN,
                                        entry.size.saturating_sub(seg_start),
                                    );
                                    file_resumed_bytes = file_resumed_bytes.saturating_add(seg_len);
                                }
                            }
                            resume_bitmap = Some(bitmap);
                        }
                    }

                    // Enforce net-new disk space before creating/preallocating a new sink.
                    // Already-allocated resumable `.pbpart` bytes require zero extra space.
                    let entry_additional = entry.size.saturating_sub(resumed_allocated_bytes);
                    if entry_additional > 0 {
                        let next_additional = running_additional_bytes
                            .checked_add(entry_additional)
                            .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                        let req = next_additional.saturating_add(safety_margin);
                        if req > free_space {
                            for (_, _, _, s, _, _, was_resumed) in seg_sinks {
                                if !was_resumed {
                                    let _ = s.abort(false);
                                }
                            }
                            return Err(TransferError::NoSpace {
                                required: req,
                                free: free_space,
                            });
                        }
                        running_additional_bytes = next_additional;
                    }

                    let sink = prov_batch
                        .create_sink(&resolved_path, entry.size, is_resumed, durability_cfg)
                        .map_err(TransferError::Storage)?;

                    accepted_bytes = accepted_bytes.saturating_add(entry.size);
                    resumed_bytes = resumed_bytes.saturating_add(file_resumed_bytes);
                    seg_sinks.push((
                        entry.id,
                        resolved_path,
                        file_key,
                        sink,
                        resumed_cvs,
                        file_resumed_bytes,
                        is_resumed,
                    ));

                    if let Some(bitmap) = resume_bitmap {
                        dispositions.push(PerEntryDisposition {
                            entry_id: entry.id,
                            disposition: EntryDisposition::Resume { bitmap },
                        });
                    } else {
                        dispositions.push(PerEntryDisposition {
                            entry_id: entry.id,
                            disposition: EntryDisposition::New,
                        });
                    }
                }

                Ok(ManifestPageBatchOut {
                    resolver,
                    dispositions,
                    entries_seen,
                    files_added,
                    manifest_bytes_total: running_manifest_bytes,
                    additional_bytes_total: running_additional_bytes,
                    accepted_bytes,
                    resumed_bytes,
                    recorded_entries,
                    pack_meta,
                    seg_sinks,
                })
            })
            .await
            .map_err(|e| TransferError::Protocol(e.to_string()))?;

        let batch = match batch_res {
            Ok(b) => b,
            Err(TransferError::NoSpace { required, free }) => {
                // Clean up only newly created sinks from earlier pages; keep resumable .pbpart files intact.
                let sinks_to_abort: Vec<SharedSink> = {
                    let mut s = shared.lock().await;
                    newly_created_sink_ids
                        .drain(..)
                        .filter_map(|id| s.sinks.remove(&id))
                        .collect()
                };
                if !sinks_to_abort.is_empty() {
                    let _ = tokio::task::spawn_blocking(move || {
                        for sink_arc in sinks_to_abort {
                            if let Some(sink) = sink_arc.blocking_write().take() {
                                let _ = sink.abort(false);
                            }
                        }
                    })
                    .await;
                }
                let err_pay = pb_proto::messages::ErrorPayload {
                    code: WireErrorCode::NoSpace,
                    detail: format!(
                        "Insufficient free space: required {required} bytes, available {free} bytes"
                    ),
                };
                let _ = control_stream
                    .send_cbor(FrameType::Error, 0, 0, &err_pay)
                    .await;
                return Err(TransferError::NoSpace { required, free });
            }
            Err(e) => return Err(e),
        };

        resolver = batch.resolver;
        let dispositions = batch.dispositions;
        manifest_entries_seen = batch.entries_seen;
        manifest_files_total = manifest_files_total.saturating_add(batch.files_added);
        manifest_bytes_total = batch.manifest_bytes_total;
        manifest_additional_bytes = batch.additional_bytes_total;
        recv_resumed_bytes = recv_resumed_bytes.saturating_add(batch.resumed_bytes);

        // Commit the entire manifest page into shared receiver state under one lock
        {
            let mut s = shared.lock().await;
            s.declared_session_bytes = s
                .declared_session_bytes
                .saturating_add(batch.accepted_bytes);
            s.session_bytes_received = s.session_bytes_received.saturating_add(batch.resumed_bytes);
            for entry in batch.recorded_entries {
                s.entries.insert(entry.id, entry);
            }
            for (eid, resolved_path, file_key) in batch.pack_meta {
                s.safe_paths.insert(eid, resolved_path);
                s.file_keys.insert(eid, file_key);
            }
            for (
                eid,
                resolved_path,
                file_key,
                sink,
                resumed_cvs,
                file_resumed_bytes,
                was_resumed,
            ) in batch.seg_sinks
            {
                if !was_resumed {
                    newly_created_sink_ids.push(eid);
                }
                s.safe_paths.insert(eid, resolved_path);
                s.file_keys.insert(eid, file_key);
                s.sinks.insert(eid, Arc::new(RwLock::new(Some(sink))));
                if !resumed_cvs.is_empty() {
                    let cv_map = s.received_cvs.entry(eid).or_default();
                    for (idx, hash) in resumed_cvs {
                        cv_map.insert(idx, hash);
                    }
                }
                if file_resumed_bytes > 0 {
                    s.file_bytes_received.insert(eid, file_resumed_bytes);
                }
            }
            for pack in &page.packs {
                s.packs.insert(pack.pack_id, pack.clone());
            }
        }

        let ack = ManifestAckPayload {
            page_no: page.page_no,
            dispositions,
        };
        control_stream
            .send_cbor(FrameType::ManifestAck, page.page_no, 0, &ack)
            .await?;
    }

    telemetry.set_state(SessionState::Stream);

    // 3. Multi-stream data workers (drain any streams joined during Offer/Manifest first)
    if let Some(ref mut rx) = extra_data_rx {
        while let Ok(extra) = rx.try_recv() {
            data_streams.push(extra);
        }
    }
    let mut worker_handles = Vec::new();
    let mut worker_abort_guard = AbortHandlesGuard(Vec::new());
    let (err_tx, mut err_rx) = tokio::sync::mpsc::channel::<TransferError>(1);
    let durability = config.durability;
    let num_data = data_streams.len().max(1);
    let active_workers = Arc::new(AtomicUsize::new(num_data));
    recv_streams_peak.fetch_max(num_data.clamp(1, u8::MAX as usize) as u8, Ordering::Relaxed);
    if let Some(ref cb) = on_recv_conns_changed {
        cb(num_data.clamp(1, u8::MAX as usize) as u8);
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_receiver_worker<S>(
        conn_id: usize,
        mut data_stream: FramedRecordStream<S>,
        shared: Arc<Mutex<ReceiverSharedState>>,
        journal: Arc<Mutex<Journal>>,
        prov: Arc<dyn StorageProvider>,
        telem: Arc<TransferTelemetry>,
        durability: DurabilityMode,
        untrusted_quarantine: bool,
        abort_cap: Option<usize>,
        worker_err_tx: tokio::sync::mpsc::Sender<TransferError>,
        active_workers: Arc<AtomicUsize>,
        wire_bytes_r: Arc<AtomicU64>,
        zstd_used_r: Arc<AtomicBool>,
        hash_retries_r: Arc<AtomicU32>,
        in_flight_bytes: Arc<AtomicUsize>,
        in_flight_mem_limit: usize,
        on_conns_changed: Option<ActiveConnsChangedFn>,
    ) -> tokio::task::JoinHandle<()>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        tokio::spawn(async move {
            let res: Result<(), TransferError> = async {
                let mut segment_buffers: HashMap<(u32, u64), Vec<u8>> = HashMap::new();
                let mut pack_buffers: HashMap<u32, Vec<u8>> = HashMap::new();
                let mut mem_guard = InFlightMemGuard::new(in_flight_bytes, in_flight_mem_limit);

                loop {
                    let t_recv = Instant::now();
                    let frame_res = match tokio::time::timeout(
                        Duration::from_secs(10),
                        data_stream.recv_frame(),
                    )
                    .await
                    {
                        Ok(Ok(res)) => res,
                        Ok(Err(e)) => return Err(e),
                        Err(_) => return Err(TransferError::Wire(WireErrorCode::Timeout)),
                    };
                    telem
                        .stage_timers()
                        .add_recv_wait_us(t_recv.elapsed().as_micros() as u64);

                    let (hdr, payload) = match frame_res {
                        Some(pair) => pair,
                        None => break, // Connection closed cleanly
                    };

                    match hdr.ty {
                        FrameType::Ping => {
                            let pong_hdr = FrameHeader {
                                ty: FrameType::Pong,
                                flags: FrameFlags::empty(),
                                unit_id: hdr.unit_id,
                                offset: hdr.offset,
                                len: payload.len() as u32,
                            };
                            data_stream.send_frame(&pong_hdr, &payload).await?;
                        }
                        FrameType::Pong => {
                            // Keepalive pong received
                        }
                        FrameType::FileChunk => {
                            let seg_offset = (hdr.offset / SEGMENT_LEN) * SEGMENT_LEN;
                            let entry_size = {
                                let s = shared.lock().await;
                                s.entries
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .size
                            };
                            if hdr.offset > entry_size || seg_offset > entry_size {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }
                            let expected_seg_len =
                                std::cmp::min(SEGMENT_LEN, entry_size - seg_offset) as usize;
                            let already_buffered = segment_buffers
                                .get(&(hdr.unit_id, seg_offset))
                                .map_or(0, Vec::len);
                            let remaining_in_seg =
                                expected_seg_len
                                    .checked_sub(already_buffered)
                                    .ok_or(TransferError::Wire(WireErrorCode::Limit))?;

                            wire_bytes_r.fetch_add(payload.len() as u64, Ordering::Relaxed);
                            let (uncomp_opt, added_len) = if hdr.flags.is_zstd() {
                                zstd_used_r.store(true, Ordering::Relaxed);
                                let t_dec = Instant::now();
                                let uncomp_bytes = if payload.len() >= 16_384 {
                                    let p_owned = payload.clone();
                                    tokio::task::spawn_blocking(move || {
                                        decompress_bounded(&p_owned, remaining_in_seg)
                                    })
                                    .await
                                    .map_err(|e| TransferError::Protocol(e.to_string()))??
                                } else {
                                    decompress_bounded(&payload, remaining_in_seg)?
                                };
                                telem
                                    .stage_timers()
                                    .add_decrypt_us(t_dec.elapsed().as_micros() as u64);
                                let len = uncomp_bytes.len();
                                (Some(uncomp_bytes), len)
                            } else {
                                if payload.len() > remaining_in_seg {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                (None, payload.len())
                            };
                            mem_guard.try_reserve(added_len)?;
                            let seg_buf = segment_buffers
                                .entry((hdr.unit_id, seg_offset))
                                .or_insert_with(|| Vec::with_capacity(expected_seg_len));
                            if let Some(ref uncomp_bytes) = uncomp_opt {
                                seg_buf.extend_from_slice(uncomp_bytes);
                            } else {
                                seg_buf.extend_from_slice(&payload);
                            }
                            telem.add_bytes(conn_id, added_len as u64);
                        }
                        FrameType::SegmentEnd => {
                            let seg_offset = hdr.offset;
                            let expected_cv: [u8; 32] = payload
                                .as_ref()
                                .try_into()
                                .map_err(|_| TransferError::Wire(WireErrorCode::Protocol))?;

                            let seg_bytes = segment_buffers
                                .remove(&(hdr.unit_id, seg_offset))
                                .unwrap_or_default();
                            mem_guard.release(seg_bytes.len());

                            let (entry_size, total_segments) = {
                                let s = shared.lock().await;
                                let entry = s
                                    .entries
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                (
                                    entry.size,
                                    if entry.size == 0 {
                                        0
                                    } else {
                                        entry.size.div_ceil(SEGMENT_LEN) as u32
                                    },
                                )
                            };

                            if entry_size == 0
                                || seg_offset % SEGMENT_LEN != 0
                                || seg_offset >= entry_size
                            {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }
                            let expected_seg_len =
                                std::cmp::min(SEGMENT_LEN, entry_size - seg_offset) as usize;
                            if seg_bytes.len() != expected_seg_len {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }

                            let seg_index = (seg_offset / SEGMENT_LEN) as u32;
                            let seg_len = seg_bytes.len();

                            // Idempotent SegmentEnd failover: if a dropped stream committed this segment
                            // before the sender read UnitCommit, verify the retried bytes match the
                            // committed CV, roll back duplicate FileChunk telemetry bytes, and re-ACK
                            // without re-writing or failing with Limit (bounded to 128 retries/session).
                            let existing_cv_opt = {
                                let s = shared.lock().await;
                                s.received_cvs
                                    .get(&hdr.unit_id)
                                    .and_then(|m| m.get(&seg_index))
                                    .copied()
                            };
                            if let Some(existing_cv) = existing_cv_opt {
                                let computed_cv = tokio::task::spawn_blocking(move || {
                                    if total_segments <= 1 {
                                        *blake3::hash(&seg_bytes).as_bytes()
                                    } else {
                                        pb_crypto::hash::segment_cv(seg_index as u64, &seg_bytes)
                                    }
                                })
                                .await
                                .map_err(|e| TransferError::Protocol(e.to_string()))?;

                                telem.sub_bytes(conn_id, seg_len as u64);

                                if computed_cv != expected_cv || computed_cv != existing_cv {
                                    hash_retries_r.fetch_add(1, Ordering::Relaxed);
                                    let nack_hdr = FrameHeader {
                                        ty: FrameType::SegmentNack,
                                        flags: FrameFlags::empty(),
                                        unit_id: hdr.unit_id,
                                        offset: seg_offset,
                                        len: 1,
                                    };
                                    data_stream
                                        .send_frame(
                                            &nack_hdr,
                                            &[WireErrorCode::HashMismatch.as_u8()],
                                        )
                                        .await?;
                                    continue;
                                }

                                {
                                    let mut s = shared.lock().await;
                                    if s.duplicate_segment_retries >= 128 {
                                        return Err(TransferError::Wire(WireErrorCode::Limit));
                                    }
                                    s.duplicate_segment_retries += 1;
                                }

                                let commit_hdr = FrameHeader {
                                    ty: FrameType::UnitCommit,
                                    flags: FrameFlags::empty(),
                                    unit_id: hdr.unit_id,
                                    offset: seg_offset,
                                    len: 0,
                                };
                                data_stream.send_frame(&commit_hdr, &[]).await?;
                                continue;
                            }

                            // Grab sink handle before offloading BLAKE3 verification + pwrite together
                            // in one spawn_blocking task so Tokio async workers stay unblocked and
                            // L2/L3 cache remains warm between hash and write (#22).
                            let (sink_arc, file_key) = {
                                let s = shared.lock().await;
                                let sink = s
                                    .sinks
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .clone();
                                let key = *s
                                    .file_keys
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                (sink, key)
                            };

                            let telem_blk = telem.clone();
                            let verified_cv = tokio::task::spawn_blocking(move || {
                                let t_hash = Instant::now();
                                let computed_cv = if total_segments <= 1 {
                                    *blake3::hash(&seg_bytes).as_bytes()
                                } else {
                                    pb_crypto::hash::segment_cv(seg_index as u64, &seg_bytes)
                                };
                                telem_blk
                                    .stage_timers()
                                    .add_hash_us(t_hash.elapsed().as_micros() as u64);
                                if computed_cv != expected_cv {
                                    return Ok::<
                                        Option<([u8; 32], Vec<(u64, usize)>)>,
                                        TransferError,
                                    >(None);
                                }
                                let t_write = Instant::now();
                                let guard = sink_arc.blocking_read();
                                let sink = guard
                                    .as_ref()
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                let written_ranges =
                                    sink.write_at_tracked(seg_offset, &seg_bytes)?;
                                telem_blk
                                    .stage_timers()
                                    .add_write_us(t_write.elapsed().as_micros() as u64);
                                Ok(Some((computed_cv, written_ranges)))
                            })
                            .await
                            .map_err(|e| TransferError::Protocol(e.to_string()))??;

                            let Some((computed_cv, written_ranges)) = verified_cv else {
                                telem.sub_bytes(conn_id, seg_len as u64);
                                hash_retries_r.fetch_add(1, Ordering::Relaxed);
                                let nack_hdr = FrameHeader {
                                    ty: FrameType::SegmentNack,
                                    flags: FrameFlags::empty(),
                                    unit_id: hdr.unit_id,
                                    offset: seg_offset,
                                    len: 1,
                                };
                                data_stream
                                    .send_frame(&nack_hdr, &[WireErrorCode::HashMismatch.as_u8()])
                                    .await?;
                                continue;
                            };

                            let (count, force_flush, ready_seg_recs) = {
                                let mut s = shared.lock().await;
                                if let Some(&existing_cv) = s
                                    .received_cvs
                                    .get(&hdr.unit_id)
                                    .and_then(|m| m.get(&seg_index))
                                {
                                    if existing_cv == computed_cv
                                        && s.duplicate_segment_retries < 128
                                    {
                                        s.duplicate_segment_retries += 1;
                                        drop(s);
                                        telem.sub_bytes(conn_id, seg_len as u64);
                                        let commit_hdr = FrameHeader {
                                            ty: FrameType::UnitCommit,
                                            flags: FrameFlags::empty(),
                                            unit_id: hdr.unit_id,
                                            offset: seg_offset,
                                            len: 0,
                                        };
                                        data_stream.send_frame(&commit_hdr, &[]).await?;
                                        continue;
                                    }
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                let next_file_bytes = s
                                    .file_bytes_received
                                    .get(&hdr.unit_id)
                                    .copied()
                                    .unwrap_or(0)
                                    .checked_add(seg_len as u64)
                                    .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                                if next_file_bytes > entry_size {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                let next_session_bytes = s
                                    .session_bytes_received
                                    .checked_add(seg_len as u64)
                                    .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                                if next_session_bytes > s.declared_session_bytes {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                s.file_bytes_received.insert(hdr.unit_id, next_file_bytes);
                                s.session_bytes_received = next_session_bytes;
                                s.received_cvs
                                    .entry(hdr.unit_id)
                                    .or_default()
                                    .insert(seg_index, computed_cv);
                                s.completed_segments_count += 1;
                                s.unflushed_bytes += seg_len;
                                s.touched_sinks.insert(hdr.unit_id);

                                let seg_rec = JournalRecord {
                                    record_type: JournalRecordType::SegDone,
                                    key: file_key,
                                    seg_index,
                                    hash: computed_cv,
                                };
                                // Strict data-before-journal invariant: only emit SegDone records
                                // once their bytes have been written to the OS file handle.
                                let ready_recs = if written_ranges.len() == 1
                                    && written_ranges[0].0 == seg_offset
                                    && s.pending_seg_journal.is_empty()
                                    && s.flushed_seg_offsets.is_empty()
                                {
                                    vec![seg_rec]
                                } else {
                                    s.pending_seg_journal
                                        .insert((hdr.unit_id, seg_offset), seg_rec);
                                    if !written_ranges.is_empty() {
                                        let set =
                                            s.flushed_seg_offsets.entry(hdr.unit_id).or_default();
                                        for (off, _len) in written_ranges {
                                            set.insert(off);
                                        }
                                    }
                                    s.drain_ready_seg_records(hdr.unit_id)
                                };

                                let force = if let Some(abort_limit) = abort_cap {
                                    s.completed_segments_count >= abort_limit
                                } else {
                                    false
                                };
                                (s.completed_segments_count, force, ready_recs)
                            };

                            // Persist SegDone immediately to OS page cache (no fsync stall) for
                            // every segment whose bytes are now written to the OS handle.
                            if !ready_seg_recs.is_empty() {
                                let mut j = journal.lock().await;
                                j.append_batch(&ready_seg_recs, false)?;
                            }

                            // Group Commit Invariant J1: Flush every 64 MiB, 1s, or abort trigger
                            let t_fsync = Instant::now();
                            flush_group_commit_if_needed(
                                &shared,
                                &journal,
                                durability,
                                force_flush,
                            )
                            .await?;
                            telem
                                .stage_timers()
                                .add_journal_fsync_us(t_fsync.elapsed().as_micros() as u64);

                            // Send UNIT_COMMIT
                            let commit_hdr = FrameHeader {
                                ty: FrameType::UnitCommit,
                                flags: FrameFlags::empty(),
                                unit_id: 0,
                                offset: seg_offset,
                                len: 0,
                            };
                            let t_commit = Instant::now();
                            data_stream.send_frame(&commit_hdr, &[]).await?;
                            telem
                                .stage_timers()
                                .add_commit_send_us(t_commit.elapsed().as_micros() as u64);

                            // Check test hook for mid-transfer abort after commit is sent
                            if let Some(abort_limit) = abort_cap {
                                if count >= abort_limit {
                                    return Err(TransferError::Cancelled);
                                }
                            }
                        }
                        FrameType::FileEnd => {
                            let expected_root: [u8; 32] = payload
                                .as_ref()
                                .try_into()
                                .map_err(|_| TransferError::Wire(WireErrorCode::Protocol))?;

                            // Idempotent FileEnd: if a surviving stream retries FileEnd after a prior
                            // stream dropped post-finalize, immediately acknowledge without re-finalizing.
                            if shared.lock().await.committed_files.contains(&hdr.unit_id) {
                                let ver_hdr = FrameHeader {
                                    ty: FrameType::FileVerified,
                                    flags: FrameFlags::empty(),
                                    unit_id: hdr.unit_id,
                                    offset: 0,
                                    len: 1,
                                };
                                data_stream.send_frame(&ver_hdr, &[0]).await?;
                                continue;
                            }

                            // Flush pending segment commits before finalizing file
                            flush_group_commit_if_needed(&shared, &journal, durability, true)
                                .await?;

                            let (entry, file_key, cvs, sink_arc) = {
                                let s = shared.lock().await;
                                let entry = s
                                    .entries
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .clone();
                                let file_key = *s
                                    .file_keys
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                let cv_map = s
                                    .received_cvs
                                    .get(&hdr.unit_id)
                                    .cloned()
                                    .unwrap_or_default();
                                let cvs: Vec<[u8; 32]> = cv_map.values().copied().collect();
                                let sink_arc = s
                                    .sinks
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .clone();
                                (entry, file_key, cvs, sink_arc)
                            };

                            if hdr.offset != entry.size {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }
                            let expected_segments = if entry.size == 0 {
                                0usize
                            } else {
                                entry.size.div_ceil(SEGMENT_LEN) as usize
                            };
                            if cvs.len() != expected_segments {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }

                            let computed_root = if entry.size == 0 {
                                *blake3::hash(&[]).as_bytes()
                            } else if cvs.len() == 1 {
                                cvs[0]
                            } else {
                                reference_or_folded_root(entry.size, None, &cvs)?
                            };

                            if computed_root != expected_root {
                                let ver_hdr = FrameHeader {
                                    ty: FrameType::FileVerified,
                                    flags: FrameFlags::empty(),
                                    unit_id: hdr.unit_id,
                                    offset: 0,
                                    len: 1,
                                };
                                data_stream.send_frame(&ver_hdr, &[1]).await?;
                                return Err(TransferError::HashMismatch {
                                    expected: hex::encode(expected_root),
                                    actual: hex::encode(computed_root),
                                });
                            }

                            // Clear any per-file reorder journal tracking before finalizing
                            {
                                let mut s = shared.lock().await;
                                s.flushed_seg_offsets.remove(&hdr.unit_id);
                                s.pending_seg_journal
                                    .retain(|&(fid, _), _| fid != hdr.unit_id);
                            }

                            // Finalize sink in spawn_blocking with durability fsync
                            let j_arc = journal.clone();
                            let quarantine = untrusted_quarantine;
                            tokio::task::spawn_blocking(move || {
                                let mut guard = sink_arc.blocking_write();
                                let sink = guard
                                    .take()
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                sink.finalize(Some(entry.mtime_ns), quarantine)?;

                                let mut j = j_arc.blocking_lock();
                                let sync_journal = durability != DurabilityMode::Fast;
                                j.append_batch(
                                    &[JournalRecord {
                                        record_type: JournalRecordType::FileDone,
                                        key: file_key,
                                        seg_index: 0,
                                        hash: computed_root,
                                    }],
                                    sync_journal,
                                )?;
                                Ok::<_, TransferError>(())
                            })
                            .await
                            .map_err(|e| TransferError::Protocol(e.to_string()))??;

                            {
                                let mut s = shared.lock().await;
                                s.committed_files.insert(hdr.unit_id);
                            }
                            telem.inc_files_done();

                            let ver_hdr = FrameHeader {
                                ty: FrameType::FileVerified,
                                flags: FrameFlags::empty(),
                                unit_id: hdr.unit_id,
                                offset: 0,
                                len: 1,
                            };
                            data_stream.send_frame(&ver_hdr, &[0]).await?;
                        }
                        FrameType::PackBlock => {
                            let expected_pack_len = {
                                let s = shared.lock().await;
                                s.packs
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .total_bytes
                            };
                            if expected_pack_len > 12 * 1024 * 1024 {
                                return Err(TransferError::Wire(WireErrorCode::Limit));
                            }
                            let expected_pack_len = expected_pack_len as usize;
                            let already_buffered =
                                pack_buffers.get(&hdr.unit_id).map_or(0, Vec::len);
                            let remaining_in_pack = expected_pack_len
                                .checked_sub(already_buffered)
                                .ok_or(TransferError::Wire(WireErrorCode::Limit))?;

                            wire_bytes_r.fetch_add(payload.len() as u64, Ordering::Relaxed);
                            let uncomp_bytes = if hdr.flags.is_zstd() {
                                zstd_used_r.store(true, Ordering::Relaxed);
                                let t_dec = Instant::now();
                                let dec = if payload.len() >= 16_384 {
                                    let p_owned = payload.clone();
                                    tokio::task::spawn_blocking(move || {
                                        decompress_bounded(&p_owned, remaining_in_pack)
                                    })
                                    .await
                                    .map_err(|e| TransferError::Protocol(e.to_string()))??
                                } else {
                                    decompress_bounded(&payload, remaining_in_pack)?
                                };
                                telem
                                    .stage_timers()
                                    .add_decrypt_us(t_dec.elapsed().as_micros() as u64);
                                dec
                            } else {
                                if payload.len() > remaining_in_pack {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                payload.to_vec()
                            };

                            mem_guard.try_reserve(uncomp_bytes.len())?;
                            pack_buffers
                                .entry(hdr.unit_id)
                                .or_default()
                                .extend_from_slice(&uncomp_bytes);
                            telem.add_bytes(conn_id, uncomp_bytes.len() as u64);
                        }
                        FrameType::PackEnd => {
                            let expected_hash: [u8; 32] = payload
                                .as_ref()
                                .try_into()
                                .map_err(|_| TransferError::Wire(WireErrorCode::Protocol))?;

                            let pack_desc = {
                                let s = shared.lock().await;
                                s.packs
                                    .get(&hdr.unit_id)
                                    .ok_or(TransferError::Wire(WireErrorCode::Protocol))?
                                    .clone()
                            };

                            let pack_bytes = pack_buffers.remove(&hdr.unit_id).unwrap_or_default();
                            mem_guard.release(pack_bytes.len());
                            if hdr.offset != pack_desc.total_bytes
                                || pack_bytes.len() as u64 != pack_desc.total_bytes
                            {
                                return Err(TransferError::Wire(WireErrorCode::Protocol));
                            }

                            let computed_hash = *blake3::hash(&pack_bytes).as_bytes();

                            if computed_hash != expected_hash {
                                return Err(TransferError::HashMismatch {
                                    expected: hex::encode(expected_hash),
                                    actual: hex::encode(computed_hash),
                                });
                            }

                            // Flush pending segment commits before pack finalization
                            flush_group_commit_if_needed(&shared, &journal, durability, true)
                                .await?;

                            let (entries_map, paths_map, keys_map) = {
                                let mut s = shared.lock().await;
                                if s.committed_packs.contains(&hdr.unit_id) {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                let mut seen_members = std::collections::HashSet::with_capacity(
                                    pack_desc.members.len(),
                                );
                                let mut pack_accepted_bytes = 0u64;
                                for &mid in &pack_desc.members {
                                    if !seen_members.insert(mid) {
                                        return Err(TransferError::Wire(WireErrorCode::Protocol));
                                    }
                                    let m_entry = s
                                        .entries
                                        .get(&mid)
                                        .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                    if s.safe_paths.contains_key(&mid) {
                                        let prev =
                                            s.file_bytes_received.get(&mid).copied().unwrap_or(0);
                                        let next = prev
                                            .checked_add(m_entry.size)
                                            .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                                        if next > m_entry.size {
                                            return Err(TransferError::Wire(WireErrorCode::Limit));
                                        }
                                        pack_accepted_bytes = pack_accepted_bytes
                                            .checked_add(m_entry.size)
                                            .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                                    }
                                }
                                let next_session_bytes = s
                                    .session_bytes_received
                                    .checked_add(pack_accepted_bytes)
                                    .ok_or(TransferError::Wire(WireErrorCode::Limit))?;
                                if next_session_bytes > s.declared_session_bytes {
                                    return Err(TransferError::Wire(WireErrorCode::Limit));
                                }
                                for &mid in &pack_desc.members {
                                    if s.safe_paths.contains_key(&mid) {
                                        if let Some(m_size) = s.entries.get(&mid).map(|e| e.size) {
                                            s.file_bytes_received.insert(mid, m_size);
                                        }
                                    }
                                }
                                s.session_bytes_received = next_session_bytes;
                                (s.entries.clone(), s.safe_paths.clone(), s.file_keys.clone())
                            };

                            let prov_clone = prov.clone();
                            let j_arc = journal.clone();
                            let pack_members = pack_desc.members.clone();

                            let written_members = tokio::task::spawn_blocking(move || {
                                let mut offset = 0usize;
                                let mut records = Vec::new();
                                let mut written = Vec::new();
                                let mut member_keys = Vec::new();
                                let batch_pack_sync = durability == DurabilityMode::Safe
                                    && prov_clone.supports_pack_boundary_sync();
                                let member_durability = if batch_pack_sync {
                                    DurabilityMode::Fast
                                } else {
                                    durability
                                };

                                for &mid in &pack_members {
                                    let m_entry = entries_map
                                        .get(&mid)
                                        .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                    let end_offset = offset
                                        .checked_add(m_entry.size as usize)
                                        .ok_or(TransferError::Wire(WireErrorCode::Protocol))?;
                                    if end_offset > pack_bytes.len() {
                                        return Err(TransferError::Wire(WireErrorCode::Protocol));
                                    }
                                    let m_bytes = &pack_bytes[offset..end_offset];
                                    offset = end_offset;

                                    // Members skipped/rejected during ManifestAck are omitted from paths_map
                                    let (Some(m_path), Some(m_key)) =
                                        (paths_map.get(&mid), keys_map.get(&mid))
                                    else {
                                        continue;
                                    };

                                    let sink = prov_clone.create_sink(
                                        m_path,
                                        m_entry.size,
                                        false,
                                        member_durability,
                                    )?;
                                    sink.write_at(0, m_bytes)?;
                                    sink.finalize(Some(m_entry.mtime_ns), untrusted_quarantine)?;

                                    records.push(JournalRecord {
                                        record_type: JournalRecordType::FileDone,
                                        key: *m_key,
                                        seg_index: 0,
                                        hash: *blake3::hash(m_bytes).as_bytes(),
                                    });
                                    member_keys.push(*m_key);
                                    written.push(mid);
                                }

                                if !member_keys.is_empty() {
                                    if batch_pack_sync {
                                        prov_clone.sync_pack_boundary()?;
                                    }
                                    let pack_key = compute_pack_key(&member_keys);
                                    records.push(JournalRecord {
                                        record_type: JournalRecordType::PackDone,
                                        key: pack_key,
                                        seg_index: 0,
                                        hash: computed_hash,
                                    });

                                    let mut j = j_arc.blocking_lock();
                                    let sync_journal = durability != DurabilityMode::Fast;
                                    j.append_batch(&records, sync_journal)?;
                                }
                                Ok::<_, TransferError>(written)
                            })
                            .await
                            .map_err(|e| TransferError::Protocol(e.to_string()))??;

                            let commit_hdr = FrameHeader {
                                ty: FrameType::UnitCommit,
                                flags: FrameFlags::empty(),
                                unit_id: 0,
                                offset: 0,
                                len: 0,
                            };
                            {
                                let mut s = shared.lock().await;
                                s.committed_packs.insert(hdr.unit_id);
                                for m in written_members {
                                    s.committed_files.insert(m);
                                    telem.inc_files_done();
                                }
                            }

                            let t_commit = Instant::now();
                            data_stream.send_frame(&commit_hdr, &[]).await?;
                            telem
                                .stage_timers()
                                .add_commit_send_us(t_commit.elapsed().as_micros() as u64);
                        }
                        _ => {}
                    }
                }
                Ok::<_, TransferError>(())
            }
            .await;
            if let Err(e) = res {
                let rem = active_workers
                    .fetch_sub(1, Ordering::SeqCst)
                    .saturating_sub(1);
                if rem == 0 || !is_recoverable_stream_drop(&e) {
                    let _ = worker_err_tx.send(e).await;
                } else {
                    tracing::warn!(
                        "Receiver data stream {} dropped ({}); {} active data streams remaining",
                        conn_id,
                        e,
                        rem
                    );
                }
            } else {
                let rem = active_workers
                    .fetch_sub(1, Ordering::SeqCst)
                    .saturating_sub(1);
                if let Some(ref cb) = on_conns_changed {
                    if rem > 0 {
                        cb(rem.clamp(1, u8::MAX as usize) as u8);
                    }
                }
            }
        })
    }

    let recv_in_flight_bytes = Arc::new(AtomicUsize::new(0));
    let recv_in_flight_limit = DeviceMemoryTier::native().max_in_flight_bytes();
    let mut next_recv_conn_id: usize = 0;
    for data_stream in data_streams {
        let conn_id = next_recv_conn_id;
        next_recv_conn_id += 1;
        let handle = spawn_receiver_worker(
            conn_id,
            data_stream,
            shared.clone(),
            journal.clone(),
            storage_provider.clone(),
            telemetry.clone(),
            durability,
            config.untrusted_quarantine,
            config.abort_after_committed_segments,
            err_tx.clone(),
            active_workers.clone(),
            Arc::clone(&recv_wire_bytes),
            Arc::clone(&recv_zstd_used),
            Arc::clone(&recv_hash_retries),
            Arc::clone(&recv_in_flight_bytes),
            recv_in_flight_limit,
            on_recv_conns_changed.clone(),
        );
        worker_abort_guard.0.push(handle.abort_handle());
        worker_handles.push(handle);
    }

    async fn recv_extra_stream<S>(
        rx: &mut Option<tokio::sync::mpsc::Receiver<FramedRecordStream<S>>>,
    ) -> Option<FramedRecordStream<S>> {
        match rx {
            Some(r) => r.recv().await,
            None => std::future::pending().await,
        }
    }

    // 4. Await SESSION_END on control stream, worker failure, or dynamically joined data streams (#21)
    let (end_hdr, _end_pay) = loop {
        tokio::select! {
            biased;
            Some(worker_err) = err_rx.recv() => {
                for h in worker_handles {
                    h.abort();
                }
                return Err(worker_err);
            }
            extra_opt = recv_extra_stream(&mut extra_data_rx) => {
                match extra_opt {
                    Some(new_stream) => {
                        let conn_id = next_recv_conn_id;
                        next_recv_conn_id += 1;
                        let cur_active = active_workers.fetch_add(1, Ordering::SeqCst) + 1;
                        let cur_u8 = cur_active.clamp(1, u8::MAX as usize) as u8;
                        recv_streams_peak.fetch_max(cur_u8, Ordering::Relaxed);
                        if let Some(ref cb) = on_recv_conns_changed {
                            cb(cur_u8);
                        }
                        let handle = spawn_receiver_worker(
                            conn_id,
                            new_stream,
                            shared.clone(),
                            journal.clone(),
                            storage_provider.clone(),
                            telemetry.clone(),
                            durability,
            config.untrusted_quarantine,
                            config.abort_after_committed_segments,
                            err_tx.clone(),
                            active_workers.clone(),
                            Arc::clone(&recv_wire_bytes),
                            Arc::clone(&recv_zstd_used),
                            Arc::clone(&recv_hash_retries),
                            Arc::clone(&recv_in_flight_bytes),
                            recv_in_flight_limit,
                            on_recv_conns_changed.clone(),
                        );
                        worker_abort_guard.0.push(handle.abort_handle());
                        worker_handles.push(handle);
                        tracing::info!(
                            "Receiver accepted mid-session JoinData stream (conn_id={}, active_streams={})",
                            conn_id,
                            cur_active
                        );
                    }
                    None => {
                        extra_data_rx = None;
                    }
                }
            }
            ctrl_res = control_stream.recv_cbor::<SessionEndPayload>() => {
                break ctrl_res?.ok_or(TransferError::SessionEnded)?;
            }
        }
    };
    drop(err_tx);

    if end_hdr.ty != FrameType::SessionEnd {
        return Err(TransferError::Wire(WireErrorCode::Protocol));
    }

    // Stop workers
    for h in worker_handles {
        h.abort();
    }

    let final_files = telemetry.files_done() as u64;
    let final_bytes = telemetry.bytes_done();

    // Ensure all remaining journal records and touched sinks are flushed before replying SESSION_END
    telemetry.set_state(SessionState::Verify);
    flush_group_commit_if_needed(&shared, &journal, config.durability, true).await?;

    // Strict completeness invariant: never reply SessionEnd if any created sink was not finalized.
    {
        let s = shared.lock().await;
        for (&fid, sink_arc) in &s.sinks {
            let unfinalized = !s.committed_files.contains(&fid) || sink_arc.read().await.is_some();
            if unfinalized {
                return Err(TransferError::Protocol(format!(
                    "SessionEnd arrived while file_id={fid} was not finalized"
                )));
            }
        }
    }

    let my_end = SessionEndPayload {
        files_transferred: final_files,
        bytes_transferred: final_bytes,
        failures: 0,
    };
    control_stream
        .send_cbor(FrameType::SessionEnd, 0, 0, &my_end)
        .await?;
    let _ = tokio::io::AsyncWriteExt::shutdown(control_stream.get_mut()).await;

    telemetry.set_state(SessionState::Finish);

    Ok(ReceiverOutcome {
        files_transferred: final_files,
        bytes_transferred: final_bytes,
        failures: 0,
        wire_bytes: recv_wire_bytes.load(Ordering::Relaxed),
        zstd_used: recv_zstd_used.load(Ordering::Relaxed),
        hash_retries: recv_hash_retries.load(Ordering::Relaxed),
        resumed_bytes: recv_resumed_bytes,
        streams_peak: recv_streams_peak.load(Ordering::Relaxed),
        stage_attribution: telemetry.stage_timers().summarize_receiver(),
    })
}

/// Evaluates an individual manifest entry against destination filesystem capabilities
/// and wire path security rules (§6.8, §7.6, §11.2 Corpus C8/C9).
pub fn evaluate_manifest_entry(
    entry: &Entry,
    fs_caps: &pb_proto::messages::FsCaps,
    profile: TargetOsProfile,
) -> PerEntryDisposition {
    if SafeRelativePath::from_wire_path(&entry.path, profile).is_err() {
        return PerEntryDisposition {
            entry_id: entry.id,
            disposition: EntryDisposition::Reject(WireErrorCode::PathInvalid),
        };
    }
    if entry.kind == EntryKind::File && entry.size > fs_caps.max_file_size {
        return PerEntryDisposition {
            entry_id: entry.id,
            disposition: EntryDisposition::Reject(WireErrorCode::Unsupported),
        };
    }
    PerEntryDisposition {
        entry_id: entry.id,
        disposition: EntryDisposition::New,
    }
}

mod hex {
    pub fn encode(data: impl AsRef<[u8]>) -> String {
        let mut s = String::new();
        for b in data.as_ref() {
            use std::fmt::Write;
            let _ = write!(s, "{:02x}", b);
        }
        s
    }
}
