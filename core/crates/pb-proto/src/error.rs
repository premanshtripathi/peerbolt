// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Protocol errors for Peerbolt.

use thiserror::Error;

use crate::frame::WireErrorCode;
use crate::path::PathError;

/// Core error type for wire protocol parsing, validation, and encoding.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtoError {
    /// Invalid magic bytes in header or beacon.
    #[error("invalid magic: expected {expected:?}, found {found:?}")]
    InvalidMagic {
        /// Expected magic bytes.
        expected: [u8; 4],
        /// Found magic bytes.
        found: [u8; 4],
    },

    /// Hello buffer length was invalid.
    #[error("invalid hello length: expected 64, got {0}")]
    InvalidHelloLength(usize),

    /// Version range is invalid (`proto_min > proto_max`).
    #[error("invalid version range: min ({min}) > max ({max})")]
    InvalidVersionRange {
        /// proto_min value.
        min: u16,
        /// proto_max value.
        max: u16,
    },

    /// No common protocol version could be negotiated.
    #[error("no common protocol version between dialer {dialer:?} and listener {listener:?}")]
    NoCommonVersion {
        /// Range supported by dialer `(min, max)`.
        dialer: (u16, u16),
        /// Range supported by listener `(min, max)`.
        listener: (u16, u16),
    },

    /// No common cipher suite could be negotiated.
    #[error("no common cipher suite: dialer caps 0x{dialer:02x}, listener caps 0x{listener:02x}")]
    NoCommonCipherSuite {
        /// Dialer cipher capability mask.
        dialer: u8,
        /// Listener cipher capability mask.
        listener: u8,
    },

    /// Unknown or invalid transport role value.
    #[error("invalid transport role byte: 0x{0:02x}")]
    InvalidRole(u8),

    /// Role mismatch during negotiation.
    #[error("invalid role in negotiation: {0}")]
    InvalidRoleNegotiation(&'static str),

    /// Unknown or invalid hello intent value.
    #[error("invalid hello intent byte: 0x{0:02x}")]
    InvalidIntent(u8),

    /// Reserved bytes were non-zero.
    #[error("reserved field contains non-zero bytes")]
    ReservedNonZero,

    /// Listener Hello had a non-zero SAS commitment.
    #[error("listener Hello must have an all-zero sas_commit")]
    ListenerSasCommitNonZero,

    /// Reserved flags in frame header were set.
    #[error("reserved frame flags set: 0x{0:02x}")]
    ReservedFlags(u8),

    /// Unknown frame type.
    #[error("unknown frame type: 0x{0:02x}")]
    UnknownFrameType(u8),

    /// Frame payload length exceeds the maximum allowed payload.
    #[error("frame payload too large: {len} bytes > {max} bytes")]
    FramePayloadTooLarge {
        /// Actual length.
        len: u32,
        /// Maximum allowed length.
        max: u32,
    },

    /// Header buffer length was invalid.
    #[error("invalid frame header length: expected 20, got {0}")]
    InvalidHeaderLength(usize),

    /// Beacon packet length was invalid.
    #[error("invalid beacon length: expected 128, got {0}")]
    BeaconInvalidLength(usize),

    /// Reserved flags in beacon were set.
    #[error("reserved beacon flags set: 0x{0:02x}")]
    ReservedBeaconFlags(u8),

    /// Beacon display name exceeds maximum length.
    #[error("beacon display name too long: {0} bytes > 48 bytes")]
    BeaconNameTooLong(usize),

    /// Beacon non-zero padding byte found.
    #[error("beacon padding contains non-zero byte at index {0}")]
    BeaconNonZeroPadding(usize),

    /// Beacon contacts-only mode must have an empty name.
    #[error("beacon in contacts-only mode must have name_len == 0")]
    BeaconContactsWithName,

    /// UTF-8 decoding error.
    #[error("invalid UTF-8 data: {0}")]
    InvalidUtf8(String),

    /// Control payload size exceeded maximum.
    #[error("control payload too large: {len} bytes > {max} bytes")]
    PayloadTooLarge {
        /// Actual size.
        len: usize,
        /// Maximum allowed size.
        max: usize,
    },

    /// CBOR serialization error.
    #[error("CBOR encode error: {0}")]
    CborEncode(String),

    /// CBOR deserialization error.
    #[error("CBOR decode error: {0}")]
    CborDecode(String),

    /// Invalid wire error code byte.
    #[error("unknown wire error code: 0x{0:02x}")]
    UnknownWireErrorCode(u8),

    /// Path validation error.
    #[error("path error: {0}")]
    Path(#[from] PathError),

    /// Wire error code representation.
    #[error("protocol wire error: {0:?}")]
    Wire(WireErrorCode),
}
