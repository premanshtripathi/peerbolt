// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Pre-handshake Hello codec and parameter negotiation.
//!
//! Defined in `docs/PLAN_V2.md` (§5.2).
//! Sent by both sides immediately after TCP connection establishment (dialer first).
//! Exactly 64 bytes with a fixed binary layout.

use serde::{Deserialize, Serialize};

use crate::error::ProtoError;
use crate::limits::{HELLO_LEN, HELLO_MAGIC};

/// Cipher capability bit 0: AES-GCM hardware acceleration supported.
pub const CIPHER_AES_GCM_HW: u8 = 1 << 0;

/// Cipher capability bit 1: ChaCha20-Poly1305 supported.
pub const CIPHER_CHACHA20_POLY1305: u8 = 1 << 1;

/// Feature bit 0: Zstandard compression supported.
pub const FEATURE_ZSTD: u16 = 1 << 0;

/// Feature bit 1: Multipath data aggregation supported.
pub const FEATURE_MULTIPATH: u16 = 1 << 1;

/// Feature bit 2: Wi-Fi Aware bridge supported.
pub const FEATURE_AWARE_BRIDGE: u16 = 1 << 2;

/// Feature bit 3: Lightweight peer reachability probe (Msg1/Msg2 only, no transfer).
pub const FEATURE_PROBE_ONLY: u16 = 1 << 3;

/// Feature bit 4: Zero-file mutual SAS pairing session (promotes both peers to Trusted).
pub const FEATURE_PAIR_ONLY: u16 = 1 << 4;

/// Feature bit 5: Memory-only authenticated link speed test via `0xE1`/`0xE2` extension frames (#41c / B10).
pub const FEATURE_LINK_TEST: u16 = 1 << 5;

/// Transport role of the peer on this TCP connection (§6.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum TransportRole {
    /// Noise initiator: connects and sends sas_commit.
    Dialer = 0,
    /// Noise responder: listens for connections.
    Listener = 1,
}

impl TryFrom<u8> for TransportRole {
    type Error = ProtoError;

    fn try_from(val: u8) -> Result<Self, Self::Error> {
        match val {
            0 => Ok(Self::Dialer),
            1 => Ok(Self::Listener),
            other => Err(ProtoError::InvalidRole(other)),
        }
    }
}

/// Connection intent declared in the Hello packet (§5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum HelloIntent {
    /// Normal primary control connection.
    Normal = 0,
    /// Out-of-band QR pairing flow.
    QrPair = 1,
    /// Additional secondary data connection joining an existing session.
    JoinData = 2,
    /// Rejoining control connection after link migration or transient failure.
    RejoinControl = 3,
}

impl TryFrom<u8> for HelloIntent {
    type Error = ProtoError;

    fn try_from(val: u8) -> Result<Self, Self::Error> {
        match val {
            0 => Ok(Self::Normal),
            1 => Ok(Self::QrPair),
            2 => Ok(Self::JoinData),
            3 => Ok(Self::RejoinControl),
            other => Err(ProtoError::InvalidIntent(other)),
        }
    }
}

/// Negotiated Noise cipher suite (§5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CipherSuite {
    /// AES-256-GCM (Noise_XX_25519_AESGCM_BLAKE2s).
    Aes256Gcm,
    /// ChaCha20-Poly1305 (Noise_XX_25519_ChaChaPoly_BLAKE2s).
    ChaCha20Poly1305,
}

impl CipherSuite {
    /// Returns the Noise protocol name for this cipher suite.
    pub const fn noise_protocol_name(&self) -> &'static str {
        match self {
            Self::Aes256Gcm => "Noise_XX_25519_AESGCM_BLAKE2s",
            Self::ChaCha20Poly1305 => "Noise_XX_25519_ChaChaPoly_BLAKE2s",
        }
    }
}

/// Parameters negotiated between dialer and listener Hello messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NegotiatedParams {
    /// Selected wire protocol version.
    pub version: u16,
    /// Selected symmetric cipher suite.
    pub cipher_suite: CipherSuite,
    /// Common feature flags (intersection of dialer and listener feature bits).
    pub common_features: u16,
}

/// Fixed 64-byte pre-handshake Hello packet (§5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    /// Minimum supported protocol version (inclusive).
    pub proto_min: u16,
    /// Maximum supported protocol version (inclusive).
    pub proto_max: u16,
    /// Transport role (0 = Dialer, 1 = Listener).
    pub role: TransportRole,
    /// Supported cipher capabilities bitmask.
    pub cipher_caps: u8,
    /// Supported feature bits.
    pub feature_bits: u16,
    /// Connection intent.
    pub intent: HelloIntent,
    /// SAS commit (32 bytes; Dialer only, first contact; MUST be all zero for Listener).
    pub sas_commit: [u8; 32],
    /// Intent hint (Intent 1: QR nonce hash prefix; Intents 2 & 3: session_id; else zero).
    pub hint: [u8; 16],
}

impl Hello {
    /// Encodes this Hello packet into its exact 64-byte wire representation.
    pub fn encode(&self) -> [u8; HELLO_LEN] {
        let mut buf = [0u8; HELLO_LEN];
        buf[0..4].copy_from_slice(&HELLO_MAGIC);
        buf[4..6].copy_from_slice(&self.proto_min.to_be_bytes());
        buf[6..8].copy_from_slice(&self.proto_max.to_be_bytes());
        buf[8] = self.role as u8;
        buf[9] = self.cipher_caps;
        buf[10..12].copy_from_slice(&self.feature_bits.to_be_bytes());
        buf[12] = self.intent as u8;
        // buf[13..16] reserved = [0, 0, 0]
        buf[16..48].copy_from_slice(&self.sas_commit);
        buf[48..64].copy_from_slice(&self.hint);
        buf
    }

    /// Decodes a Hello packet from a 64-byte array.
    pub fn decode(buf: &[u8; HELLO_LEN]) -> Result<Self, ProtoError> {
        let magic: [u8; 4] = buf[0..4].try_into().unwrap();
        if magic != HELLO_MAGIC {
            return Err(ProtoError::InvalidMagic {
                expected: HELLO_MAGIC,
                found: magic,
            });
        }

        let proto_min = u16::from_be_bytes(buf[4..6].try_into().unwrap());
        let proto_max = u16::from_be_bytes(buf[6..8].try_into().unwrap());
        if proto_min > proto_max {
            return Err(ProtoError::InvalidVersionRange {
                min: proto_min,
                max: proto_max,
            });
        }

        let role = TransportRole::try_from(buf[8])?;
        let cipher_caps = buf[9];
        let feature_bits = u16::from_be_bytes(buf[10..12].try_into().unwrap());
        let intent = HelloIntent::try_from(buf[12])?;

        // Bytes 13..16 are reserved and MUST be all-zero.
        if buf[13] != 0 || buf[14] != 0 || buf[15] != 0 {
            return Err(ProtoError::ReservedNonZero);
        }

        let mut sas_commit = [0u8; 32];
        sas_commit.copy_from_slice(&buf[16..48]);

        // Invariant: sas_commit MUST be all-zero if role == Listener (§5.2).
        if role == TransportRole::Listener && sas_commit != [0u8; 32] {
            return Err(ProtoError::ListenerSasCommitNonZero);
        }

        let mut hint = [0u8; 16];
        hint.copy_from_slice(&buf[48..64]);

        Ok(Self {
            proto_min,
            proto_max,
            role,
            cipher_caps,
            feature_bits,
            intent,
            sas_commit,
            hint,
        })
    }

    /// Decodes a Hello packet from a slice, verifying exact length.
    pub fn decode_slice(slice: &[u8]) -> Result<Self, ProtoError> {
        if slice.len() != HELLO_LEN {
            return Err(ProtoError::InvalidHelloLength(slice.len()));
        }
        let buf: &[u8; HELLO_LEN] = slice.try_into().unwrap();
        Self::decode(buf)
    }
}

/// Deterministically negotiates protocol parameters between dialer and listener Hello messages.
///
/// Rules (§5.2):
/// 1. Roles: dialer must be `TransportRole::Dialer`, listener must be `TransportRole::Listener`.
/// 2. Version: `[proto_min, proto_max]` ranges must overlap; highest common version is selected.
/// 3. Suite: AES-256-GCM selected if and only if both sides advertise `CIPHER_AES_GCM_HW`,
///    otherwise ChaCha20-Poly1305 if both advertise `CIPHER_CHACHA20_POLY1305`.
/// 4. Features: bitwise AND of both feature masks.
pub fn negotiate(dialer: &Hello, listener: &Hello) -> Result<NegotiatedParams, ProtoError> {
    if dialer.role != TransportRole::Dialer {
        return Err(ProtoError::InvalidRoleNegotiation(
            "dialer Hello does not have Dialer role",
        ));
    }
    if listener.role != TransportRole::Listener {
        return Err(ProtoError::InvalidRoleNegotiation(
            "listener Hello does not have Listener role",
        ));
    }

    let min_common = dialer.proto_min.max(listener.proto_min);
    let max_common = dialer.proto_max.min(listener.proto_max);
    if min_common > max_common {
        return Err(ProtoError::NoCommonVersion {
            dialer: (dialer.proto_min, dialer.proto_max),
            listener: (listener.proto_min, listener.proto_max),
        });
    }
    let version = max_common;

    let dialer_aes = (dialer.cipher_caps & CIPHER_AES_GCM_HW) != 0;
    let listener_aes = (listener.cipher_caps & CIPHER_AES_GCM_HW) != 0;
    let dialer_chacha = (dialer.cipher_caps & CIPHER_CHACHA20_POLY1305) != 0;
    let listener_chacha = (listener.cipher_caps & CIPHER_CHACHA20_POLY1305) != 0;

    let cipher_suite = if dialer_aes && listener_aes {
        CipherSuite::Aes256Gcm
    } else if dialer_chacha && listener_chacha {
        CipherSuite::ChaCha20Poly1305
    } else {
        return Err(ProtoError::NoCommonCipherSuite {
            dialer: dialer.cipher_caps,
            listener: listener.cipher_caps,
        });
    };

    let common_features = dialer.feature_bits & listener.feature_bits;

    Ok(NegotiatedParams {
        version,
        cipher_suite,
        common_features,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hello_roundtrip() {
        let hello = Hello {
            proto_min: 1,
            proto_max: 2,
            role: TransportRole::Dialer,
            cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
            feature_bits: FEATURE_ZSTD | FEATURE_MULTIPATH,
            intent: HelloIntent::Normal,
            sas_commit: [0x42; 32],
            hint: [0x11; 16],
        };

        let encoded = hello.encode();
        assert_eq!(encoded.len(), 64);
        assert_eq!(&encoded[0..4], b"PBH1");
        assert_eq!(&encoded[13..16], &[0, 0, 0]);

        let decoded = Hello::decode(&encoded).unwrap();
        assert_eq!(decoded, hello);
    }

    #[test]
    fn test_listener_zero_sas_commit() {
        let mut encoded = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Listener,
            cipher_caps: CIPHER_CHACHA20_POLY1305,
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0u8; 32],
            hint: [0u8; 16],
        }
        .encode();

        assert!(Hello::decode(&encoded).is_ok());

        // Make sas_commit non-zero for listener
        encoded[16] = 1;
        assert_eq!(
            Hello::decode(&encoded),
            Err(ProtoError::ListenerSasCommitNonZero)
        );
    }

    #[test]
    fn test_reserved_bytes_non_zero() {
        let mut encoded = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: CIPHER_CHACHA20_POLY1305,
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0u8; 32],
            hint: [0u8; 16],
        }
        .encode();

        encoded[13] = 0x01;
        assert_eq!(Hello::decode(&encoded), Err(ProtoError::ReservedNonZero));
    }

    #[test]
    fn test_negotiate_success() {
        let dialer = Hello {
            proto_min: 1,
            proto_max: 3,
            role: TransportRole::Dialer,
            cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
            feature_bits: FEATURE_ZSTD | FEATURE_MULTIPATH,
            intent: HelloIntent::Normal,
            sas_commit: [0xaa; 32],
            hint: [0; 16],
        };

        let listener = Hello {
            proto_min: 2,
            proto_max: 4,
            role: TransportRole::Listener,
            cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
            feature_bits: FEATURE_ZSTD,
            intent: HelloIntent::Normal,
            sas_commit: [0; 32],
            hint: [0; 16],
        };

        let params = negotiate(&dialer, &listener).unwrap();
        assert_eq!(params.version, 3);
        assert_eq!(params.cipher_suite, CipherSuite::Aes256Gcm);
        assert_eq!(params.common_features, FEATURE_ZSTD);
    }

    #[test]
    fn test_negotiate_fallback_to_chacha() {
        let dialer = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: CIPHER_CHACHA20_POLY1305, // No AES HW
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0; 32],
            hint: [0; 16],
        };

        let listener = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Listener,
            cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0; 32],
            hint: [0; 16],
        };

        let params = negotiate(&dialer, &listener).unwrap();
        assert_eq!(params.cipher_suite, CipherSuite::ChaCha20Poly1305);
    }

    #[test]
    fn test_negotiate_no_common_version() {
        let dialer = Hello {
            proto_min: 1,
            proto_max: 2,
            role: TransportRole::Dialer,
            cipher_caps: CIPHER_CHACHA20_POLY1305,
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0; 32],
            hint: [0; 16],
        };

        let listener = Hello {
            proto_min: 3,
            proto_max: 4,
            role: TransportRole::Listener,
            cipher_caps: CIPHER_CHACHA20_POLY1305,
            feature_bits: 0,
            intent: HelloIntent::Normal,
            sas_commit: [0; 32],
            hint: [0; 16],
        };

        assert!(matches!(
            negotiate(&dialer, &listener),
            Err(ProtoError::NoCommonVersion { .. })
        ));
    }
}
