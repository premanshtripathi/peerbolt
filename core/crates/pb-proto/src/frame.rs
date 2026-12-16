// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! 20-byte Frame Header, Frame Registry, and Wire Error Codes.
//!
//! Defined in `docs/PLAN_V2.md` (§6.3, §6.4, §6.14, Appendix B.2).

use serde::{Deserialize, Serialize};

use crate::error::ProtoError;
use crate::limits::{FRAME_HEADER_LEN, MAX_FRAME_PAYLOAD};

/// Registry of frame types (§6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameType {
    /// 0x01 OFFER: Sender proposes session transfer.
    Offer,
    /// 0x02 OFFER_REPLY: Receiver accepts or declines.
    OfferReply,
    /// 0x03 MANIFEST_PAGE: Paged metadata entries and pack descriptors.
    ManifestPage,
    /// 0x04 MANIFEST_ACK: Receiver acknowledgments per page.
    ManifestAck,
    /// 0x05 MANIFEST_END: Manifest transmission completed with totals.
    ManifestEnd,
    /// 0x10 FILE_CHUNK: Raw payload bytes for segmented large file.
    FileChunk,
    /// 0x11 PACK_BLOCK: Raw payload bytes for small files pack.
    PackBlock,
    /// 0x12 SEGMENT_END: Chaining value trailer for a segment.
    SegmentEnd,
    /// 0x13 PACK_END: BLAKE3 hash trailer for a pack.
    PackEnd,
    /// 0x14 FILE_END: Root BLAKE3 hash trailer for a file.
    FileEnd,
    /// 0x15 UNIT_COMMIT: Receiver durability notification.
    UnitCommit,
    /// 0x16 SEGMENT_NACK: Segment integrity failure; triggers retry.
    SegmentNack,
    /// 0x17 FILE_VERIFIED: File verification status (OK, MISMATCH, etc.).
    FileVerified,
    /// 0x20 CONTROL: Session control signals (Pause, Resume, Cancel, LinkHint).
    Control,
    /// 0x21 PING: Liveness probe carrying timestamp.
    Ping,
    /// 0x22 PONG: Liveness response carrying echo and stats.
    Pong,
    /// 0x23 ERROR: Protocol error frame carrying error code and detail.
    Error,
    /// 0x30 SESSION_END: Terminal session closure with summary totals.
    SessionEnd,
    /// 0xE0..=0xEF Extension: Forward-compatible ignorable extension frames.
    Extension(u8),
}

impl FrameType {
    /// Returns the wire byte code for this frame type.
    pub const fn as_u8(&self) -> u8 {
        match self {
            Self::Offer => 0x01,
            Self::OfferReply => 0x02,
            Self::ManifestPage => 0x03,
            Self::ManifestAck => 0x04,
            Self::ManifestEnd => 0x05,
            Self::FileChunk => 0x10,
            Self::PackBlock => 0x11,
            Self::SegmentEnd => 0x12,
            Self::PackEnd => 0x13,
            Self::FileEnd => 0x14,
            Self::UnitCommit => 0x15,
            Self::SegmentNack => 0x16,
            Self::FileVerified => 0x17,
            Self::Control => 0x20,
            Self::Ping => 0x21,
            Self::Pong => 0x22,
            Self::Error => 0x23,
            Self::SessionEnd => 0x30,
            Self::Extension(code) => *code,
        }
    }

    /// Parses a frame type from its wire byte code.
    pub fn from_u8(code: u8) -> Result<Self, ProtoError> {
        match code {
            0x01 => Ok(Self::Offer),
            0x02 => Ok(Self::OfferReply),
            0x03 => Ok(Self::ManifestPage),
            0x04 => Ok(Self::ManifestAck),
            0x05 => Ok(Self::ManifestEnd),
            0x10 => Ok(Self::FileChunk),
            0x11 => Ok(Self::PackBlock),
            0x12 => Ok(Self::SegmentEnd),
            0x13 => Ok(Self::PackEnd),
            0x14 => Ok(Self::FileEnd),
            0x15 => Ok(Self::UnitCommit),
            0x16 => Ok(Self::SegmentNack),
            0x17 => Ok(Self::FileVerified),
            0x20 => Ok(Self::Control),
            0x21 => Ok(Self::Ping),
            0x22 => Ok(Self::Pong),
            0x23 => Ok(Self::Error),
            0x30 => Ok(Self::SessionEnd),
            0xE0..=0xEF => Ok(Self::Extension(code)),
            other => Err(ProtoError::UnknownFrameType(other)),
        }
    }

    /// Returns true if this frame is restricted to the primary control connection (§6.4).
    pub const fn is_control_only(&self) -> bool {
        matches!(
            self,
            Self::Offer
                | Self::OfferReply
                | Self::ManifestPage
                | Self::ManifestAck
                | Self::ManifestEnd
                | Self::Control
                | Self::SessionEnd
        )
    }

    /// Returns true if this frame is in the ignorable extension range (0xE0..=0xEF).
    pub const fn is_extension(&self) -> bool {
        matches!(self, Self::Extension(_))
    }
}

/// Bitmask flags on the 20-byte frame header (§6.3, Appendix B.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FrameFlags(pub u8);

impl FrameFlags {
    /// Bit 0: Payload is compressed with Zstandard.
    pub const ZSTD: u8 = 1 << 0;
    /// Bit 1: Last frame belonging to the current work unit.
    pub const LAST: u8 = 1 << 1;
    /// Bit 2: Receiver must acknowledge receipt.
    pub const NEEDS_ACK: u8 = 1 << 2;
    /// Mask of all known frame flags.
    pub const KNOWN_MASK: u8 = Self::ZSTD | Self::LAST | Self::NEEDS_ACK;

    /// Creates an empty flags struct with all bits cleared.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Creates flags from raw byte, returning an error if reserved bits (3..7) are set.
    pub fn from_bits(bits: u8) -> Result<Self, ProtoError> {
        if bits & !Self::KNOWN_MASK != 0 {
            Err(ProtoError::ReservedFlags(bits))
        } else {
            Ok(Self(bits))
        }
    }

    /// Returns the raw flags byte.
    pub const fn bits(&self) -> u8 {
        self.0
    }

    /// Checks if the ZSTD flag is set.
    pub const fn is_zstd(&self) -> bool {
        (self.0 & Self::ZSTD) != 0
    }

    /// Checks if the LAST flag is set.
    pub const fn is_last(&self) -> bool {
        (self.0 & Self::LAST) != 0
    }

    /// Checks if the NEEDS_ACK flag is set.
    pub const fn needs_ack(&self) -> bool {
        (self.0 & Self::NEEDS_ACK) != 0
    }

    /// Returns a new `FrameFlags` with ZSTD set or cleared.
    pub const fn with_zstd(self, set: bool) -> Self {
        if set {
            Self(self.0 | Self::ZSTD)
        } else {
            Self(self.0 & !Self::ZSTD)
        }
    }

    /// Returns a new `FrameFlags` with LAST set or cleared.
    pub const fn with_last(self, set: bool) -> Self {
        if set {
            Self(self.0 | Self::LAST)
        } else {
            Self(self.0 & !Self::LAST)
        }
    }

    /// Returns a new `FrameFlags` with NEEDS_ACK set or cleared.
    pub const fn with_needs_ack(self, set: bool) -> Self {
        if set {
            Self(self.0 | Self::NEEDS_ACK)
        } else {
            Self(self.0 & !Self::NEEDS_ACK)
        }
    }
}

/// 20-byte big-endian frame header (§6.3, Appendix B.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameHeader {
    /// Frame type code (§6.4).
    pub ty: FrameType,
    /// Bitmask flags (ZSTD, LAST, NEEDS_ACK).
    pub flags: FrameFlags,
    /// Unit identifier: `file_id`, `pack_id`, or page number depending on type.
    pub unit_id: u32,
    /// Byte offset inside unit, or sequence / nonce for control types.
    pub offset: u64,
    /// Payload length in bytes (<= 4 MiB).
    pub len: u32,
}

impl FrameHeader {
    /// Encodes this frame header into its 20-byte wire representation.
    pub fn encode(&self) -> [u8; FRAME_HEADER_LEN] {
        let mut b = [0u8; FRAME_HEADER_LEN];
        b[0] = self.ty.as_u8();
        b[1] = self.flags.bits();
        // Bytes 2..4 reserved = [0, 0]
        b[4..8].copy_from_slice(&self.unit_id.to_be_bytes());
        b[8..16].copy_from_slice(&self.offset.to_be_bytes());
        b[16..20].copy_from_slice(&self.len.to_be_bytes());
        b
    }

    /// Decodes a 20-byte frame header, validating reserved bytes, flags, and maximum payload.
    pub fn decode(b: &[u8; FRAME_HEADER_LEN]) -> Result<Self, ProtoError> {
        if b[2] != 0 || b[3] != 0 {
            return Err(ProtoError::ReservedNonZero);
        }

        let flags = FrameFlags::from_bits(b[1])?;
        let len = u32::from_be_bytes(b[16..20].try_into().unwrap());
        if len > MAX_FRAME_PAYLOAD {
            return Err(ProtoError::FramePayloadTooLarge {
                len,
                max: MAX_FRAME_PAYLOAD,
            });
        }

        let ty = FrameType::from_u8(b[0])?;
        let unit_id = u32::from_be_bytes(b[4..8].try_into().unwrap());
        let offset = u64::from_be_bytes(b[8..16].try_into().unwrap());

        Ok(Self {
            ty,
            flags,
            unit_id,
            offset,
            len,
        })
    }

    /// Decodes a frame header from a slice, verifying exact 20-byte length.
    pub fn decode_slice(slice: &[u8]) -> Result<Self, ProtoError> {
        if slice.len() != FRAME_HEADER_LEN {
            return Err(ProtoError::InvalidHeaderLength(slice.len()));
        }
        let b: &[u8; FRAME_HEADER_LEN] = slice.try_into().unwrap();
        Self::decode(b)
    }
}

/// Wire error codes (§6.14).
///
/// Unrecognized future error bytes decode into `Self::Unknown(u8)` so additive
/// error codes introduced in newer minor versions never break message parsing (N6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WireErrorCode {
    /// 0x01 E_PROTOCOL: Malformed or illegal frame.
    Protocol,
    /// 0x02 E_VERSION: No common protocol version.
    Version,
    /// 0x03 E_AUTH: Handshake, QR, or SAS commitment failure.
    Auth,
    /// 0x04 E_REJECTED: User declined offer.
    Rejected,
    /// 0x05 E_BUSY: Peer is currently busy in another session.
    Busy,
    /// 0x06 E_NO_SPACE: Insufficient destination free space.
    NoSpace,
    /// 0x07 E_PATH_INVALID: An entry violates path security rules.
    PathInvalid,
    /// 0x08 E_LIMIT: Protocol limit exceeded (depth, count, size).
    Limit,
    /// 0x09 E_HASH_MISMATCH: Integrity failure (chaining value or root mismatch).
    HashMismatch,
    /// 0x0A E_IO: Disk or storage I/O error.
    Io,
    /// 0x0B E_CANCELLED: Transfer cancelled by user or peer.
    Cancelled,
    /// 0x0C E_TIMEOUT: Liveness failure (keepalive or ping timeout).
    Timeout,
    /// 0x0D E_SOURCE_CHANGED: Source file changed during read.
    SourceChanged,
    /// 0x0E E_UNSUPPORTED: Target filesystem or feature cannot hold entry.
    Unsupported,
    /// Unrecognized wire error code from a newer peer (preserved for logging/UI).
    Unknown(u8),
}

impl WireErrorCode {
    /// Returns the numeric wire code byte.
    pub const fn as_u8(&self) -> u8 {
        match self {
            Self::Protocol => 0x01,
            Self::Version => 0x02,
            Self::Auth => 0x03,
            Self::Rejected => 0x04,
            Self::Busy => 0x05,
            Self::NoSpace => 0x06,
            Self::PathInvalid => 0x07,
            Self::Limit => 0x08,
            Self::HashMismatch => 0x09,
            Self::Io => 0x0A,
            Self::Cancelled => 0x0B,
            Self::Timeout => 0x0C,
            Self::SourceChanged => 0x0D,
            Self::Unsupported => 0x0E,
            Self::Unknown(code) => *code,
        }
    }

    /// Converts a wire byte into a `WireErrorCode`, preserving unknown future codes as `Unknown(u8)`.
    pub const fn from_u8(code: u8) -> Self {
        match code {
            0x01 => Self::Protocol,
            0x02 => Self::Version,
            0x03 => Self::Auth,
            0x04 => Self::Rejected,
            0x05 => Self::Busy,
            0x06 => Self::NoSpace,
            0x07 => Self::PathInvalid,
            0x08 => Self::Limit,
            0x09 => Self::HashMismatch,
            0x0A => Self::Io,
            0x0B => Self::Cancelled,
            0x0C => Self::Timeout,
            0x0D => Self::SourceChanged,
            0x0E => Self::Unsupported,
            other => Self::Unknown(other),
        }
    }

    /// Returns whether this error condition is transient and automatically retryable (§6.14).
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Busy | Self::HashMismatch | Self::Timeout)
    }

    /// Standard error string identifier (e.g. "E_PROTOCOL").
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Protocol => "E_PROTOCOL",
            Self::Version => "E_VERSION",
            Self::Auth => "E_AUTH",
            Self::Rejected => "E_REJECTED",
            Self::Busy => "E_BUSY",
            Self::NoSpace => "E_NO_SPACE",
            Self::PathInvalid => "E_PATH_INVALID",
            Self::Limit => "E_LIMIT",
            Self::HashMismatch => "E_HASH_MISMATCH",
            Self::Io => "E_IO",
            Self::Cancelled => "E_CANCELLED",
            Self::Timeout => "E_TIMEOUT",
            Self::SourceChanged => "E_SOURCE_CHANGED",
            Self::Unsupported => "E_UNSUPPORTED",
            Self::Unknown(_) => "E_UNKNOWN",
        }
    }
}

impl From<WireErrorCode> for u8 {
    fn from(code: WireErrorCode) -> Self {
        code.as_u8()
    }
}

impl From<u8> for WireErrorCode {
    fn from(code: u8) -> Self {
        Self::from_u8(code)
    }
}

impl Serialize for WireErrorCode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u8(self.as_u8())
    }
}

impl<'de> Deserialize<'de> for WireErrorCode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let code = u8::deserialize(deserializer)?;
        Ok(Self::from_u8(code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_appendix_d3_worked_example() {
        // Worked hex example from Appendix D.3:
        // 10 00 00 00 | 00 00 00 2A | 00 00 00 00 00 80 00 00 | 00 40 00 00
        // type=FILE_CHUNK flags=0 rsvd=0 unit_id=42 offset=8 MiB len=4 MiB
        let expected_bytes: [u8; 20] = [
            0x10, 0x00, 0x00, 0x00, // type: 0x10 (FileChunk), flags: 0, rsvd: 0, 0
            0x00, 0x00, 0x00, 0x2A, // unit_id: 42
            0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, // offset: 8 MiB (8,388,608)
            0x00, 0x40, 0x00, 0x00, // length: 4 MiB (4,194,304)
        ];

        let header = FrameHeader {
            ty: FrameType::FileChunk,
            flags: FrameFlags::empty(),
            unit_id: 42,
            offset: 8 * 1024 * 1024,
            len: 4 * 1024 * 1024,
        };

        assert_eq!(header.encode(), expected_bytes);

        let decoded = FrameHeader::decode(&expected_bytes).unwrap();
        assert_eq!(decoded, header);
    }

    #[test]
    fn test_reserved_header_bytes_rejected() {
        let mut bytes = FrameHeader {
            ty: FrameType::Ping,
            flags: FrameFlags::empty(),
            unit_id: 0,
            offset: 0,
            len: 8,
        }
        .encode();

        bytes[2] = 1;
        assert_eq!(
            FrameHeader::decode(&bytes),
            Err(ProtoError::ReservedNonZero)
        );

        bytes[2] = 0;
        bytes[3] = 1;
        assert_eq!(
            FrameHeader::decode(&bytes),
            Err(ProtoError::ReservedNonZero)
        );
    }

    #[test]
    fn test_oversize_payload_rejected() {
        let mut bytes = FrameHeader {
            ty: FrameType::FileChunk,
            flags: FrameFlags::empty(),
            unit_id: 1,
            offset: 0,
            len: 100,
        }
        .encode();

        let oversize = MAX_FRAME_PAYLOAD + 1;
        bytes[16..20].copy_from_slice(&oversize.to_be_bytes());
        assert_eq!(
            FrameHeader::decode(&bytes),
            Err(ProtoError::FramePayloadTooLarge {
                len: oversize,
                max: MAX_FRAME_PAYLOAD,
            })
        );
    }

    #[test]
    fn test_reserved_flags_rejected() {
        let mut bytes = FrameHeader {
            ty: FrameType::Ping,
            flags: FrameFlags::empty(),
            unit_id: 0,
            offset: 0,
            len: 8,
        }
        .encode();

        bytes[1] = 1 << 3; // bit 3 is reserved
        assert_eq!(
            FrameHeader::decode(&bytes),
            Err(ProtoError::ReservedFlags(1 << 3))
        );
    }

    #[test]
    fn test_wire_error_code_cbor_serde() {
        let code = WireErrorCode::NoSpace;
        let mut buf = Vec::new();
        ciborium::into_writer(&code, &mut buf).unwrap();
        let decoded: WireErrorCode = ciborium::from_reader(&buf[..]).unwrap();
        assert_eq!(decoded, code);
    }
}
