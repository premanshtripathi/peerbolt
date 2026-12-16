// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Commit-before-reveal Short Authentication String (SAS).
//!
//! Normative according to `docs/PLAN_V2.md` (§5.5, Appendix B.4).

use subtle::ConstantTimeEq;

use crate::kdf::{CTX_SAS, CTX_SAS_COMMIT};
use crate::wordlist::BIP39_WORDLIST;

/// Computes the dialer's SAS commitment hash for its static public key and nonce.
///
/// Sent in the initial 64-byte `Hello` packet before any Noise handshake exchange.
pub fn sas_commit(s_i_pub: &[u8; 32], nonce_i: &[u8; 16]) -> [u8; 32] {
    let mut h = blake3::Hasher::new_derive_key(CTX_SAS_COMMIT);
    h.update(s_i_pub);
    h.update(nonce_i);
    *h.finalize().as_bytes()
}

/// Verifies that a revealed static public key and initiator nonce match the previously committed hash.
///
/// Executes in constant time to prevent timing attacks.
pub fn verify_sas_commit(
    expected_commit: &[u8; 32],
    s_i_pub: &[u8; 32],
    nonce_i: &[u8; 16],
) -> bool {
    let actual = sas_commit(s_i_pub, nonce_i);
    actual.ct_eq(expected_commit).into()
}

/// The derived SAS codes: both numeric 6-digit PIN and 4-word mnemonic code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SasCode {
    /// 6-digit numeric comparison code (000000..=999999).
    pub digits: u32,
    /// Four 11-bit indices into the standard 2,048-word BIP-39 wordlist.
    pub word_indices: [u16; 4],
}

impl SasCode {
    /// Formats the numeric code as a 6-digit zero-padded string (`{:06}`).
    pub fn digits_str(&self) -> String {
        format!("{:06}", self.digits)
    }

    /// Returns the four words corresponding to the word indices.
    pub fn words(&self) -> [&'static str; 4] {
        [
            BIP39_WORDLIST[self.word_indices[0] as usize],
            BIP39_WORDLIST[self.word_indices[1] as usize],
            BIP39_WORDLIST[self.word_indices[2] as usize],
            BIP39_WORDLIST[self.word_indices[3] as usize],
        ]
    }

    /// Formats the high-assurance 4-word code as a hyphenated string (`word1-word2-word3-word4`).
    pub fn words_str(&self) -> String {
        let w = self.words();
        format!("{}-{}-{}-{}", w[0], w[1], w[2], w[3])
    }
}

/// Derives the SAS codes from the finalized Noise handshake hash and the two random nonces.
///
/// Both parties compute the identical `SasCode`.
pub fn derive_sas(handshake_hash: &[u8], nonce_i: &[u8; 16], nonce_r: &[u8; 16]) -> SasCode {
    let mut d = blake3::Hasher::new_derive_key(CTX_SAS);
    d.update(handshake_hash);
    d.update(nonce_i);
    d.update(nonce_r);
    let out = d.finalize();
    let out_bytes = out.as_bytes();

    let v = u64::from_be_bytes(out_bytes[..8].try_into().unwrap());
    let digits = (v % 1_000_000) as u32;

    // First 44 bits split into four 11-bit indices (0..2048):
    // Bits 63..53 (11 bits)
    let w0 = ((v >> 53) & 0x7FF) as u16;
    // Bits 52..42 (11 bits)
    let w1 = ((v >> 42) & 0x7FF) as u16;
    // Bits 41..31 (11 bits)
    let w2 = ((v >> 31) & 0x7FF) as u16;
    // Bits 30..20 (11 bits)
    let w3 = ((v >> 20) & 0x7FF) as u16;

    SasCode {
        digits,
        word_indices: [w0, w1, w2, w3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sas_commit_and_verify() {
        let s_i_pub = [0x11u8; 32];
        let nonce_i = [0x22u8; 16];
        let commit = sas_commit(&s_i_pub, &nonce_i);

        assert!(verify_sas_commit(&commit, &s_i_pub, &nonce_i));

        // Wrong nonce
        let mut wrong_nonce = nonce_i;
        wrong_nonce[0] ^= 0x01;
        assert!(!verify_sas_commit(&commit, &s_i_pub, &wrong_nonce));

        // Wrong public key
        let mut wrong_pub = s_i_pub;
        wrong_pub[0] ^= 0x01;
        assert!(!verify_sas_commit(&commit, &wrong_pub, &nonce_i));
    }

    #[test]
    fn test_derive_sas_consistency() {
        let h = [0x33u8; 32];
        let nonce_i = [0x44u8; 16];
        let nonce_r = [0x55u8; 16];

        let sas1 = derive_sas(&h, &nonce_i, &nonce_r);
        let sas2 = derive_sas(&h, &nonce_i, &nonce_r);

        assert_eq!(sas1, sas2);
        assert!(sas1.digits < 1_000_000);
        assert_eq!(sas1.digits_str().len(), 6);

        for &idx in &sas1.word_indices {
            assert!(idx < 2048);
        }

        let words_str = sas1.words_str();
        let parts: Vec<&str> = words_str.split('-').collect();
        assert_eq!(parts.len(), 4);
    }
}
