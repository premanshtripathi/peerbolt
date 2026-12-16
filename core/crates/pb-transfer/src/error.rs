// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Unified transfer error types for `pb-transfer`.

use pb_proto::WireErrorCode;
use thiserror::Error;

/// Error type encompassing wire transport, framing, decompression, and scheduling failures.
#[derive(Debug, Error)]
pub enum TransferError {
    /// Protocol serialization or schema error.
    #[error("Protocol error: {0}")]
    Proto(#[from] pb_proto::ProtoError),

    /// Cryptographic or Noise transport failure.
    #[error("Cryptographic error: {0}")]
    Crypto(#[from] pb_crypto::CryptoError),

    /// Storage engine or journal failure.
    #[error("Storage error: {0}")]
    Storage(#[from] pb_storage::StorageError),

    /// Standard I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Explicit protocol wire error code sent or received.
    #[error("Wire error code: {0:?}")]
    Wire(WireErrorCode),

    /// Wire protocol framing or state violation.
    #[error("Protocol violation: {0}")]
    Protocol(String),

    /// Session was explicitly cancelled.
    #[error("Session cancelled")]
    Cancelled,

    /// Session ended cleanly or peer closed stream.
    #[error("Session ended")]
    SessionEnded,

    /// Liveness or inactivity timeout.
    #[error("Timeout")]
    Timeout,

    /// Decompression bomb defense triggered (§2.4 TM-08 & §6.13).
    #[error(
        "Decompression bomb detected: expected {expected} bytes, exceeded {max_allowed} bytes cap"
    )]
    DecompressionBomb {
        /// Declared or expected uncompressed size.
        expected: usize,
        /// Maximum allowable expansion threshold.
        max_allowed: usize,
    },

    /// Integrity verification mismatch.
    #[error("Integrity mismatch: expected {expected}, actual {actual}")]
    HashMismatch {
        /// Expected hex string.
        expected: String,
        /// Actual calculated hex string.
        actual: String,
    },

    /// Source file mutated during read.
    #[error("Source file {0} mutated during transmission")]
    SourceChanged(u32),

    /// Internal channel or worker closed.
    #[error("Internal worker channel closed")]
    ChannelClosed,

    /// Offer was rejected by receiver.
    #[error("Offer rejected: {0:?}")]
    OfferRejected(Option<WireErrorCode>),

    /// Insufficient destination free space.
    #[error("Insufficient free space: required {required} bytes, available {free} bytes")]
    NoSpace {
        /// Required space in bytes including reserve.
        required: u64,
        /// Free space in bytes.
        free: u64,
    },
}

impl TransferError {
    /// Maps this error into an appropriate `WireErrorCode` for wire notifications.
    #[must_use]
    pub fn to_wire_code(&self) -> WireErrorCode {
        match self {
            Self::Wire(code) => *code,
            Self::DecompressionBomb { .. } => WireErrorCode::Limit,
            Self::HashMismatch { .. } => WireErrorCode::HashMismatch,
            Self::SourceChanged(_) => WireErrorCode::SourceChanged,
            Self::Cancelled => WireErrorCode::Cancelled,
            Self::Timeout => WireErrorCode::Timeout,
            Self::OfferRejected(Some(code)) => *code,
            Self::OfferRejected(None) => WireErrorCode::Rejected,
            Self::NoSpace { .. } => WireErrorCode::NoSpace,
            Self::Storage(s) => match s {
                pb_storage::StorageError::SourceChanged(id) => {
                    let _ = id;
                    WireErrorCode::SourceChanged
                }
                pb_storage::StorageError::CrcMismatch { .. } => WireErrorCode::HashMismatch,
                _ => WireErrorCode::Io,
            },
            Self::Crypto(_) => WireErrorCode::Auth,
            Self::Proto(_) | Self::Protocol(_) => WireErrorCode::Protocol,
            Self::Io(_) => WireErrorCode::Io,
            Self::SessionEnded | Self::ChannelClosed => WireErrorCode::Protocol,
        }
    }
}
