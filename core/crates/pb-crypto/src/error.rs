// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Unified cryptographic errors for Peerbolt.

use thiserror::Error;

/// Errors produced during cryptographic operations, handshakes, and trust validation.
#[derive(Debug, Error)]
pub enum CryptoError {
    /// Noise protocol error from `snow`.
    #[error("Noise handshake error: {0}")]
    Noise(#[from] snow::Error),

    /// CBOR serialization or deserialization failure.
    #[error("CBOR encoding/decoding error: {0}")]
    Cbor(String),

    /// Wire protocol error from `pb-proto`.
    #[error("Protocol error: {0}")]
    Proto(#[from] pb_proto::ProtoError),

    /// Record plaintext or ciphertext exceeds maximum permitted size.
    #[error("Record size {size} exceeds maximum allowable size {max}")]
    RecordTooLarge {
        /// Actual size attempted.
        size: usize,
        /// Maximum allowable size.
        max: usize,
    },

    /// Record ciphertext is too short to contain an AEAD tag.
    #[error("Record size {size} is shorter than minimum {min}")]
    RecordTooShort {
        /// Actual size attempted.
        size: usize,
        /// Minimum allowable size.
        min: usize,
    },

    /// Handshake message exceeded the 2 KiB maximum limit.
    #[error("Handshake message length {size} exceeds 2048-byte limit")]
    HandshakeMessageTooLarge {
        /// Actual size attempted.
        size: usize,
        /// Maximum allowable size.
        max: usize,
    },

    /// The dialer's SAS commitment did not match the revealed static key and nonce.
    #[error("SAS commitment mismatch: potential man-in-the-middle attack")]
    SasCommitmentMismatch,

    /// Remote party did not provide a static public key.
    #[error("Remote static public key is missing")]
    MissingRemoteStaticKey,

    /// Remote static public key is invalid or unexpected.
    #[error("Invalid remote static public key")]
    InvalidRemoteStaticKey,

    /// QR pairing URI parsing or format failure.
    #[error("Invalid QR pairing URI: {0}")]
    Qr(String),

    /// QR code has expired.
    #[error("QR pairing payload has expired")]
    QrExpired,

    /// QR single-use nonce is invalid or has already been used.
    #[error("QR single-use nonce invalid or already replayed")]
    QrNonceInvalidOrReplayed,

    /// Key wrapping or unwrapping failure.
    #[error("Key wrap error: {0}")]
    KeyWrap(String),

    /// A known peer or pairing presented a different static public key.
    #[error("Identity key change detected for peer; potential impersonation")]
    KeyChanged {
        /// The previously stored static public key.
        existing_pub: [u8; 32],
    },

    /// An empty segment was passed for chaining value calculation.
    #[error("Cannot compute chaining value for an empty segment")]
    EmptySegment,

    /// Attempted to fold root hash with fewer than 2 segments.
    #[error("Root folding requires at least 2 segments, found {0}")]
    TooFewSegments(usize),

    /// CV merge stack became corrupted or exhausted during folding.
    #[error("Internal BLAKE3 CV folding stack inconsistency")]
    InvalidCvStack,

    /// MAC authentication failed during trust store deserialization.
    #[error("Trust store MAC verification failed; data may be tampered")]
    MacVerificationFailed,

    /// Persisted cryptographic format uses an unsupported future version.
    #[error("Unsupported {format} format version: {version}")]
    UnsupportedFormatVersion {
        /// Human-readable file or format label (e.g. `"trust.bin"`).
        format: &'static str,
        /// Unrecognized version number found in header.
        version: u16,
    },

    /// Missing byte slice for single segment file hash computation.
    #[error("Missing data slice for single segment file")]
    MissingDataForSingleSegment,

    /// File hash mismatch between expected and computed values.
    #[error("File hash mismatch")]
    HashMismatch,

    /// Base32 decoding error.
    #[error("Base32 decoding error: {0}")]
    Base32(#[from] data_encoding::DecodeError),

    /// Peer not found in trust store.
    #[error("Peer not found")]
    UnknownPeer,

    /// Generic internal cryptographic error.
    #[error("Cryptographic error: {0}")]
    Other(String),
}
