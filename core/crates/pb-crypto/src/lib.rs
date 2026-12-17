// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-crypto` — Cryptographic identity, Noise handshakes, SAS, and key derivation for Peerbolt.
//!
//! Normative implementation of `docs/PROTOCOL.md` (§4.3, §4.8, §5.1–§5.8, §6.2, §6.10,
//! Appendix A, Appendix B.1, B.3, B.4, B.5).
//!
//! - Enforces Zero-I/O: no `tokio`, no networking, no filesystem operations.
//! - Noise `XX` and `NNpsk0` handshakes with prologue binding.
//! - Commit-before-reveal SAS (numeric and 4-word mnemonic).
//! - BLAKE3 subtree chaining values and Merkle root folding.
//! - QR pairing URI and single-use nonce registry.
//! - Key wrapping and authenticated trust store.

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod error;
pub mod hash;
pub mod identity;
pub mod kdf;
pub mod manifest_sig;
pub mod noise;
pub mod qr;
pub mod sas;
pub mod trust;
pub mod wordlist;

// Public re-exports for cross-crate usage
pub use error::CryptoError;
pub use hash::{fold_root, reference_or_folded_root, segment_cv, try_segment_cv, SEGMENT_LEN};
pub use identity::{safety_code, IdentityKeyPair, InMemoryKeyWrap, KeyWrap, PeerId};
pub use kdf::{
    current_discovery_epoch, data_psk, derive_pair_secret, discovery_token,
    matches_discovery_token, matches_trusted_discovery_token, trusted_discovery_token,
    CTX_DATA_CONN_PSK, CTX_PAIR, CTX_SAFETY, CTX_SAS, CTX_SAS_COMMIT,
};
pub use manifest_sig::{
    decode_key_hex, encode_key_hex, encode_signature_b64, generate_manifest_signing_seed,
    manifest_public_key_from_seed, sign_manifest_payload, verify_manifest_signature,
    verify_manifest_signature_encoded, MANIFEST_SIG_DOMAIN,
};
pub use noise::{
    active_crypto_backend_info, control_prologue, data_prologue, has_hw_aes, local_cipher_caps,
    noise_pattern_name, ControlDialerHandshake, ControlHandshakeOutcome, ControlListenerHandshake,
    CryptoBackendInfo, DataDialerHandshake, DataListenerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload, JoinAckPayload, JoinPayload, RecordSession, MAX_HANDSHAKE_MSG_LEN,
};
pub use qr::{QrNonceRegistry, QrPairingPayload, WifiSecurity};
pub use sas::{derive_sas, sas_commit, verify_sas_commit, SasCode};
pub use trust::{
    AutoAcceptPolicy, PeerRecord, PeerVerificationResult, TrustLevel, TrustStore,
    DEFAULT_AUTO_ACCEPT_CAP, NORMATIVE_DENIED_EXTENSIONS, TRUST_STORE_HEADER_LEN,
    TRUST_STORE_MAGIC, TRUST_STORE_VERSION,
};
