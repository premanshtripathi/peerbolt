// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Peer trust store, auto-accept policies, and key-change warning detection.
//!
//! Normative according to `docs/PLAN_V2.md` (§5.6).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::CryptoError;
use crate::identity::PeerId;
use crate::kdf::{matches_discovery_token, matches_trusted_discovery_token};

/// Magic bytes identifying a versioned `trust.bin` store header (N4).
pub const TRUST_STORE_MAGIC: [u8; 4] = *b"PBT1";

/// Current `trust.bin` binary format version.
pub const TRUST_STORE_VERSION: u16 = 1;

/// Length of the versioned `trust.bin` header in bytes (`magic[4] || version[2] || reserved[2]`).
pub const TRUST_STORE_HEADER_LEN: usize = 8;

/// Default auto-accept transfer limit: 2 GiB (2,147,483,648 bytes).
pub const DEFAULT_AUTO_ACCEPT_CAP: u64 = 2 * 1024 * 1024 * 1024;

/// Normative extension denylist per §5.6.
pub const NORMATIVE_DENIED_EXTENSIONS: &[&str] = &[
    "exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "jar", "apk", "app", "dmg", "pkg", "sh", "lnk",
    "scr",
];

/// Trust classification levels for remote devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TrustLevel {
    /// First contact, unverified device.
    Unknown = 0,
    /// Verified via SAS confirmation or QR code pairing.
    Verified = 1,
    /// Verified device explicitly trusted by the user, eligible for auto-accept within limits.
    Trusted = 2,
    /// Explicitly blocked device; all offers and connections refused.
    Blocked = 3,
}

fn default_true() -> bool {
    true
}

/// Granular per-device auto-accept & clipboard policy applied to `Trusted` peers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoAcceptPolicy {
    /// Maximum transfer size in bytes per session (default 2 GiB).
    pub max_session_bytes: u64,
    /// File extensions that disqualify a transfer from auto-accept.
    pub denied_extensions: Vec<String>,
    /// Whether regular files/folders from this trusted peer auto-accept without prompting.
    #[serde(default = "default_true")]
    pub auto_accept_files: bool,
    /// Whether ephemeral clipboard transfers (text/links/screenshots) auto-accept without prompting.
    #[serde(default)]
    pub auto_accept_clipboard: bool,
    /// Whether received clipboard payloads automatically copy to the OS clipboard when permitted.
    #[serde(default)]
    pub auto_copy_clipboard: bool,
}

impl Default for AutoAcceptPolicy {
    fn default() -> Self {
        Self {
            max_session_bytes: DEFAULT_AUTO_ACCEPT_CAP,
            denied_extensions: NORMATIVE_DENIED_EXTENSIONS
                .iter()
                .map(|&s| s.to_string())
                .collect(),
            auto_accept_files: true,
            auto_accept_clipboard: false,
            auto_copy_clipboard: false,
        }
    }
}

impl AutoAcceptPolicy {
    /// Creates a strict manual-confirm policy with all three granular toggles disabled.
    pub fn manual_default() -> Self {
        Self {
            auto_accept_files: false,
            auto_accept_clipboard: false,
            auto_copy_clipboard: false,
            ..Self::default()
        }
    }
}

impl AutoAcceptPolicy {
    /// Checks whether an offer with the specified total byte size and file names qualifies for auto-accept.
    pub fn check_offer(&self, total_bytes: u64, filenames: &[&str]) -> bool {
        if total_bytes > self.max_session_bytes {
            return false;
        }

        for filename in filenames {
            if self.is_filename_denied(filename) {
                return false;
            }
        }

        true
    }

    /// Checks if a filename has a denied extension.
    pub fn is_filename_denied(&self, filename: &str) -> bool {
        // Strip path components
        let name = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
        if let Some(pos) = name.rfind('.') {
            if pos > 0 && pos + 1 < name.len() {
                let ext = &name[pos + 1..];
                for denied in &self.denied_extensions {
                    if ext.eq_ignore_ascii_case(denied) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Persistent record of a known remote peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRecord {
    /// Derived 16-byte Peer ID.
    pub peer_id: PeerId,
    /// Static public key of the device.
    pub static_pub: [u8; 32],
    /// Unix timestamp when the peer was first seen.
    pub first_seen: u64,
    /// Unix timestamp when the peer was most recently active.
    pub last_seen: u64,
    /// Last advertised human-readable display name.
    pub last_display_name: String,
    /// Current trust level.
    pub level: TrustLevel,
    /// Optional custom auto-accept policy (for `Trusted` peers).
    pub auto_accept_policy: Option<AutoAcceptPolicy>,
    /// Optional pairing secret for rotating discovery token verification.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair_secret: Option<Zeroizing<[u8; 32]>>,
}

/// Result of evaluating a candidate remote peer against the trust store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerVerificationResult {
    /// Peer is recognized with the given trust level.
    Known(TrustLevel),
    /// Peer is completely unknown.
    Unknown,
    /// Red warning: A known Peer ID or display name presented a different static public key!
    KeyChanged {
        /// The previously recorded static public key.
        existing_pub: [u8; 32],
    },
}

/// In-memory and MAC-authenticated persistent trust store.
#[derive(Clone, Default, Debug)]
pub struct TrustStore {
    peers: HashMap<PeerId, PeerRecord>,
}

impl TrustStore {
    /// Creates an empty trust store.
    pub fn new() -> Self {
        Self {
            peers: HashMap::new(),
        }
    }

    /// Returns a copy of all peer records currently stored.
    pub fn all_records(&self) -> Vec<PeerRecord> {
        self.peers.values().cloned().collect()
    }

    /// Inserts or updates a peer record.
    pub fn insert(&mut self, record: PeerRecord) {
        self.peers.insert(record.peer_id, record);
    }

    /// Looks up a peer record by `PeerId`.
    pub fn get(&self, peer_id: &PeerId) -> Option<&PeerRecord> {
        self.peers.get(peer_id)
    }

    /// Returns a mutable reference to a peer record by `PeerId`.
    pub fn get_mut(&mut self, peer_id: &PeerId) -> Option<&mut PeerRecord> {
        self.peers.get_mut(peer_id)
    }

    /// Removes a peer record by `PeerId`.
    pub fn remove(&mut self, peer_id: &PeerId) -> Option<PeerRecord> {
        self.peers.remove(peer_id)
    }

    /// Removes stale peer records that share `display_name` with a different `PeerId`
    /// when a user explicitly approves a TOFU key replacement (§5.5).
    pub fn remove_by_display_name_except(&mut self, display_name: &str, keep_peer_id: &PeerId) {
        if display_name.is_empty() {
            return;
        }
        self.peers
            .retain(|pid, rec| pid == keep_peer_id || rec.last_display_name != display_name);
    }

    /// Finds a peer record by exact display name.
    pub fn find_by_display_name(&self, display_name: &str) -> Option<&PeerRecord> {
        self.peers
            .values()
            .find(|record| record.last_display_name == display_name)
    }

    /// Finds a peer record matching a rotating discovery token at `current_epoch`.
    pub fn find_by_token(
        &self,
        current_epoch: u64,
        candidate_token: &[u8; 16],
    ) -> Option<&PeerRecord> {
        self.peers.values().find(|record| {
            if let Some(ref pair_sec) = record.pair_secret {
                matches_discovery_token(pair_sec, current_epoch, candidate_token)
            } else {
                false
            }
        })
    }

    /// Finds a `Trusted` peer matching a rotating `Trusted Only` discovery token at `current_epoch`.
    pub fn find_by_trusted_token(
        &self,
        current_epoch: u64,
        candidate_token: &[u8; 16],
    ) -> Option<&PeerRecord> {
        self.peers.values().find(|record| {
            if record.level != TrustLevel::Trusted {
                return false;
            }
            if record.static_pub != [0u8; 32]
                && matches_trusted_discovery_token(
                    &record.static_pub,
                    current_epoch,
                    candidate_token,
                )
            {
                return true;
            }
            if let Some(ref pair_sec) = record.pair_secret {
                return matches_discovery_token(pair_sec, current_epoch, candidate_token);
            }
            false
        })
    }

    /// Evaluates a candidate peer presentation to identify known peers, unknown peers,
    /// or critical **Key-Changed** impersonation attempts.
    pub fn check_peer(
        &self,
        candidate_peer_id: &PeerId,
        candidate_static_pub: &[u8; 32],
        candidate_display_name: Option<&str>,
    ) -> PeerVerificationResult {
        // If candidate static_pub does not match candidate_peer_id, reject as Unknown
        let expected_id = PeerId::from_public_key(candidate_static_pub);
        if expected_id != *candidate_peer_id {
            return PeerVerificationResult::Unknown;
        }

        // Check if candidate_peer_id is already in the database
        if let Some(existing) = self.get(candidate_peer_id) {
            if existing.static_pub != *candidate_static_pub {
                return PeerVerificationResult::KeyChanged {
                    existing_pub: existing.static_pub,
                };
            }
            return PeerVerificationResult::Known(existing.level);
        }

        // Check if an existing pairing shared the same display name but had a different key
        if let Some(name) = candidate_display_name {
            if !name.is_empty() {
                if let Some(existing) = self.find_by_display_name(name) {
                    if existing.static_pub != *candidate_static_pub {
                        return PeerVerificationResult::KeyChanged {
                            existing_pub: existing.static_pub,
                        };
                    }
                }
            }
        }

        PeerVerificationResult::Unknown
    }

    /// Evaluates whether an incoming transfer offer from `peer_id` qualifies for auto-acceptance.
    pub fn qualifies_for_auto_accept(
        &self,
        peer_id: &PeerId,
        total_bytes: u64,
        filenames: &[&str],
    ) -> bool {
        if let Some(record) = self.get(peer_id) {
            if record.level == TrustLevel::Trusted {
                let default_policy = AutoAcceptPolicy::default();
                let policy = record
                    .auto_accept_policy
                    .as_ref()
                    .unwrap_or(&default_policy);
                return policy.check_offer(total_bytes, filenames);
            }
        }
        false
    }

    /// Detects the serialized format version of `trust.bin` bytes (`0` = legacy headerless v0).
    #[must_use]
    pub fn detect_format_version(bytes: &[u8]) -> u16 {
        if bytes.len() >= TRUST_STORE_HEADER_LEN && bytes[..4] == TRUST_STORE_MAGIC {
            u16::from_be_bytes([bytes[4], bytes[5]])
        } else {
            0
        }
    }

    /// Serializes all peer records into v1 versioned format (`PBT1 || u16 BE 1 || [0,0] || MAC[32] || CBOR`),
    /// authenticating both the 8-byte header and the CBOR payload with keyed BLAKE3.
    pub fn save_to_bytes(&self, mac_key: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let records: Vec<&PeerRecord> = self.peers.values().collect();
        let mut cbor_bytes = Vec::new();
        ciborium::into_writer(&records, &mut cbor_bytes)
            .map_err(|e| CryptoError::Cbor(e.to_string()))?;

        let mut header = [0u8; TRUST_STORE_HEADER_LEN];
        header[..4].copy_from_slice(&TRUST_STORE_MAGIC);
        header[4..6].copy_from_slice(&TRUST_STORE_VERSION.to_be_bytes());

        let mut hasher = blake3::Hasher::new_keyed(mac_key);
        hasher.update(&header);
        hasher.update(&cbor_bytes);
        let tag = hasher.finalize();

        let mut out = Vec::with_capacity(TRUST_STORE_HEADER_LEN + 32 + cbor_bytes.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(tag.as_bytes());
        out.extend_from_slice(&cbor_bytes);
        Ok(out)
    }

    fn load_legacy_v0(bytes: &[u8], mac_key: &[u8; 32]) -> Result<Self, CryptoError> {
        if bytes.len() < 32 {
            return Err(CryptoError::MacVerificationFailed);
        }
        let tag = &bytes[..32];
        let cbor_bytes = &bytes[32..];

        let expected_tag = blake3::keyed_hash(mac_key, cbor_bytes);
        if tag.ct_eq(expected_tag.as_bytes()).unwrap_u8() != 1 {
            return Err(CryptoError::MacVerificationFailed);
        }

        let records: Vec<PeerRecord> =
            ciborium::from_reader(cbor_bytes).map_err(|e| CryptoError::Cbor(e.to_string()))?;

        let mut store = Self::new();
        for record in records {
            store.insert(record);
        }
        Ok(store)
    }

    /// Verifies the 32-byte MAC tag and deserializes peer records from CBOR.
    ///
    /// Supports both versioned v1 (`PBT1` header) and legacy headerless v0 `trust.bin` files (N4).
    pub fn load_from_bytes(bytes: &[u8], mac_key: &[u8; 32]) -> Result<Self, CryptoError> {
        if bytes.len() >= TRUST_STORE_HEADER_LEN && bytes[..4] == TRUST_STORE_MAGIC {
            let version = u16::from_be_bytes([bytes[4], bytes[5]]);
            let reserved = [bytes[6], bytes[7]];

            if version != TRUST_STORE_VERSION {
                // Guard against a 1-in-2^32 random v0 MAC prefix collision before rejecting.
                if let Ok(legacy) = Self::load_legacy_v0(bytes, mac_key) {
                    return Ok(legacy);
                }
                return Err(CryptoError::UnsupportedFormatVersion {
                    format: "trust.bin",
                    version,
                });
            }
            if reserved != [0, 0] {
                if let Ok(legacy) = Self::load_legacy_v0(bytes, mac_key) {
                    return Ok(legacy);
                }
                return Err(CryptoError::MacVerificationFailed);
            }
            if bytes.len() < TRUST_STORE_HEADER_LEN + 32 {
                return Err(CryptoError::MacVerificationFailed);
            }

            let header = &bytes[..TRUST_STORE_HEADER_LEN];
            let tag = &bytes[TRUST_STORE_HEADER_LEN..TRUST_STORE_HEADER_LEN + 32];
            let cbor_bytes = &bytes[TRUST_STORE_HEADER_LEN + 32..];

            let mut hasher = blake3::Hasher::new_keyed(mac_key);
            hasher.update(header);
            hasher.update(cbor_bytes);
            let expected_tag = hasher.finalize();

            if tag.ct_eq(expected_tag.as_bytes()).unwrap_u8() != 1 {
                return Err(CryptoError::MacVerificationFailed);
            }

            let records: Vec<PeerRecord> =
                ciborium::from_reader(cbor_bytes).map_err(|e| CryptoError::Cbor(e.to_string()))?;

            let mut store = Self::new();
            for record in records {
                store.insert(record);
            }
            return Ok(store);
        }

        Self::load_legacy_v0(bytes, mac_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_accept_policy_denied_extensions() {
        let policy = AutoAcceptPolicy::default();

        assert!(policy.check_offer(1024, &["document.pdf", "photo.png"]));
        assert!(!policy.check_offer(1024, &["installer.exe"]));
        assert!(!policy.check_offer(1024, &["script.SH"]));
        assert!(!policy.check_offer(1024, &["macro.vbs"]));
        assert!(!policy.check_offer(1024, &["folder/deep/evil.BAT"]));
        assert!(!policy.check_offer(3 * 1024 * 1024 * 1024, &["large_safe_file.dat"]));
    }

    #[test]
    fn test_key_changed_warning_detection() {
        let mut store = TrustStore::new();

        let static_pub1 = [1u8; 32];
        let peer_id1 = PeerId::from_public_key(&static_pub1);

        store.insert(PeerRecord {
            peer_id: peer_id1,
            static_pub: static_pub1,
            first_seen: 100,
            last_seen: 200,
            last_display_name: "Alice's Laptop".into(),
            level: TrustLevel::Verified,
            auto_accept_policy: None,
            pair_secret: None,
        });

        // 1. Same peer ID, same key -> Known
        assert_eq!(
            store.check_peer(&peer_id1, &static_pub1, Some("Alice's Laptop")),
            PeerVerificationResult::Known(TrustLevel::Verified)
        );

        // 2. Different key presenting Alice's Laptop name -> KeyChanged!
        let static_pub2 = [2u8; 32];
        let peer_id2 = PeerId::from_public_key(&static_pub2);
        assert_eq!(
            store.check_peer(&peer_id2, &static_pub2, Some("Alice's Laptop")),
            PeerVerificationResult::KeyChanged {
                existing_pub: static_pub1
            }
        );

        // 3. Unrelated device -> Unknown
        let static_pub3 = [3u8; 32];
        let peer_id3 = PeerId::from_public_key(&static_pub3);
        assert_eq!(
            store.check_peer(&peer_id3, &static_pub3, Some("Bob's Phone")),
            PeerVerificationResult::Unknown
        );
    }

    #[test]
    fn test_trust_store_persistence_and_tamper() {
        let mut store = TrustStore::new();
        let pub1 = [0xabu8; 32];
        let id1 = PeerId::from_public_key(&pub1);

        store.insert(PeerRecord {
            peer_id: id1,
            static_pub: pub1,
            first_seen: 10,
            last_seen: 20,
            last_display_name: "Phone".into(),
            level: TrustLevel::Trusted,
            auto_accept_policy: Some(AutoAcceptPolicy::default()),
            pair_secret: Some(Zeroizing::new([0xcd; 32])),
        });

        let mac_key = [0x55u8; 32];
        let bytes = store.save_to_bytes(&mac_key).unwrap();

        let loaded = TrustStore::load_from_bytes(&bytes, &mac_key).unwrap();
        assert_eq!(loaded.get(&id1).unwrap().level, TrustLevel::Trusted);

        // Verify v1 header is emitted
        assert_eq!(
            TrustStore::detect_format_version(&bytes),
            TRUST_STORE_VERSION
        );
        assert_eq!(&bytes[..4], &TRUST_STORE_MAGIC);

        // Tamper test (inside MAC and inside v1 header)
        let mut tampered = bytes.clone();
        tampered[35] ^= 0x01;
        assert!(matches!(
            TrustStore::load_from_bytes(&tampered, &mac_key),
            Err(CryptoError::MacVerificationFailed)
        ));
        let mut tampered_hdr = bytes.clone();
        tampered_hdr[6] ^= 0x01;
        assert!(matches!(
            TrustStore::load_from_bytes(&tampered_hdr, &mac_key),
            Err(CryptoError::MacVerificationFailed)
        ));
    }

    #[test]
    fn test_trust_store_legacy_v0_migration_and_future_version_guard() {
        let pub1 = [0x44u8; 32];
        let id1 = PeerId::from_public_key(&pub1);
        let record = PeerRecord {
            peer_id: id1,
            static_pub: pub1,
            first_seen: 100,
            last_seen: 200,
            last_display_name: "Legacy Phone".into(),
            level: TrustLevel::Trusted,
            auto_accept_policy: Some(AutoAcceptPolicy::default()),
            pair_secret: None,
        };
        let mac_key = [0x77u8; 32];

        // Construct authentic legacy v0 headerless bytes: MAC(cbor) || cbor
        let mut cbor_bytes = Vec::new();
        ciborium::into_writer(&vec![&record], &mut cbor_bytes).unwrap();
        let tag = blake3::keyed_hash(&mac_key, &cbor_bytes);
        let mut v0_bytes = Vec::with_capacity(32 + cbor_bytes.len());
        v0_bytes.extend_from_slice(tag.as_bytes());
        v0_bytes.extend_from_slice(&cbor_bytes);

        assert_eq!(TrustStore::detect_format_version(&v0_bytes), 0);
        let loaded = TrustStore::load_from_bytes(&v0_bytes, &mac_key).unwrap();
        assert_eq!(loaded.get(&id1).unwrap().last_display_name, "Legacy Phone");
        assert_eq!(loaded.get(&id1).unwrap().level, TrustLevel::Trusted);

        // Re-saving upgrades to v1 header format
        let upgraded = loaded.save_to_bytes(&mac_key).unwrap();
        assert_eq!(
            TrustStore::detect_format_version(&upgraded),
            TRUST_STORE_VERSION
        );
        let reloaded = TrustStore::load_from_bytes(&upgraded, &mac_key).unwrap();
        assert_eq!(
            reloaded.get(&id1).unwrap().last_display_name,
            "Legacy Phone"
        );

        // Future v2 header fails explicitly with UnsupportedFormatVersion
        let mut v2_bytes = vec![0u8; TRUST_STORE_HEADER_LEN + 32];
        v2_bytes[..4].copy_from_slice(&TRUST_STORE_MAGIC);
        v2_bytes[4..6].copy_from_slice(&2u16.to_be_bytes());
        assert!(matches!(
            TrustStore::load_from_bytes(&v2_bytes, &mac_key),
            Err(CryptoError::UnsupportedFormatVersion {
                format: "trust.bin",
                version: 2
            })
        ));
    }

    #[test]
    fn test_trusted_discovery_token_rotation_and_lookup() {
        use crate::kdf::{matches_trusted_discovery_token, trusted_discovery_token};

        let mut store = TrustStore::new();
        let trusted_pub = [0x11u8; 32];
        let trusted_id = PeerId::from_public_key(&trusted_pub);
        let verified_pub = [0x22u8; 32];
        let verified_id = PeerId::from_public_key(&verified_pub);

        store.insert(PeerRecord {
            peer_id: trusted_id,
            static_pub: trusted_pub,
            first_seen: 1,
            last_seen: 1,
            last_display_name: "Trusted Phone".into(),
            level: TrustLevel::Trusted,
            auto_accept_policy: Some(AutoAcceptPolicy::default()),
            pair_secret: None,
        });
        store.insert(PeerRecord {
            peer_id: verified_id,
            static_pub: verified_pub,
            first_seen: 1,
            last_seen: 1,
            last_display_name: "Verified Only".into(),
            level: TrustLevel::Verified,
            auto_accept_policy: None,
            pair_secret: None,
        });

        let epoch = 1000u64;
        let tok_curr = trusted_discovery_token(&trusted_pub, epoch);
        let tok_prev = trusted_discovery_token(&trusted_pub, epoch - 1);
        let tok_next = trusted_discovery_token(&trusted_pub, epoch + 1);
        let tok_far = trusted_discovery_token(&trusted_pub, epoch + 3);
        let tok_verified = trusted_discovery_token(&verified_pub, epoch);

        assert!(matches_trusted_discovery_token(
            &trusted_pub,
            epoch,
            &tok_curr
        ));
        assert!(matches_trusted_discovery_token(
            &trusted_pub,
            epoch,
            &tok_prev
        ));
        assert!(matches_trusted_discovery_token(
            &trusted_pub,
            epoch,
            &tok_next
        ));
        assert!(!matches_trusted_discovery_token(
            &trusted_pub,
            epoch,
            &tok_far
        ));

        assert_eq!(
            store
                .find_by_trusted_token(epoch, &tok_curr)
                .map(|r| r.peer_id),
            Some(trusted_id)
        );
        assert_eq!(
            store
                .find_by_trusted_token(epoch, &tok_prev)
                .map(|r| r.peer_id),
            Some(trusted_id)
        );
        assert!(store.find_by_trusted_token(epoch, &tok_far).is_none());
        // Verified-only peers must not match Trusted Only discovery
        assert!(store.find_by_trusted_token(epoch, &tok_verified).is_none());
    }
}
