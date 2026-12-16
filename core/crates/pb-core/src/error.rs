// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Error types for `pb-core`.

use pb_crypto::error::CryptoError;
use pb_net::error::NetError;
use pb_proto::error::ProtoError;
use pb_proto::frame::WireErrorCode;
use pb_storage::error::StorageError;
use pb_transfer::error::TransferError;
use thiserror::Error;

/// Unified error enum for Peerbolt core engine operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Specified session handle was not found.
    #[error("Session {0} not found")]
    SessionNotFound(u32),

    /// Session is not in a valid state for the requested operation.
    #[error("Invalid session state: {0}")]
    InvalidState(String),

    /// Pre-authentication rate or concurrency limit exceeded.
    #[error("Limiter rejected connection: {0}")]
    Limiter(String),

    /// Connection establishment or link race failure.
    #[error("Connection error: {0}")]
    Connection(String),

    /// Noise handshake failure.
    #[error("Handshake error: {0}")]
    Handshake(String),

    /// Peer authentication or SAS verification failure.
    #[error("Authentication failure: {0}")]
    Auth(String),

    /// Protocol or framing wire violation.
    #[error("Wire error code: {code:?}, retryable={retryable}: {message}")]
    Wire {
        /// Wire error code.
        code: WireErrorCode,
        /// Human-readable explanation.
        message: String,
        /// Whether the error condition is retryable.
        retryable: bool,
    },

    /// Storage or filesystem error.
    #[error("Storage error: {0}")]
    Storage(String),

    /// Transfer pipeline error.
    #[error("Transfer error: {0}")]
    Transfer(String),

    /// Operation or session was cancelled.
    #[error("Operation cancelled")]
    Cancelled,

    /// Task panic caught at boundary (§3.5).
    #[error("Task panicked: {0}")]
    Panic(String),

    /// General operational failure.
    #[error("{0}")]
    Other(String),
}

impl From<ProtoError> for CoreError {
    fn from(err: ProtoError) -> Self {
        let code = match err {
            ProtoError::NoCommonVersion { .. } => WireErrorCode::Version,
            _ => WireErrorCode::Protocol,
        };
        CoreError::Wire {
            code,
            message: err.to_string(),
            retryable: false,
        }
    }
}

impl From<CryptoError> for CoreError {
    fn from(err: CryptoError) -> Self {
        match err {
            CryptoError::SasCommitmentMismatch
            | CryptoError::QrNonceInvalidOrReplayed
            | CryptoError::QrExpired
            | CryptoError::InvalidRemoteStaticKey
            | CryptoError::MissingRemoteStaticKey => CoreError::Auth(err.to_string()),
            other => CoreError::Handshake(other.to_string()),
        }
    }
}

impl From<StorageError> for CoreError {
    fn from(err: StorageError) -> Self {
        CoreError::Storage(err.to_string())
    }
}

impl From<NetError> for CoreError {
    fn from(err: NetError) -> Self {
        match err {
            NetError::Proto(proto_err) => CoreError::from(proto_err),
            other => CoreError::Connection(other.to_string()),
        }
    }
}

impl From<TransferError> for CoreError {
    fn from(err: TransferError) -> Self {
        match err {
            TransferError::Wire(code) => CoreError::Wire {
                code,
                message: format!("Wire error code {:?}", code),
                retryable: false,
            },
            TransferError::OfferRejected(reason) => CoreError::Wire {
                code: reason.unwrap_or(WireErrorCode::Rejected),
                message: "Offer rejected by remote peer".into(),
                retryable: false,
            },
            TransferError::NoSpace { required, free } => CoreError::Wire {
                code: WireErrorCode::NoSpace,
                message: format!("Insufficient space: required {}, free {}", required, free),
                retryable: false,
            },
            TransferError::Cancelled => CoreError::Cancelled,
            other => {
                let code = other.to_wire_code();
                CoreError::Wire {
                    code,
                    message: other.to_string(),
                    retryable: matches!(code, WireErrorCode::Io | WireErrorCode::Timeout),
                }
            }
        }
    }
}
