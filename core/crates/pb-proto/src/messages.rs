// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! CBOR control and manifest payload definitions.
//!
//! Defined in `docs/PLAN_V2.md` (§6.7, §6.8).
//! Payloads are serialized using CBOR maps for extensible forward compatibility.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::ProtoError;
use crate::frame::WireErrorCode;
use crate::limits::MAX_CONTROL_PAYLOAD;

/// Collision resolution policy chosen by receiver in `OfferReply` (§6.7, §7.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollisionPolicy {
    /// Auto-rename colliding incoming file (e.g., `file (1).ext`). Default.
    AutoRename,
    /// Overwrite existing file unconditionally.
    Overwrite,
    /// Skip transfer of colliding file.
    Skip,
}

/// Filesystem capability report provided by receiver (§6.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsCaps {
    /// Maximum supported single file size in bytes (e.g. 4 GiB on FAT32).
    pub max_file_size: u64,
    /// Whether target filesystem is case sensitive.
    pub case_sensitive: bool,
    /// Whether target filesystem is normalization-insensitive (e.g., APFS / HFS+).
    pub normalization_insensitive: bool,
}

/// Destination configuration and limits returned in `OfferReply` (§6.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationInfo {
    /// Policy for naming collisions.
    pub collision_policy: CollisionPolicy,
    /// Available free space in bytes at destination root.
    pub free_bytes: u64,
    /// Destination filesystem capabilities.
    pub fs: FsCaps,
}

/// Session limits proposed by receiver in `OfferReply` (§6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferLimits {
    /// Maximum entries the receiver is willing to accept.
    pub max_entries: u64,
    /// Maximum directory hierarchy depth.
    pub max_depth: u16,
}

/// Features advertised in `Offer` (§6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OfferFeatures {
    /// Sender supports adaptive Zstandard compression.
    pub zstd: bool,
    /// Sender supports small-file pack lane.
    pub packs: bool,
    /// Payload is an ephemeral clipboard transfer (text, link, or screenshot).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clipboard: bool,
}

/// Summary of transfer contents displayed to receiver user (§6.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferSummary {
    /// Up to 64 root file/folder names (each <= 255 B) for preview.
    pub root_names: Vec<String>,
    /// Estimated number of files.
    pub files_est: u64,
    /// Estimated number of directories.
    pub dirs_est: u64,
    /// Estimated total bytes to transfer.
    pub bytes_est: u64,
    /// Whether the estimate is authoritative (final) or partial.
    pub estimate_final: bool,
    /// Whether any transferred items have the executable flag set.
    pub has_executables_hint: bool,
}

/// Session initiation offer sent from Sender to Receiver (Frame `0x01` OFFER, §6.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// Random 16-byte identifier uniquely identifying this offer.
    pub offer_id: [u8; 16],
    /// Human-readable summary for display on receiver confirmation UI.
    pub summary: OfferSummary,
    /// Supported session features.
    pub features: OfferFeatures,
}

/// Feature flags negotiated in `OfferReply` (§6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OfferReplyFeatures {
    /// Receiver agrees to Zstandard compression.
    pub zstd: bool,
}

/// Receiver response to an `Offer` (Frame `0x02` OFFER_REPLY, §6.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferReply {
    /// Whether the user accepted the transfer.
    pub accept: bool,
    /// Rejection reason code if `accept` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reject_reason: Option<WireErrorCode>,
    /// Destination storage capabilities and free space (present if accepted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest: Option<DestinationInfo>,
    /// Receiver constraints and limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<OfferLimits>,
    /// Agreed session features.
    pub features: OfferReplyFeatures,
}

/// Kind of entry in a manifest (§6.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntryKind {
    /// Standard regular file.
    File = 0,
    /// Directory container.
    Dir = 1,
}

/// Scheduling lane for a file entry (§6.8, §6.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Lane {
    /// Segmented lane (files >= 1 MiB, 8 MiB units with CV trailers).
    Segmented = 0,
    /// Pack lane (files < 1 MiB packed together with pack hash).
    Pack = 1,
}

/// A single file or directory item in a manifest page (§6.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Dense, monotonically increasing entry identifier.
    pub id: u32,
    /// File or directory.
    pub kind: EntryKind,
    /// Relative path separated by `/`, validated against wire rules.
    pub path: String,
    /// File size in bytes (0 for directories).
    pub size: u64,
    /// Last modified timestamp in nanoseconds since UNIX epoch.
    pub mtime_ns: i64,
    /// Mode flags: bit 0 = executable; bits 1..15 reserved.
    pub mode_flags: u16,
    /// Scheduling work queue lane.
    pub lane: Lane,
}

impl Entry {
    /// Mode flag bit 0: executable permission.
    pub const MODE_EXECUTABLE: u16 = 1 << 0;

    /// Checks if the executable mode bit is set.
    pub const fn is_executable(&self) -> bool {
        (self.mode_flags & Self::MODE_EXECUTABLE) != 0
    }
}

/// Descriptor of small files bundled into a pack (§6.8, §6.9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDesc {
    /// Unique pack identifier within this session.
    pub pack_id: u32,
    /// Member entry IDs in concatenation order (may be delta-coded on the wire).
    pub members: Vec<u32>,
    /// Total concatenated uncompressed byte length of all member files.
    pub total_bytes: u64,
}

/// Payload of a streaming manifest page (Frame `0x03` MANIFEST_PAGE, §6.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestPagePayload {
    /// Page number (0-indexed, sequentially increasing).
    pub page_no: u32,
    /// Manifest entries contained within this page (<= 4096).
    pub entries: Vec<Entry>,
    /// Pack descriptors grouping small files from this or prior pages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<PackDesc>,
}

/// Reason for skipping an entry on destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkipReason {
    /// Identical file already exists (matching relative path, size, and mtime).
    Identical,
    /// File exists and policy is Skip.
    Exists,
}

/// Disposition returned for an individual entry in `ManifestAckPayload` (§6.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryDisposition {
    /// Accept as a new file/directory.
    New,
    /// Resume an incomplete transfer with existing completed segments bitmap.
    Resume {
        /// Run-length encoded or byte bitmap of completed segments.
        bitmap: Vec<u8>,
    },
    /// Skip transfer of this entry.
    Skip(SkipReason),
    /// Reject this specific entry with a wire error code.
    Reject(WireErrorCode),
}

/// Per-entry disposition pair in manifest acknowledgment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerEntryDisposition {
    /// Target entry ID.
    pub entry_id: u32,
    /// Assigned disposition.
    pub disposition: EntryDisposition,
}

/// Receiver acknowledgment for a manifest page (Frame `0x04` MANIFEST_ACK, §6.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestAckPayload {
    /// Page number being acknowledged.
    pub page_no: u32,
    /// Per-entry disposition decisions.
    pub dispositions: Vec<PerEntryDisposition>,
}

/// Final manifest summary totals (Frame `0x05` MANIFEST_END, §6.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEndPayload {
    /// Total number of manifest pages transmitted.
    pub total_pages: u32,
    /// Total number of entries in the transfer session.
    pub total_entries: u64,
}

/// Receiver durability acknowledgment (Frame `0x15` UNIT_COMMIT, §6.4, §6.11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitCommitPayload {
    /// List of unit IDs (segment indexes or pack IDs) now durable on disk.
    pub durable_units: Vec<u32>,
}

/// Control connection signaling message (Frame `0x20` CONTROL, §6.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlMessage {
    /// Pause transmission; currently in-flight units finish.
    Pause,
    /// Resume transmission after pause.
    Resume,
    /// Cancel session.
    Cancel {
        /// Whether the receiver should delete partial `.part` files.
        delete_partial: bool,
        /// Optional human-readable reason string.
        reason: Option<String>,
    },
    /// Link migration hint suggesting alternative peer socket addresses.
    LinkHint {
        /// Candidate IP:port socket addresses.
        addresses: Vec<String>,
    },
}

/// Error frame payload (Frame `0x23` ERROR, §6.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorPayload {
    /// Protocol error code.
    pub code: WireErrorCode,
    /// Detailed diagnostic information.
    pub detail: String,
}

/// Final session completion summary (Frame `0x30` SESSION_END, §6.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEndPayload {
    /// Total files successfully transferred.
    pub files_transferred: u64,
    /// Total bytes successfully transferred.
    pub bytes_transferred: u64,
    /// Number of failed files.
    pub failures: u64,
}

/// Serializes any type into CBOR bytes, ensuring result <= `MAX_CONTROL_PAYLOAD`.
pub fn encode_cbor<T: Serialize>(val: &T) -> Result<Vec<u8>, ProtoError> {
    let mut buf = Vec::new();
    ciborium::into_writer(val, &mut buf).map_err(|e| ProtoError::CborEncode(e.to_string()))?;
    if buf.len() > MAX_CONTROL_PAYLOAD {
        return Err(ProtoError::PayloadTooLarge {
            len: buf.len(),
            max: MAX_CONTROL_PAYLOAD,
        });
    }
    Ok(buf)
}

/// Deserializes a CBOR slice into target type, enforcing `bytes.len() <= MAX_CONTROL_PAYLOAD`.
pub fn decode_cbor<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ProtoError> {
    if bytes.len() > MAX_CONTROL_PAYLOAD {
        return Err(ProtoError::PayloadTooLarge {
            len: bytes.len(),
            max: MAX_CONTROL_PAYLOAD,
        });
    }
    ciborium::from_reader(bytes).map_err(|e| ProtoError::CborDecode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_offer_cbor_roundtrip() {
        let offer = Offer {
            offer_id: [0x42; 16],
            summary: OfferSummary {
                root_names: vec!["photos".to_string(), "video.mp4".to_string()],
                files_est: 100,
                dirs_est: 5,
                bytes_est: 1024 * 1024 * 50,
                estimate_final: true,
                has_executables_hint: false,
            },
            features: OfferFeatures {
                zstd: true,
                packs: true,
                clipboard: false,
            },
        };

        let encoded = encode_cbor(&offer).unwrap();
        let decoded: Offer = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, offer);
    }

    #[test]
    fn test_offer_reply_cbor_roundtrip() {
        let reply = OfferReply {
            accept: true,
            reject_reason: None,
            dest: Some(DestinationInfo {
                collision_policy: CollisionPolicy::AutoRename,
                free_bytes: 10 * 1024 * 1024 * 1024,
                fs: FsCaps {
                    max_file_size: u64::MAX,
                    case_sensitive: true,
                    normalization_insensitive: false,
                },
            }),
            limits: Some(OfferLimits {
                max_entries: 1_000_000,
                max_depth: 128,
            }),
            features: OfferReplyFeatures { zstd: true },
        };

        let encoded = encode_cbor(&reply).unwrap();
        let decoded: OfferReply = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, reply);
    }

    #[test]
    fn test_manifest_page_cbor_roundtrip() {
        let page = ManifestPagePayload {
            page_no: 0,
            entries: vec![
                Entry {
                    id: 0,
                    kind: EntryKind::Dir,
                    path: "photos".to_string(),
                    size: 0,
                    mtime_ns: 1700000000000,
                    mode_flags: 0,
                    lane: Lane::Segmented,
                },
                Entry {
                    id: 1,
                    kind: EntryKind::File,
                    path: "photos/img1.jpg".to_string(),
                    size: 500_000,
                    mtime_ns: 1700000001000,
                    mode_flags: 0,
                    lane: Lane::Pack,
                },
            ],
            packs: vec![PackDesc {
                pack_id: 0,
                members: vec![1],
                total_bytes: 500_000,
            }],
        };

        let encoded = encode_cbor(&page).unwrap();
        let decoded: ManifestPagePayload = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, page);
    }

    #[test]
    fn test_control_message_roundtrip() {
        let msg = ControlMessage::Cancel {
            delete_partial: true,
            reason: Some("User requested stop".to_string()),
        };

        let encoded = encode_cbor(&msg).unwrap();
        let decoded: ControlMessage = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn test_error_payload_roundtrip() {
        let err = ErrorPayload {
            code: WireErrorCode::PathInvalid,
            detail: "Path contains control character".to_string(),
        };

        let encoded = encode_cbor(&err).unwrap();
        let decoded: ErrorPayload = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, err);
    }

    #[test]
    fn test_session_end_roundtrip() {
        let end = SessionEndPayload {
            files_transferred: 42,
            bytes_transferred: 12345678,
            failures: 0,
        };

        let encoded = encode_cbor(&end).unwrap();
        let decoded: SessionEndPayload = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, end);
    }
}
