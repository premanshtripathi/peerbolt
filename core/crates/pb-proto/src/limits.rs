// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Protocol constants and limits for Peerbolt.
//!
//! Defined in `docs/PLAN_V2.md` (§6.15 & Appendix A).

/// Peerbolt wire protocol version.
pub const PROTO_VERSION: u16 = 1;

/// Fixed 4-byte magic header for the pre-handshake `Hello` message.
pub const HELLO_MAGIC: [u8; 4] = *b"PBH1";

/// Exact byte length of the pre-handshake `Hello` message.
pub const HELLO_LEN: usize = 64;

/// Fixed 4-byte magic header for discovery UDP beacons.
pub const BEACON_MAGIC: [u8; 4] = *b"PBB1";

/// Maximum byte length of discovery UDP beacons (fixed at 128 bytes).
pub const MAX_BEACON_LEN: usize = 128;

/// Default TCP port for Peerbolt listener.
pub const DEFAULT_TCP_PORT: u16 = 41330;

/// Default UDP port for discovery beacons.
pub const BEACON_UDP_PORT: u16 = 41318;

/// Standard mDNS UDP port.
pub const MDNS_UDP_PORT: u16 = 5353;

/// Noise record ciphertext maximum length in bytes.
pub const MAX_RECORD_CIPHERTEXT: usize = 65_535;

/// AEAD authentication tag length in bytes (Poly1305 / AES-GCM).
pub const AEAD_TAG_LEN: usize = 16;

/// Noise record plaintext maximum length in bytes (65,535 - 16).
pub const MAX_RECORD_PLAINTEXT: usize = 65_519;

/// Frame header length in bytes.
pub const FRAME_HEADER_LEN: usize = 20;

/// Maximum payload length for a single frame (4 MiB).
pub const MAX_FRAME_PAYLOAD: u32 = 4 * 1024 * 1024;

/// Size of a standard segmented file unit (8 MiB).
pub const SEGMENT_LEN: u64 = 8 * 1024 * 1024;

/// Threshold size under which files are assigned to the pack lane (1 MiB).
pub const PACK_THRESHOLD_LEN: u64 = 1024 * 1024;

/// Target size for a pack of small files (8 MiB).
pub const PACK_TARGET_LEN: u64 = 8 * 1024 * 1024;

/// Hard cap size for a pack (12 MiB).
pub const PACK_HARD_CAP_LEN: u64 = 12 * 1024 * 1024;

/// Maximum number of small file members in a single pack.
pub const MAX_PACK_MEMBERS: usize = 4096;

/// Maximum number of file/directory entries in a single manifest page.
pub const MAX_MANIFEST_PAGE_ENTRIES: usize = 4096;

/// Maximum byte length of uncompressed CBOR control and manifest payloads (1 MiB).
pub const MAX_CONTROL_PAYLOAD: usize = 1024 * 1024;

/// Maximum UTF-8 byte length of a wire path.
pub const MAX_PATH_BYTES: usize = 4096;

/// Maximum UTF-8 byte length of a single path component.
pub const MAX_COMPONENT_BYTES: usize = 255;

/// Maximum depth (number of components) of a path.
pub const MAX_PATH_DEPTH: usize = 128;

/// Maximum display name length in bytes in a beacon.
pub const MAX_BEACON_NAME_LEN: usize = 48;

/// DNS-SD service type.
pub const SERVICE_TYPE: &str = "_peerbolt._tcp";

/// Prologue label for control connection Noise handshake.
pub const PROLOGUE_LABEL: &[u8] = b"PBSP1";

/// Prologue label for data connection Noise handshake.
pub const PROLOGUE_LABEL_DATA: &[u8] = b"PBSP1-data";

/// Maximum concurrent data connections per session.
pub const MAX_DATA_CONNECTIONS: usize = 16;

/// Maximum manifest pages the sender may send ahead of acknowledgments.
pub const MAX_MANIFEST_AHEAD_PAGES: usize = 4;

/// Maximum acknowledged-not-completed manifest pages (sliding window).
pub const MAX_MANIFEST_WINDOW_PAGES: usize = 8;

/// Session reconnect window in seconds.
pub const RECONNECT_WINDOW_SECS: u64 = 120;
