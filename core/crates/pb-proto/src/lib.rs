// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-proto` — Wire types, codecs, limits, and safety validators for Peerbolt.
//!
//! According to `docs/PROTOCOL.md` (§3.2, §3.3, §4.3, §5.2, §6.1–§6.15, §7.7,
//! Appendix A, Appendix B.2, Appendix B.6):
//! - Zero-I/O leaf crate: no `tokio`, no networking, no filesystem calls.
//! - Defines fixed-binary codecs (`Hello`, `FrameHeader`, `Beacon`).
//! - Defines CBOR control and manifest schemas (`Offer`, `ManifestPagePayload`, etc.).
//! - Validates wire paths strictly before storage processing.

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod beacon;
pub mod error;
pub mod frame;
pub mod hello;
pub mod limits;
pub mod messages;
pub mod path;

// Top-level re-exports for ergonomic usage across Peerbolt crates.
pub use beacon::{Beacon, BeaconFlags};
pub use error::ProtoError;
pub use frame::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
pub use hello::{
    negotiate, CipherSuite, Hello, HelloIntent, NegotiatedParams, TransportRole, CIPHER_AES_GCM_HW,
    CIPHER_CHACHA20_POLY1305, FEATURE_AWARE_BRIDGE, FEATURE_LINK_TEST, FEATURE_MULTIPATH,
    FEATURE_PAIR_ONLY, FEATURE_PROBE_ONLY, FEATURE_ZSTD,
};
pub use limits::*;
pub use messages::{
    decode_cbor, encode_cbor, CollisionPolicy, ControlMessage, DestinationInfo, Entry,
    EntryDisposition, EntryKind, ErrorPayload, FsCaps, Lane, ManifestAckPayload,
    ManifestEndPayload, ManifestPagePayload, Offer, OfferFeatures, OfferLimits, OfferReply,
    OfferReplyFeatures, OfferSummary, PackDesc, PerEntryDisposition, SessionEndPayload, SkipReason,
    UnitCommitPayload,
};
pub use path::{validate_wire_path, PathError};
