// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! QR pairing payload formatting, parsing, key pinning, and single-use nonce registry.
//!
//! Normative according to `docs/PLAN_V2.md` (§4.8, §5.5).

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use data_encoding::BASE64URL_NOPAD;
use subtle::ConstantTimeEq;

use crate::error::CryptoError;

/// Wi-Fi Direct or hotspot security mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiSecurity {
    /// WPA2-Personal (Pre-Shared Key).
    Wpa2,
    /// WPA3-Personal (Simultaneous Authentication of Equals).
    Sae,
}

impl WifiSecurity {
    /// Returns the canonical string representation for the QR URI.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Wpa2 => "wpa2",
            Self::Sae => "sae",
        }
    }
}

impl fmt::Display for WifiSecurity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for WifiSecurity {
    type Err = CryptoError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "wpa2" => Ok(Self::Wpa2),
            "sae" | "wpa3" => Ok(Self::Sae),
            other => Err(CryptoError::Qr(format!("Unknown security mode: {other}"))),
        }
    }
}

/// Structured QR pairing payload representing `peerbolt://j?...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrPairingPayload {
    /// Payload schema version (always 1).
    pub version: u32,
    /// Wireless network SSID.
    pub ssid: String,
    /// Wireless passphrase.
    pub psk: String,
    /// Security type (`wpa2` or `sae`).
    pub sec: WifiSecurity,
    /// Host IPv4 or IPv6 address.
    pub ip: String,
    /// Host listener TCP port.
    pub port: u16,
    /// 32-byte BLAKE3 hash of host's static public key.
    pub host_pub_hash: [u8; 32],
    /// 16-byte single-use pairing nonce.
    pub pair_nonce: [u8; 16],
    /// Expiration timestamp in seconds since Unix epoch.
    pub exp: u64,
}

impl QrPairingPayload {
    /// Serializes this payload into an `peerbolt://j?...` URI string.
    pub fn to_uri(&self) -> String {
        let k_str = BASE64URL_NOPAD.encode(&self.host_pub_hash);
        let n_str = BASE64URL_NOPAD.encode(&self.pair_nonce);

        format!(
            "peerbolt://j?v={}&ssid={}&psk={}&sec={}&ip={}&p={}&k={}&n={}&exp={}",
            self.version,
            percent_encode(&self.ssid),
            percent_encode(&self.psk),
            self.sec.as_str(),
            percent_encode(&self.ip),
            self.port,
            k_str,
            n_str,
            self.exp,
        )
    }

    /// Parses an `peerbolt://j?...` URI string into a `QrPairingPayload`.
    pub fn parse_uri(uri: &str) -> Result<Self, CryptoError> {
        let uri = uri.trim();
        let prefix = "peerbolt://j?";
        if !uri.starts_with(prefix) {
            return Err(CryptoError::Qr(
                "URI does not start with peerbolt://j?".into(),
            ));
        }

        let query = &uri[prefix.len()..];
        let mut version = None;
        let mut ssid = None;
        let mut psk = None;
        let mut sec = None;
        let mut ip = None;
        let mut port = None;
        let mut host_pub_hash = None;
        let mut pair_nonce = None;
        let mut exp = None;

        for part in query.split('&') {
            if part.is_empty() {
                continue;
            }
            let (key, val) = part.split_once('=').ok_or_else(|| {
                CryptoError::Qr(format!("Missing '=' in query parameter: {part}"))
            })?;

            match key {
                "v" => {
                    let v: u32 = val
                        .parse()
                        .map_err(|e| CryptoError::Qr(format!("Invalid version: {e}")))?;
                    if v != 1 {
                        return Err(CryptoError::Qr(format!("Unsupported QR version: {v}")));
                    }
                    version = Some(v);
                }
                "ssid" => {
                    ssid = Some(percent_decode(val)?);
                }
                "psk" => {
                    psk = Some(percent_decode(val)?);
                }
                "sec" => {
                    sec = Some(WifiSecurity::from_str(val)?);
                }
                "ip" => {
                    ip = Some(percent_decode(val)?);
                }
                "p" => {
                    let p: u16 = val
                        .parse()
                        .map_err(|e| CryptoError::Qr(format!("Invalid port: {e}")))?;
                    port = Some(p);
                }
                "k" => {
                    let decoded = BASE64URL_NOPAD
                        .decode(val.as_bytes())
                        .map_err(|e| CryptoError::Qr(format!("Invalid base64url in k: {e}")))?;
                    if decoded.len() != 32 {
                        return Err(CryptoError::Qr(format!(
                            "Invalid host key hash length: expected 32, got {}",
                            decoded.len()
                        )));
                    }
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(&decoded);
                    host_pub_hash = Some(arr);
                }
                "n" => {
                    let decoded = BASE64URL_NOPAD
                        .decode(val.as_bytes())
                        .map_err(|e| CryptoError::Qr(format!("Invalid base64url in n: {e}")))?;
                    if decoded.len() != 16 {
                        return Err(CryptoError::Qr(format!(
                            "Invalid nonce length: expected 16, got {}",
                            decoded.len()
                        )));
                    }
                    let mut arr = [0u8; 16];
                    arr.copy_from_slice(&decoded);
                    pair_nonce = Some(arr);
                }
                "exp" => {
                    let e: u64 = val
                        .parse()
                        .map_err(|err| CryptoError::Qr(format!("Invalid exp: {err}")))?;
                    exp = Some(e);
                }
                _ => {} // Ignore unknown parameters forward-compatibly
            }
        }

        Ok(Self {
            version: version.ok_or_else(|| CryptoError::Qr("Missing version parameter".into()))?,
            ssid: ssid.ok_or_else(|| CryptoError::Qr("Missing ssid parameter".into()))?,
            psk: psk.ok_or_else(|| CryptoError::Qr("Missing psk parameter".into()))?,
            sec: sec.ok_or_else(|| CryptoError::Qr("Missing sec parameter".into()))?,
            ip: ip.ok_or_else(|| CryptoError::Qr("Missing ip parameter".into()))?,
            port: port.ok_or_else(|| CryptoError::Qr("Missing port parameter".into()))?,
            host_pub_hash: host_pub_hash
                .ok_or_else(|| CryptoError::Qr("Missing host key hash parameter".into()))?,
            pair_nonce: pair_nonce
                .ok_or_else(|| CryptoError::Qr("Missing pair nonce parameter".into()))?,
            exp: exp.ok_or_else(|| CryptoError::Qr("Missing exp parameter".into()))?,
        })
    }

    /// Verifies in constant time that the responder's static public key hashes to `self.host_pub_hash`.
    pub fn verify_responder_key(&self, responder_static_pub: &[u8; 32]) -> bool {
        let actual_hash = blake3::hash(responder_static_pub);
        actual_hash.as_bytes().ct_eq(&self.host_pub_hash).into()
    }
}

impl fmt::Display for QrPairingPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_uri())
    }
}

impl FromStr for QrPairingPayload {
    type Err = CryptoError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_uri(s)
    }
}

/// Tracks single-use QR pairing nonces and enforces expiry.
#[derive(Default)]
pub struct QrNonceRegistry {
    nonces: HashMap<[u8; 16], u64>,
}

impl QrNonceRegistry {
    /// Creates an empty nonce registry.
    pub fn new() -> Self {
        Self {
            nonces: HashMap::new(),
        }
    }

    /// Registers a single-use pairing nonce with its expiration timestamp.
    pub fn register(&mut self, nonce: [u8; 16], exp_unix_secs: u64) {
        self.nonces.insert(nonce, exp_unix_secs);
    }

    /// Verifies candidate nonce in constant time, consumes it on success, and rejects replayed or expired nonces.
    pub fn verify_and_consume(
        &mut self,
        candidate_nonce: &[u8; 16],
        current_unix_secs: u64,
    ) -> Result<(), CryptoError> {
        let mut matched_key = None;
        let mut matched_exp = 0;

        for (stored_nonce, &exp) in &self.nonces {
            if bool::from(stored_nonce.ct_eq(candidate_nonce)) {
                matched_key = Some(*stored_nonce);
                matched_exp = exp;
                break;
            }
        }

        if let Some(key) = matched_key {
            self.nonces.remove(&key);
            if current_unix_secs > matched_exp {
                return Err(CryptoError::QrExpired);
            }
            Ok(())
        } else {
            Err(CryptoError::QrNonceInvalidOrReplayed)
        }
    }

    /// Prunes all expired nonces from the registry.
    pub fn prune_expired(&mut self, current_unix_secs: u64) {
        self.nonces.retain(|_, &mut exp| exp >= current_unix_secs);
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_decode(s: &str) -> Result<String, CryptoError> {
    let mut bytes = Vec::with_capacity(s.len());
    let mut chars = s.bytes();
    while let Some(b) = chars.next() {
        if b == b'%' {
            let h1 = chars
                .next()
                .ok_or_else(|| CryptoError::Qr("Incomplete percent-encoding".into()))?;
            let h2 = chars
                .next()
                .ok_or_else(|| CryptoError::Qr("Incomplete percent-encoding".into()))?;
            let hex_slice = [h1, h2];
            let hex_str = std::str::from_utf8(&hex_slice)
                .map_err(|_| CryptoError::Qr("Invalid UTF-8 in percent escape".into()))?;
            let byte = u8::from_str_radix(hex_str, 16)
                .map_err(|_| CryptoError::Qr("Invalid hex in percent escape".into()))?;
            bytes.push(byte);
        } else if b == b'+' {
            bytes.push(b' ');
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).map_err(|e| CryptoError::Qr(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_qr_uri_roundtrip() {
        let payload = QrPairingPayload {
            version: 1,
            ssid: "Peerbolt-Direct-42".into(),
            psk: "super secret passphrase & symbols!".into(),
            sec: WifiSecurity::Wpa2,
            ip: "192.168.49.1".into(),
            port: 41330,
            host_pub_hash: [0xaa; 32],
            pair_nonce: [0xbb; 16],
            exp: 1761000000,
        };

        let uri = payload.to_uri();
        let parsed = QrPairingPayload::parse_uri(&uri).unwrap();
        assert_eq!(payload, parsed);
    }

    #[test]
    fn test_qr_verify_responder_key() {
        let static_pub = [0x55u8; 32];
        let hash = blake3::hash(&static_pub);
        let mut host_pub_hash = [0u8; 32];
        host_pub_hash.copy_from_slice(hash.as_bytes());

        let payload = QrPairingPayload {
            version: 1,
            ssid: "Test".into(),
            psk: "pass".into(),
            sec: WifiSecurity::Sae,
            ip: "10.0.0.1".into(),
            port: 41330,
            host_pub_hash,
            pair_nonce: [0u8; 16],
            exp: 2000000000,
        };

        assert!(payload.verify_responder_key(&static_pub));

        let mut wrong_pub = static_pub;
        wrong_pub[0] ^= 0x01;
        assert!(!payload.verify_responder_key(&wrong_pub));
    }

    #[test]
    fn test_qr_nonce_registry_consumption_and_replay() {
        let mut registry = QrNonceRegistry::new();
        let nonce = [0x77u8; 16];
        let exp = 1000;

        registry.register(nonce, exp);

        // Valid consumption
        assert!(registry.verify_and_consume(&nonce, 500).is_ok());

        // Replay attempt fails
        assert!(registry.verify_and_consume(&nonce, 500).is_err());
    }

    #[test]
    fn test_qr_nonce_registry_expiry() {
        let mut registry = QrNonceRegistry::new();
        let nonce = [0x88u8; 16];
        let exp = 1000;

        registry.register(nonce, exp);

        // Expired attempt fails and consumes/removes
        assert!(matches!(
            registry.verify_and_consume(&nonce, 1001),
            Err(CryptoError::QrExpired)
        ));
        assert!(registry.verify_and_consume(&nonce, 500).is_err());
    }
}
