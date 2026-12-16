// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Device identity, Peer IDs, safety codes, and key wrapping.
//!
//! Normative according to `docs/PLAN_V2.md` (§5.1, Appendix B.1).

use std::fmt;
use std::str::FromStr;

use data_encoding::BASE32_NOPAD;
use rand::RngExt;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use snow::resolvers::CryptoResolver;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::CryptoError;
use crate::kdf::CTX_SAFETY;

/// An X25519 static identity keypair.
pub struct IdentityKeyPair {
    /// Long-term static private key, zeroized on drop.
    pub static_sk: Zeroizing<[u8; 32]>,
    /// Long-term static public key.
    pub static_pub: [u8; 32],
}

impl IdentityKeyPair {
    /// Generates a fresh random identity keypair using the default crypto provider.
    pub fn generate() -> Result<Self, CryptoError> {
        let mut rng = snow::resolvers::DefaultResolver
            .resolve_rng()
            .ok_or_else(|| CryptoError::Other("RNG unavailable".into()))?;
        let mut dh = snow::resolvers::DefaultResolver
            .resolve_dh(&snow::params::DHChoice::Curve25519)
            .ok_or_else(|| CryptoError::Other("DH resolver unavailable".into()))?;
        dh.generate(&mut *rng);

        let mut sk = [0u8; 32];
        sk.copy_from_slice(dh.privkey());
        let mut pk = [0u8; 32];
        pk.copy_from_slice(dh.pubkey());

        Ok(Self {
            static_sk: Zeroizing::new(sk),
            static_pub: pk,
        })
    }

    /// Reconstructs an identity keypair from existing 32-byte private key bytes,
    /// deriving the corresponding public key deterministically.
    pub fn from_secret_bytes(sk_bytes: [u8; 32]) -> Result<Self, CryptoError> {
        let mut dh = snow::resolvers::DefaultResolver
            .resolve_dh(&snow::params::DHChoice::Curve25519)
            .ok_or_else(|| CryptoError::Other("DH resolver unavailable".into()))?;
        dh.set(&sk_bytes);

        let mut pk = [0u8; 32];
        pk.copy_from_slice(dh.pubkey());

        Ok(Self {
            static_sk: Zeroizing::new(sk_bytes),
            static_pub: pk,
        })
    }

    /// Returns the static public key.
    pub fn public_key(&self) -> &[u8; 32] {
        &self.static_pub
    }

    /// Returns the static private key.
    pub fn secret_key(&self) -> &Zeroizing<[u8; 32]> {
        &self.static_sk
    }

    /// Computes the 16-byte Peer ID derived from this identity's public key.
    pub fn peer_id(&self) -> PeerId {
        PeerId::from_public_key(&self.static_pub)
    }
}

/// A 16-byte peer identity identifier derived from `BLAKE3(static_pub)[..16]`.
///
/// Formatted as 26 uppercase Base32 characters (RFC 4648, unpadded).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PeerId(pub [u8; 16]);

impl PeerId {
    /// Derives a `PeerId` from an X25519 static public key.
    pub fn from_public_key(pub_key: &[u8; 32]) -> Self {
        let hash = blake3::hash(pub_key);
        let mut id = [0u8; 16];
        id.copy_from_slice(&hash.as_bytes()[..16]);
        Self(id)
    }

    /// Returns the underlying 16-byte array.
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Formats the Peer ID as a 26-character Base32 string (RFC 4648, unpadded).
    pub fn to_base32(&self) -> String {
        BASE32_NOPAD.encode(&self.0)
    }

    /// Parses a Peer ID from a 26-character Base32 string.
    pub fn from_base32(s: &str) -> Result<Self, CryptoError> {
        let decoded = BASE32_NOPAD.decode(s.trim().as_bytes())?;
        if decoded.len() != 16 {
            return Err(CryptoError::Other(format!(
                "Invalid PeerId length: expected 16 bytes, got {}",
                decoded.len()
            )));
        }
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&decoded);
        Ok(Self(bytes))
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_base32())
    }
}

impl fmt::Debug for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerId({})", self.to_base32())
    }
}

impl FromStr for PeerId {
    type Err = CryptoError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_base32(s)
    }
}

impl From<[u8; 16]> for PeerId {
    fn from(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for PeerId {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl Serialize for PeerId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if serializer.is_human_readable() {
            serializer.serialize_str(&self.to_base32())
        } else {
            serializer.serialize_bytes(&self.0)
        }
    }
}

impl<'de> Deserialize<'de> for PeerId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            let s = String::deserialize(deserializer)?;
            PeerId::from_str(&s).map_err(serde::de::Error::custom)
        } else {
            struct PeerIdVisitor;

            impl<'de> serde::de::Visitor<'de> for PeerIdVisitor {
                type Value = PeerId;

                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("a 16-byte slice or byte array")
                }

                fn visit_bytes<E>(self, v: &[u8]) -> Result<PeerId, E>
                where
                    E: serde::de::Error,
                {
                    if v.len() != 16 {
                        return Err(serde::de::Error::invalid_length(v.len(), &self));
                    }
                    let mut arr = [0u8; 16];
                    arr.copy_from_slice(v);
                    Ok(PeerId(arr))
                }

                fn visit_seq<A>(self, mut seq: A) -> Result<PeerId, A::Error>
                where
                    A: serde::de::SeqAccess<'de>,
                {
                    let mut arr = [0u8; 16];
                    for (i, item) in arr.iter_mut().enumerate() {
                        *item = seq
                            .next_element()?
                            .ok_or_else(|| serde::de::Error::invalid_length(i, &self))?;
                    }
                    Ok(PeerId(arr))
                }
            }

            deserializer.deserialize_bytes(PeerIdVisitor)
        }
    }
}

/// Computes the symmetric 24-character safety code for out-of-band verification between two public keys.
///
/// Both parties compute the identical string regardless of who is caller `pub_a` or `pub_b`.
/// Returns `XXXX-XXXX-XXXX-XXXX-XXXX-XXXX`.
pub fn safety_code(pub_a: &[u8; 32], pub_b: &[u8; 32]) -> String {
    let (min_pub, max_pub) = if pub_a <= pub_b {
        (pub_a, pub_b)
    } else {
        (pub_b, pub_a)
    };

    let mut concat = [0u8; 64];
    concat[..32].copy_from_slice(min_pub);
    concat[32..].copy_from_slice(max_pub);

    let derived = blake3::derive_key(CTX_SAFETY, &concat);
    let b32 = BASE32_NOPAD.encode(&derived[..15]);

    format!(
        "{}-{}-{}-{}-{}-{}",
        &b32[0..4],
        &b32[4..8],
        &b32[8..12],
        &b32[12..16],
        &b32[16..20],
        &b32[20..24]
    )
}

/// Trait for platform-specific hardware or software key wrapping of static secrets.
pub trait KeyWrap: Send + Sync {
    /// Wraps a 32-byte secret key into an encrypted, authenticated blob.
    fn wrap(&self, secret: &[u8; 32]) -> Result<Vec<u8>, CryptoError>;

    /// Unwraps an encrypted blob back into a zeroizing 32-byte secret key.
    fn unwrap(&self, blob: &[u8]) -> Result<Zeroizing<[u8; 32]>, CryptoError>;
}

/// In-memory software key-wrapping implementation for CLI, testing, and fallback.
///
/// Format: `[16B IV/nonce || 32B XOR ciphertext || 32B BLAKE3 keyed MAC tag]`.
pub struct InMemoryKeyWrap {
    wrapping_key: Zeroizing<[u8; 32]>,
}

impl InMemoryKeyWrap {
    /// Creates a key wrap instance from a specific 32-byte master key.
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            wrapping_key: Zeroizing::new(key),
        }
    }

    /// Creates a key wrap instance with a freshly generated random master key.
    pub fn random() -> Self {
        let mut key = [0u8; 32];
        rand::rng().fill(&mut key);
        Self {
            wrapping_key: Zeroizing::new(key),
        }
    }
}

impl KeyWrap for InMemoryKeyWrap {
    fn wrap(&self, secret: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let mut iv = [0u8; 16];
        rand::rng().fill(&mut iv);

        let mut kstream_hasher = blake3::Hasher::new_keyed(&self.wrapping_key);
        kstream_hasher.update(b"Peerbolt InMemoryKeyWrap Stream");
        kstream_hasher.update(&iv);
        let mut kstream = [0u8; 32];
        kstream_hasher.finalize_xof().fill(&mut kstream);

        let mut ct = [0u8; 32];
        for i in 0..32 {
            ct[i] = secret[i] ^ kstream[i];
        }

        let mut mac_hasher = blake3::Hasher::new_keyed(&self.wrapping_key);
        mac_hasher.update(b"Peerbolt InMemoryKeyWrap MAC");
        mac_hasher.update(&iv);
        mac_hasher.update(&ct);
        let tag = mac_hasher.finalize();

        let mut blob = Vec::with_capacity(16 + 32 + 32);
        blob.extend_from_slice(&iv);
        blob.extend_from_slice(&ct);
        blob.extend_from_slice(tag.as_bytes());
        Ok(blob)
    }

    fn unwrap(&self, blob: &[u8]) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
        if blob.len() != 16 + 32 + 32 {
            return Err(CryptoError::KeyWrap(format!(
                "Invalid blob length: expected 80 bytes, got {}",
                blob.len()
            )));
        }

        let iv = &blob[..16];
        let ct = &blob[16..48];
        let tag = &blob[48..80];

        let mut mac_hasher = blake3::Hasher::new_keyed(&self.wrapping_key);
        mac_hasher.update(b"Peerbolt InMemoryKeyWrap MAC");
        mac_hasher.update(iv);
        mac_hasher.update(ct);
        let expected_tag = mac_hasher.finalize();

        if expected_tag.as_bytes().ct_eq(tag).unwrap_u8() != 1 {
            return Err(CryptoError::KeyWrap("MAC tag verification failed".into()));
        }

        let mut kstream_hasher = blake3::Hasher::new_keyed(&self.wrapping_key);
        kstream_hasher.update(b"Peerbolt InMemoryKeyWrap Stream");
        kstream_hasher.update(iv);
        let mut kstream = [0u8; 32];
        kstream_hasher.finalize_xof().fill(&mut kstream);

        let mut pt = [0u8; 32];
        for i in 0..32 {
            pt[i] = ct[i] ^ kstream[i];
        }

        Ok(Zeroizing::new(pt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_identity_generate_and_peer_id() {
        let keypair = IdentityKeyPair::generate().unwrap();
        let peer_id = keypair.peer_id();
        let b32 = peer_id.to_base32();
        assert_eq!(b32.len(), 26);

        let parsed = PeerId::from_base32(&b32).unwrap();
        assert_eq!(peer_id, parsed);
    }

    #[test]
    fn test_identity_reconstruction() {
        let keypair1 = IdentityKeyPair::generate().unwrap();
        let keypair2 = IdentityKeyPair::from_secret_bytes(**keypair1.secret_key()).unwrap();
        assert_eq!(keypair1.public_key(), keypair2.public_key());
        assert_eq!(keypair1.peer_id(), keypair2.peer_id());
    }

    #[test]
    fn test_safety_code_symmetry() {
        let kp1 = IdentityKeyPair::generate().unwrap();
        let kp2 = IdentityKeyPair::generate().unwrap();

        let code1 = safety_code(kp1.public_key(), kp2.public_key());
        let code2 = safety_code(kp2.public_key(), kp1.public_key());

        assert_eq!(code1, code2);
        assert_eq!(code1.len(), 29); // 24 chars + 5 hyphens
    }

    #[test]
    fn test_key_wrap_roundtrip() {
        let wrapper = InMemoryKeyWrap::random();
        let secret = [0x5au8; 32];
        let wrapped = wrapper.wrap(&secret).unwrap();
        let unwrapped = wrapper.unwrap(&wrapped).unwrap();
        assert_eq!(*unwrapped, secret);

        // Tamper test
        let mut tampered = wrapped.clone();
        tampered[20] ^= 0x01;
        assert!(wrapper.unwrap(&tampered).is_err());
    }
}
