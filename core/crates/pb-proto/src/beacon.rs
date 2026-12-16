// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! UDP discovery beacon codec.
//!
//! Defined in `docs/PLAN_V2.md` (§4.3).
//! Beacons are fixed 128-byte unauthenticated hint packets broadcast over UDP.

use serde::{Deserialize, Serialize};

use crate::error::ProtoError;
use crate::limits::{BEACON_MAGIC, MAX_BEACON_LEN, MAX_BEACON_NAME_LEN};

/// Discovery beacon flags bitmask (§4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BeaconFlags(pub u8);

impl BeaconFlags {
    /// Peer is actively listening for incoming connections.
    pub const LISTENING: u8 = 1 << 0;
    /// Peer is currently busy in an active transfer session.
    pub const BUSY: u8 = 1 << 1;
    /// Peer is operating in contacts-only mode (name omitted).
    pub const CONTACTS_ONLY: u8 = 1 << 2;
    /// Known flags bitmask.
    pub const KNOWN_MASK: u8 = Self::LISTENING | Self::BUSY | Self::CONTACTS_ONLY;

    /// Creates an empty set of beacon flags.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Creates flags from raw bits, rejecting unknown reserved bits.
    pub fn from_bits(bits: u8) -> Result<Self, ProtoError> {
        if bits & !Self::KNOWN_MASK != 0 {
            Err(ProtoError::ReservedBeaconFlags(bits))
        } else {
            Ok(Self(bits))
        }
    }

    /// Raw bitmask value.
    pub const fn bits(&self) -> u8 {
        self.0
    }

    /// Whether the listening flag is set.
    pub const fn is_listening(&self) -> bool {
        (self.0 & Self::LISTENING) != 0
    }

    /// Whether the busy flag is set.
    pub const fn is_busy(&self) -> bool {
        (self.0 & Self::BUSY) != 0
    }

    /// Whether the contacts-only flag is set.
    pub const fn is_contacts_only(&self) -> bool {
        (self.0 & Self::CONTACTS_ONLY) != 0
    }
}

/// UDP discovery beacon packet (§4.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beacon {
    /// Beacon schema version (typically 1).
    pub version: u8,
    /// Beacon status flags.
    pub flags: BeaconFlags,
    /// Listener TCP port.
    pub tcp_port: u16,
    /// Ephemeral discovery token (16 bytes).
    pub token: [u8; 16],
    /// Discovery epoch counter (10-minute intervals).
    pub epoch: u64,
    /// Peer display name (UTF-8, up to 48 bytes; empty in Contacts mode).
    pub display_name: String,
}

impl Beacon {
    /// Encodes the beacon into a fixed 128-byte array.
    pub fn encode(&self) -> Result<[u8; MAX_BEACON_LEN], ProtoError> {
        let name_bytes = self.display_name.as_bytes();
        if name_bytes.len() > MAX_BEACON_NAME_LEN {
            return Err(ProtoError::BeaconNameTooLong(name_bytes.len()));
        }
        if self.flags.is_contacts_only() && !name_bytes.is_empty() {
            return Err(ProtoError::BeaconContactsWithName);
        }

        let mut buf = [0u8; MAX_BEACON_LEN];
        buf[0..4].copy_from_slice(&BEACON_MAGIC);
        buf[4] = self.version;
        buf[5] = self.flags.bits();
        buf[6..8].copy_from_slice(&self.tcp_port.to_be_bytes());
        buf[8..24].copy_from_slice(&self.token);
        buf[24..32].copy_from_slice(&self.epoch.to_be_bytes());
        buf[32] = name_bytes.len() as u8;
        buf[33..33 + name_bytes.len()].copy_from_slice(name_bytes);
        // Trailing bytes (33 + name_bytes.len()..128) are zero-padded.
        Ok(buf)
    }

    /// Decodes a beacon from a 128-byte array.
    pub fn decode(buf: &[u8; MAX_BEACON_LEN]) -> Result<Self, ProtoError> {
        let magic: [u8; 4] = buf[0..4].try_into().unwrap();
        if magic != BEACON_MAGIC {
            return Err(ProtoError::InvalidMagic {
                expected: BEACON_MAGIC,
                found: magic,
            });
        }

        let version = buf[4];
        let flags = BeaconFlags::from_bits(buf[5])?;
        let tcp_port = u16::from_be_bytes(buf[6..8].try_into().unwrap());

        let mut token = [0u8; 16];
        token.copy_from_slice(&buf[8..24]);

        let epoch = u64::from_be_bytes(buf[24..32].try_into().unwrap());
        let name_len = buf[32] as usize;
        if name_len > MAX_BEACON_NAME_LEN {
            return Err(ProtoError::BeaconNameTooLong(name_len));
        }

        if flags.is_contacts_only() && name_len != 0 {
            return Err(ProtoError::BeaconContactsWithName);
        }

        let name_slice = &buf[33..33 + name_len];
        let display_name = std::str::from_utf8(name_slice)
            .map_err(|e| ProtoError::InvalidUtf8(e.to_string()))?
            .to_string();

        // Enforce zero padding for remaining bytes.
        for (i, &b) in buf[33 + name_len..MAX_BEACON_LEN].iter().enumerate() {
            if b != 0 {
                return Err(ProtoError::BeaconNonZeroPadding(33 + name_len + i));
            }
        }

        Ok(Self {
            version,
            flags,
            tcp_port,
            token,
            epoch,
            display_name,
        })
    }

    /// Decodes a beacon from a byte slice, enforcing exact 128-byte length.
    pub fn decode_slice(slice: &[u8]) -> Result<Self, ProtoError> {
        if slice.len() != MAX_BEACON_LEN {
            return Err(ProtoError::BeaconInvalidLength(slice.len()));
        }
        let buf: &[u8; MAX_BEACON_LEN] = slice.try_into().unwrap();
        Self::decode(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_beacon_roundtrip() {
        let beacon = Beacon {
            version: 1,
            flags: BeaconFlags::from_bits(BeaconFlags::LISTENING | BeaconFlags::BUSY).unwrap(),
            tcp_port: 41330,
            token: [0x55; 16],
            epoch: 123456789,
            display_name: "Alice's Phone".to_string(),
        };

        let encoded = beacon.encode().unwrap();
        assert_eq!(encoded.len(), 128);
        assert_eq!(&encoded[0..4], b"PBB1");

        let decoded = Beacon::decode(&encoded).unwrap();
        assert_eq!(decoded, beacon);
    }

    #[test]
    fn test_beacon_contacts_only() {
        let beacon = Beacon {
            version: 1,
            flags: BeaconFlags::from_bits(BeaconFlags::LISTENING | BeaconFlags::CONTACTS_ONLY)
                .unwrap(),
            tcp_port: 41330,
            token: [0x55; 16],
            epoch: 123456789,
            display_name: String::new(),
        };

        let encoded = beacon.encode().unwrap();
        let decoded = Beacon::decode(&encoded).unwrap();
        assert_eq!(decoded, beacon);

        // Contacts only with non-empty name must fail
        let invalid_beacon = Beacon {
            display_name: "Should fail".to_string(),
            ..beacon
        };
        assert_eq!(
            invalid_beacon.encode(),
            Err(ProtoError::BeaconContactsWithName)
        );
    }

    #[test]
    fn test_beacon_reserved_flags() {
        let mut encoded = Beacon {
            version: 1,
            flags: BeaconFlags::empty(),
            tcp_port: 41330,
            token: [0; 16],
            epoch: 0,
            display_name: String::new(),
        }
        .encode()
        .unwrap();

        // Set bit 3 (reserved)
        encoded[5] = 1 << 3;
        assert_eq!(
            Beacon::decode(&encoded),
            Err(ProtoError::ReservedBeaconFlags(1 << 3))
        );
    }

    #[test]
    fn test_beacon_nonzero_padding() {
        let mut encoded = Beacon {
            version: 1,
            flags: BeaconFlags::empty(),
            tcp_port: 41330,
            token: [0; 16],
            epoch: 0,
            display_name: "Test".to_string(),
        }
        .encode()
        .unwrap();

        // Tamper with padding
        encoded[100] = 0xff;
        assert_eq!(
            Beacon::decode(&encoded),
            Err(ProtoError::BeaconNonZeroPadding(100))
        );
    }
}
