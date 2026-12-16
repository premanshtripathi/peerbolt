// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Discrete engine events and decoupled 10 Hz telemetry tick structures.
//!
//! Defined in `docs/PLAN_V2.md` (§9.1, §9.2).

use pb_crypto::identity::PeerId;
use pb_crypto::trust::TrustLevel;
use pb_net::discovery::DiscoveredPeer;
use pb_net::scoring::LinkClass;
use pb_proto::frame::WireErrorCode;
use pb_proto::messages::OfferSummary;
use serde::{Deserialize, Serialize};

/// Lifecycle state machine for a Peerbolt transfer session (§6.5, §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionState {
    /// Connecting candidate network paths via Happy Eyeballs racing.
    Connecting,
    /// Pre-frame Noise XX / NNpsk0 cryptographic handshake in progress.
    Handshaking,
    /// Handshake completed; awaiting SAS code verification or QR confirmation.
    WaitingForSas,
    /// Offer sent/received; awaiting accept or decline decision.
    WaitingForAccept,
    /// Streaming and validating manifest pages.
    Manifest,
    /// Streaming file chunks and pack blocks over multiplexed data streams.
    Streaming,
    /// Verifying file BLAKE3 roots and finalizing local sinks.
    Verifying,
    /// Session paused by user or policy.
    Paused,
    /// Link loss detected; attempting path re-racing and session resumption.
    Reconnecting,
    /// Transfer successfully finished and verified.
    Completed,
    /// Session cancelled by user or caller.
    Cancelled,
    /// Unrecoverable session failure.
    Failed,
}

impl std::fmt::Display for SessionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

/// Decoupled 10 Hz numeric progress snapshot (§9.2).
///
/// Contains NO heap strings in the tick to ensure zero alloc/copy overhead across FFI boundaries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressTick {
    /// Local session handle (not the 16-byte wire ID).
    pub session: u32,
    /// Current session lifecycle state.
    pub state: SessionState,
    /// Total bytes successfully transferred and written so far.
    pub bytes_done: u64,
    /// Total bytes expected for this transfer session.
    pub bytes_total: u64,
    /// Whether `bytes_total` is final (`false` while sender is still scanning directories).
    pub total_is_final: bool,
    /// Total files successfully verified and stored.
    pub files_done: u32,
    /// Total files declared in manifest.
    pub files_total: u32,
    /// Instantaneous speed estimate in bits per second (EMA alpha=0.2 at 10 Hz).
    pub speed_bps: u64,
    /// Estimated time to completion in seconds (slower EMA alpha=0.05; `None` during initial 2s).
    pub eta_seconds: Option<u32>,
    /// Per-path statistics for active connections.
    pub paths: Vec<PathStat>,
}

/// Per-link telemetry statistics (§9.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathStat {
    /// Link hardware classification.
    pub class: LinkClass,
    /// Measured throughput on this path in bits per second.
    pub speed_bps: u64,
    /// Measured round-trip latency in milliseconds.
    pub rtt_ms: u16,
    /// Number of parallel TCP streams currently established over this path.
    pub connections: u8,
}

/// Discrete low-rate engine events (§9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineEvent {
    /// A new peer was discovered on local network interfaces.
    PeerFound(DiscoveredPeer),
    /// Attributes or available addresses of an existing peer were updated.
    PeerUpdated(DiscoveredPeer),
    /// Peer announcement expired or was removed (16-byte discovery token).
    PeerLost([u8; 16]),

    /// Noise handshake completed and SAS codes are ready for mutual confirmation.
    SasReady {
        /// Session identifier.
        session: u32,
        /// Derived remote Peer ID.
        peer_id: PeerId,
        /// Peer's advertised display name.
        peer_name: String,
        /// 6-digit numeric SAS code.
        digits: String,
        /// 4-word mnemonic SAS code.
        words: String,
        /// Red warning flag: remote key changed compared to previous pairing record.
        key_changed_warning: bool,
    },

    /// Remote peer presented an incoming file transfer offer.
    IncomingOffer {
        /// Session identifier.
        session: u32,
        /// Derived remote Peer ID.
        peer_id: PeerId,
        /// Advertised display name.
        peer_name: String,
        /// Current trust level of the remote device.
        trust_level: TrustLevel,
        /// Summary of offered files, directory count, and total byte size.
        summary: OfferSummary,
        /// Whether this offer is an ephemeral clipboard payload.
        is_clipboard: bool,
    },

    /// Session state transitioned.
    SessionStateChanged {
        /// Session identifier.
        session: u32,
        /// New session lifecycle state.
        state: SessionState,
        /// Optional human-readable or redacted transition detail.
        detail: Option<String>,
    },

    /// Zero-file mutual pairing completed and peer was promoted to Trusted.
    PeerPaired {
        /// Session identifier.
        session: u32,
        /// Derived remote Peer ID.
        peer_id: PeerId,
        /// Verified remote peer display name.
        peer_name: String,
        /// Resulting trust level (typically `TrustLevel::Trusted`).
        trust_level: TrustLevel,
    },

    /// Transfer session successfully completed.
    SessionCompleted {
        /// Session identifier.
        session: u32,
        /// Total files transferred.
        files: u64,
        /// Total bytes transferred.
        bytes: u64,
    },

    /// Non-fatal operational warning.
    Warning {
        /// Associated session handle if applicable.
        session: Option<u32>,
        /// Warning message.
        message: String,
    },

    /// Session or engine error event.
    Error {
        /// Associated session handle if applicable.
        session: Option<u32>,
        /// Standard wire error code.
        code: WireErrorCode,
        /// Whether the error condition is transient/retryable.
        retryable: bool,
        /// Diagnostic error description.
        message: String,
    },
}
