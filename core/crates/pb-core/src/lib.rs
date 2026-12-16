// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-core` — Top-level engine facade, multi-connection session coordinator,
//! pre-authentication DoS limiter, and telemetry stream for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§3.3, §3.5, §5.3–§5.7, §6.5, §6.6, §6.12, §9.1–§9.5):
//! - `engine`: Top-level async engine facade (`PeerboltEngine`) and panic containment (§3.5).
//! - `limiter`: Pre-authentication rate and concurrency limiter enforcing strict DoS bounds (§5.7).
//! - `events`: Discrete low-rate engine event stream and decoupled 10 Hz progress stream (§9.1, §9.2).
//! - `diagnostics`: Privacy-preserving redacted logging wrapper and ring buffer diagnostic export (§9.5).
//! - `session`: Multi-connection session coordinator, Noise XX/NNpsk0 binding, and SAS/QR gate (§5.3–§5.5).
//! - `error`: Unified core engine error enum (`CoreError`).

#![deny(missing_docs)]

pub mod diagnostics;
pub mod engine;
pub mod error;
pub mod events;
pub mod limiter;
pub mod session;

// Top-level public re-exports
pub use diagnostics::{
    is_telemetry_compiled_out, is_unredacted_logging, sanitize_diagnostic_text,
    set_unredacted_logging, DiagnosticEntry, DiagnosticLevel, DiagnosticsBuffer, Redacted,
    DIAGNOSTICS_CAPACITY, ROLLING_LOG_MAX_FILE_BYTES, ROLLING_LOG_TOTAL_CAP_BYTES,
};
pub use engine::{
    EngineConfig, IncomingVisibility, LinkSpeedTestResult, PeerProbeResult, PeerboltEngine,
};
pub use error::CoreError;
pub use events::{EngineEvent, PathStat, ProgressTick, SessionState};
pub use limiter::{
    ActiveSessionGuard, LimiterError, PendingOfferGuard, PreAuthGuard, PreAuthLimiter, SourceKey,
    MAX_ACTIVE_INCOMING_SESSIONS, MAX_CONCURRENT_UNAUTH_GLOBAL, MAX_CONCURRENT_UNAUTH_PER_SOURCE,
    MAX_PENDING_OFFERS, MAX_RATE_GLOBAL_PER_SEC, MAX_RATE_PER_SOURCE_PER_SEC,
};
pub use pb_proto::messages::CollisionPolicy;
pub use pb_storage::sink::DurabilityMode;
pub use session::{ActiveSessionRegistry, DataRole, RegisteredSession};

/// Sets the process-wide thermal pressure level (`0=none, 1=light, 2=moderate, 3=severe/critical`)
/// used by the adaptive transfer scheduler to step down streams and bypass Zstd (#41e / A8).
pub fn set_thermal_pressure_level(level: u8) {
    pb_transfer::set_thermal_pressure_level(level);
}
