//! Key derivation functions (KDF), data-connection PSK derivation, and rotating discovery tokens.
//!
//! Normative according to `docs/PLAN_V2.md` (§4.3, §5.4, Appendix A, Appendix B.3).

use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Context constant for data connection PSK derivation.
pub const CTX_DATA_CONN_PSK: &str = "SecureShare 2026-10-20 data-conn-psk";

/// Context constant for short authentication string (SAS) derivation.
pub const CTX_SAS: &str = "SecureShare 2026-10-20 sas";

/// Context constant for dialer SAS commitment.
pub const CTX_SAS_COMMIT: &str = "SecureShare 2026-10-20 sas-commit";

/// Context constant for pairing secret derivation.
pub const CTX_PAIR: &str = "SecureShare 2026-10-20 pair";

/// Context constant for safety code derivation.
pub const CTX_SAFETY: &str = "SecureShare 2026-10-20 safety";

/// Derives a 32-byte pre-shared key (PSK) for a data connection or control rejoin.
///
/// # Arguments
/// * `h` - The 32-byte handshake hash from the primary control connection.
/// * `session_id` - The 16-byte random session ID chosen by the listener.
/// * `label` - Connection index (`1..=16` for data connections) or `0x8000_0000 + n` for the n-th control rejoin.
pub fn data_psk(h: &[u8], session_id: &[u8; 16], label: u32) -> Zeroizing<[u8; 32]> {
    let mut km = Vec::with_capacity(h.len() + 16 + 4);
    km.extend_from_slice(h);
    km.extend_from_slice(session_id);
    km.extend_from_slice(&label.to_be_bytes());
    let key = blake3::derive_key(CTX_DATA_CONN_PSK, &km);
    Zeroizing::new(key)
}

/// Derives a persistent 32-byte pairing secret from the completed handshake hash `h`.
pub fn derive_pair_secret(h: &[u8]) -> Zeroizing<[u8; 32]> {
    let key = blake3::derive_key(CTX_PAIR, h);
    Zeroizing::new(key)
}

/// Computes a 16-byte rotating discovery token for a paired peer at the given epoch.
///
/// As defined in §4.3: `trunc16(BLAKE3-keyed(pair_secret, epoch.to_be_bytes()))`.
pub fn discovery_token(pair_secret: &[u8; 32], epoch: u64) -> [u8; 16] {
    let hash = blake3::keyed_hash(pair_secret, &epoch.to_be_bytes());
    let mut token = [0u8; 16];
    token.copy_from_slice(&hash.as_bytes()[..16]);
    token
}

/// Checks whether `candidate_token` matches any token generated for epochs in `[current_epoch - 1, current_epoch + 1]`.
///
/// Executes comparisons in constant time to avoid timing side channels.
pub fn matches_discovery_token(
    pair_secret: &[u8; 32],
    current_epoch: u64,
    candidate_token: &[u8; 16],
) -> bool {
    let start_epoch = current_epoch.saturating_sub(1);
    let end_epoch = current_epoch.saturating_add(1);

    let mut matched = subtle::Choice::from(0);
    for epoch in start_epoch..=end_epoch {
        let expected = discovery_token(pair_secret, epoch);
        matched |= expected.ct_eq(candidate_token);
    }
    matched.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_psk_uniqueness() {
        let h = [1u8; 32];
        let session_id = [2u8; 16];
        let psk1 = data_psk(&h, &session_id, 1);
        let psk2 = data_psk(&h, &session_id, 2);
        let rejoin = data_psk(&h, &session_id, 0x8000_0001);

        assert_ne!(*psk1, *psk2);
        assert_ne!(*psk1, *rejoin);
    }

    #[test]
    fn test_discovery_token_rotation() {
        let pair_secret = [42u8; 32];
        let epoch = 100u64;

        let token_prev = discovery_token(&pair_secret, epoch - 1);
        let token_curr = discovery_token(&pair_secret, epoch);
        let token_next = discovery_token(&pair_secret, epoch + 1);
        let token_far = discovery_token(&pair_secret, epoch + 5);

        assert!(matches_discovery_token(&pair_secret, epoch, &token_curr));
        assert!(matches_discovery_token(&pair_secret, epoch, &token_prev));
        assert!(matches_discovery_token(&pair_secret, epoch, &token_next));
        assert!(!matches_discovery_token(&pair_secret, epoch, &token_far));
    }
}
