// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! BLAKE3 subtree chaining values (CV) and Merkle root folding.
//!
//! Normative according to `docs/PLAN_V2.md` (§6.10, Appendix B.5).

use blake3::hazmat::{self, HasherExt, Mode};
use blake3::{Hash, Hasher};

use crate::error::CryptoError;

/// Length of a standard transfer segment in bytes (8 MiB = 2^23 bytes = 8,192 chunks of 1 KiB).
pub const SEGMENT_LEN: u64 = 8 * 1024 * 1024;

/// Computes the non-root chaining value of a segment at the given index.
///
/// # Panics
/// Panics if `bytes` is empty (empty inputs cannot produce non-root chaining values in BLAKE3).
pub fn segment_cv(index: u64, bytes: &[u8]) -> [u8; 32] {
    try_segment_cv(index, bytes).expect("segment_cv: bytes must not be empty")
}

/// Fallible version of `segment_cv` that rejects empty bytes cleanly with `CryptoError::EmptySegment`.
pub fn try_segment_cv(index: u64, bytes: &[u8]) -> Result<[u8; 32], CryptoError> {
    if bytes.is_empty() {
        return Err(CryptoError::EmptySegment);
    }
    let mut h = Hasher::new();
    h.set_input_offset(index * SEGMENT_LEN);
    h.update(bytes);
    Ok(h.finalize_non_root())
}

/// Folds segment chaining values into the overall file BLAKE3 root hash.
///
/// Requires `cvs.len() >= 2`. The last segment is held back so that a power-of-two segment
/// count still produces the root at the correct top-level merge.
pub fn fold_root(cvs: &[[u8; 32]]) -> Result<Hash, CryptoError> {
    if cvs.len() < 2 {
        return Err(CryptoError::TooFewSegments(cvs.len()));
    }

    let mut stack: Vec<[u8; 32]> = Vec::new();
    for (i, cv) in cvs[..cvs.len() - 1].iter().enumerate() {
        let mut cur = *cv;
        let mut done = i as u64 + 1; // segments completed, including this one
        while done & 1 == 0 {
            let left = stack.pop().ok_or(CryptoError::InvalidCvStack)?;
            cur = hazmat::merge_subtrees_non_root(&left, &cur, Mode::Hash);
            done >>= 1;
        }
        stack.push(cur);
    }

    let mut cur = *cvs.last().unwrap();
    while let Some(left) = stack.pop() {
        if stack.is_empty() {
            return Ok(hazmat::merge_subtrees_root(&left, &cur, Mode::Hash));
        }
        cur = hazmat::merge_subtrees_non_root(&left, &cur, Mode::Hash);
    }

    Err(CryptoError::InvalidCvStack)
}

/// Computes or folds the 32-byte BLAKE3 file root according to the file size:
/// - `file_size == 0`: standard hash of empty slice `blake3::hash(b"")`.
/// - `file_size <= SEGMENT_LEN`: standard hash of `single_segment_bytes`.
/// - `file_size > SEGMENT_LEN`: folded root of the segment chaining values.
pub fn reference_or_folded_root(
    file_size: u64,
    single_segment_bytes: Option<&[u8]>,
    cvs: &[[u8; 32]],
) -> Result<[u8; 32], CryptoError> {
    if file_size == 0 {
        Ok(*blake3::hash(b"").as_bytes())
    } else if file_size <= SEGMENT_LEN {
        let bytes = single_segment_bytes.ok_or(CryptoError::MissingDataForSingleSegment)?;
        if bytes.len() as u64 != file_size {
            return Err(CryptoError::HashMismatch);
        }
        Ok(*blake3::hash(bytes).as_bytes())
    } else {
        let root = fold_root(cvs)?;
        Ok(*root.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_segment_rejected() {
        assert!(try_segment_cv(0, &[]).is_err());
    }

    #[test]
    fn test_zero_length_file_root() {
        let root = reference_or_folded_root(0, None, &[]).unwrap();
        assert_eq!(root, *blake3::hash(b"").as_bytes());
    }

    #[test]
    fn test_single_segment_root() {
        let data = b"Hello, Peerbolt!";
        let root = reference_or_folded_root(data.len() as u64, Some(data), &[]).unwrap();
        assert_eq!(root, *blake3::hash(data).as_bytes());
    }

    #[test]
    fn test_two_segments_fold_matches_blake3() {
        // Create 2 segments: segment 0 is exactly 8 MiB, segment 1 is 100 bytes
        let seg0_len = SEGMENT_LEN as usize;
        let seg1_len = 100usize;
        let mut full_buf = vec![0x42u8; seg0_len + seg1_len];
        full_buf[seg0_len..].fill(0x24);

        let cv0 = segment_cv(0, &full_buf[..seg0_len]);
        let cv1 = segment_cv(1, &full_buf[seg0_len..]);

        let folded = fold_root(&[cv0, cv1]).unwrap();
        let expected = blake3::hash(&full_buf);

        assert_eq!(folded, expected);
    }
}
