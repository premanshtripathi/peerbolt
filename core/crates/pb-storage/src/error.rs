// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Error types for `pb-storage`.

use thiserror::Error;

/// Storage subsystem errors in Peerbolt.
#[derive(Debug, Error)]
pub enum StorageError {
    /// Standard I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Protocol error.
    #[error("Protocol error: {0}")]
    Proto(#[from] pb_proto::ProtoError),

    /// Wire path validation error.
    #[error("Path validation error: {0}")]
    Path(#[from] pb_proto::PathError),

    /// Cryptographic operation error.
    #[error("Cryptographic error: {0}")]
    Crypto(#[from] pb_crypto::CryptoError),

    /// CRC32C checksum mismatch (e.g. journal torn write).
    #[error("CRC32C checksum mismatch: expected {expected:#010x}, found {found:#010x}")]
    CrcMismatch {
        /// Expected CRC32C.
        expected: u32,
        /// Computed CRC32C.
        found: u32,
    },

    /// Corrupt or invalid journal record.
    #[error("Invalid journal record: {0}")]
    InvalidJournalRecord(String),

    /// Sidecar journal file uses an unsupported future format version.
    #[error("Unsupported journal format version: {0}")]
    UnsupportedJournalVersion(u16),

    /// Source file was mutated or modified concurrently during transfer.
    #[error("Source file modified concurrently (entry ID: {0})")]
    SourceChanged(u32),

    /// Path collision resolved to Skip according to policy.
    #[error("Path collision skipped: {0}")]
    CollisionSkip(String),

    /// Filesystem or operation not supported.
    #[error("Unsupported filesystem or operation: {0}")]
    Unsupported(String),

    /// File or entry not found.
    #[error("Not found: {0}")]
    NotFound(String),
}
