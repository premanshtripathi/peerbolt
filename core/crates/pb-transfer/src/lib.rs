// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-transfer` — Streaming manifest, pack/segment pipeline, scheduler, and encrypted wire transport for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§6.1–§6.15, §7.1–§7.6, §9.2, Appendix B.2, B.5, B.7):
//! - Decoupled roles: transport role (dialer/listener) independent of data role (sender/receiver).
//! - L2 Noise record encryption and 20-byte L3 big-endian frame transport (`FramedRecordStream`).
//! - Adaptive Zstandard compression with streaming decompression bomb defense.
//! - Work-queue scheduler with reorder window enforcement and adaptive parallelism.
//! - Cache-padded atomic telemetry counters and 10 Hz progress ticker.
//! - Crash-consistent transfer resumption and zero unbuffered disk I/O on async network tasks.

#![deny(missing_docs)]

pub mod compress;
pub mod error;
pub mod pipeline;
pub mod scheduler;
pub mod telemetry;
pub mod wire;

// Re-exports for convenient top-level usage
pub use compress::{
    decompress_bounded, is_known_compressed_extension, is_known_compressed_path,
    maybe_compress_unit, ReusableZstdCompressor, KNOWN_COMPRESSED_EXTENSIONS, MAX_ZSTD_WINDOW_LOG,
};
pub use error::TransferError;
pub use pipeline::{
    compute_preflight_required_bytes, evaluate_manifest_entry, run_receiver_session,
    run_receiver_session_adaptive, run_sender_session, run_sender_session_adaptive,
    ActiveConnsChangedFn, DialDataStreamFn, OfferDecision, OfferGateCallback,
    ReceiverAdaptiveHooks, ReceiverConfig, ReceiverOutcome, SenderAdaptiveHooks, SenderConfig,
    SenderOutcome,
};
pub use scheduler::{
    set_thermal_pressure_level, thermal_pressure_level, AdaptiveParallelismController,
    DeviceMemoryTier, LinkClass, ParallelismAction, WorkQueue, WorkUnit, WorkUnitKey,
};
pub use telemetry::{ProgressTick, SessionState, TransferTelemetry};
pub use telemetry::{StageAttributionSummary, StageTimers};
pub use wire::FramedRecordStream;
