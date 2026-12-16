// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Ed25519 manifest signing and verification for `updates.json` (Phase 8 Step B1).
//!
//! Uses a strict domain-separation prefix (`peerbolt-updates-manifest-v1\n`) over the
//! exact UTF-8 `payload_json` bytes so cross-language JSON formatting differences can
//! never invalidate or forge a signature.

use data_encoding::{BASE64, HEXLOWER, HEXLOWER_PERMISSIVE};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

/// Domain-separation prefix prepended before signing or verifying `updates.json` payloads.
pub const MANIFEST_SIG_DOMAIN: &[u8] = b"peerbolt-updates-manifest-v1\n";

fn build_signing_input(payload_utf8: &[u8]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(MANIFEST_SIG_DOMAIN.len() + payload_utf8.len());
    msg.extend_from_slice(MANIFEST_SIG_DOMAIN);
    msg.extend_from_slice(payload_utf8);
    msg
}

/// Generates a fresh 32-byte cryptographically secure Ed25519 seed using the OS CSPRNG.
///
/// # Errors
/// Returns an error message if the OS random number generator fails.
pub fn generate_manifest_signing_seed() -> Result<[u8; 32], &'static str> {
    let rng = SystemRandom::new();
    let mut seed = [0u8; 32];
    rng.fill(&mut seed)
        .map_err(|_| "OS CSPRNG failed to generate Ed25519 seed")?;
    Ok(seed)
}

/// Derives the 32-byte raw Ed25519 public key from a 32-byte seed.
///
/// # Errors
/// Returns an error message if keypair construction fails.
pub fn manifest_public_key_from_seed(seed: &[u8; 32]) -> Result<[u8; 32], &'static str> {
    let kp = Ed25519KeyPair::from_seed_unchecked(seed)
        .map_err(|_| "failed to construct Ed25519 keypair from seed")?;
    let mut pk = [0u8; 32];
    pk.copy_from_slice(kp.public_key().as_ref());
    Ok(pk)
}

/// Signs `payload_utf8` with the domain-separated Ed25519 manifest keypair.
///
/// # Errors
/// Returns an error message if keypair construction fails.
pub fn sign_manifest_payload(
    seed: &[u8; 32],
    payload_utf8: &[u8],
) -> Result<[u8; 64], &'static str> {
    let kp = Ed25519KeyPair::from_seed_unchecked(seed)
        .map_err(|_| "failed to construct Ed25519 keypair from seed")?;
    let msg = build_signing_input(payload_utf8);
    let sig = kp.sign(&msg);
    let mut out = [0u8; 64];
    out.copy_from_slice(sig.as_ref());
    Ok(out)
}

/// Verifies a raw 64-byte Ed25519 signature against a 32-byte public key and UTF-8 payload.
#[must_use]
pub fn verify_manifest_signature(
    pubkey: &[u8; 32],
    payload_utf8: &[u8],
    signature: &[u8; 64],
) -> bool {
    let msg = build_signing_input(payload_utf8);
    let peer_key = UnparsedPublicKey::new(&ED25519, pubkey);
    peer_key.verify(&msg, signature).is_ok()
}

/// Verifies a hex-encoded 32-byte public key and base64-encoded 64-byte signature.
#[must_use]
pub fn verify_manifest_signature_encoded(
    pubkey_hex: &str,
    payload_utf8: &str,
    sig_b64: &str,
) -> bool {
    let pk_clean = pubkey_hex.trim();
    let sig_clean = sig_b64.trim();
    if pk_clean.len() != 64 || sig_clean.is_empty() || payload_utf8.is_empty() {
        return false;
    }
    let Ok(pk_vec) = HEXLOWER_PERMISSIVE.decode(pk_clean.as_bytes()) else {
        return false;
    };
    let Ok(sig_vec) = BASE64.decode(sig_clean.as_bytes()) else {
        return false;
    };
    if pk_vec.len() != 32 || sig_vec.len() != 64 {
        return false;
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(&pk_vec);
    let mut sig = [0u8; 64];
    sig.copy_from_slice(&sig_vec);
    verify_manifest_signature(&pk, payload_utf8.as_bytes(), &sig)
}

/// Encodes a 32-byte seed or public key as lowercase hex.
#[must_use]
pub fn encode_key_hex(bytes: &[u8; 32]) -> String {
    HEXLOWER.encode(bytes)
}

/// Decodes a 64-char hex string into a 32-byte seed or key.
///
/// # Errors
/// Returns an error message if hex decoding fails or the length is not 32 bytes.
pub fn decode_key_hex(hex: &str) -> Result<[u8; 32], &'static str> {
    let raw = HEXLOWER_PERMISSIVE
        .decode(hex.trim().as_bytes())
        .map_err(|_| "invalid hex key")?;
    if raw.len() != 32 {
        return Err("expected 32-byte hex key");
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw);
    Ok(out)
}

/// Encodes a 64-byte Ed25519 signature as standard base64.
#[must_use]
pub fn encode_signature_b64(sig: &[u8; 64]) -> String {
    BASE64.encode(sig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_manifest_ed25519_sign_verify_and_tamper_rejection() {
        let seed = generate_manifest_signing_seed().expect("generate seed");
        let pubkey = manifest_public_key_from_seed(&seed).expect("derive pubkey");
        let payload = r#"{"latest_version":"1.0.0","canonical_site_url":"https://peerbolt.org"}"#;
        let sig = sign_manifest_payload(&seed, payload.as_bytes()).expect("sign");

        assert!(verify_manifest_signature(&pubkey, payload.as_bytes(), &sig));

        let pk_hex = encode_key_hex(&pubkey);
        let sig_b64 = encode_signature_b64(&sig);
        assert!(verify_manifest_signature_encoded(
            &pk_hex, payload, &sig_b64
        ));

        // Tampered payload must fail
        let tampered = r#"{"latest_version":"9.9.9","canonical_site_url":"https://evil.example"}"#;
        assert!(!verify_manifest_signature_encoded(
            &pk_hex, tampered, &sig_b64
        ));

        // Wrong public key must fail
        let other_seed = generate_manifest_signing_seed().expect("other seed");
        let other_pk = manifest_public_key_from_seed(&other_seed).expect("other pk");
        assert!(!verify_manifest_signature_encoded(
            &encode_key_hex(&other_pk),
            payload,
            &sig_b64
        ));

        // Invalid encodings must fail cleanly
        assert!(!verify_manifest_signature_encoded(
            "deadbeef", payload, &sig_b64
        ));
        assert!(!verify_manifest_signature_encoded(&pk_hex, "", &sig_b64));
        assert!(!verify_manifest_signature_encoded(
            &pk_hex,
            payload,
            "not-base64!!!"
        ));
    }
}
