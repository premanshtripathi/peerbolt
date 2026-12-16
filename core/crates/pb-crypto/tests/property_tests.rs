// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Property-based testing for BLAKE3 subtree chaining values and Merkle root folding.

use pb_crypto::hash::{fold_root, reference_or_folded_root, segment_cv, SEGMENT_LEN};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn prop_blake3_out_of_order_segment_cv_fold_matches_whole_buffer(
        num_full_segments in 1usize..=5, // 2 to 6 total segments
        final_segment_len in 1usize..=(SEGMENT_LEN as usize),
        seed in any::<u64>(),
    ) {
        let total_segments = num_full_segments + 1;
        let seg_len = SEGMENT_LEN as usize;
        let total_bytes = num_full_segments * seg_len + final_segment_len;

        // Generate deterministic multi-megabyte buffer
        let mut buffer = vec![0u8; total_bytes];
        let mut val = seed;
        for chunk in buffer.chunks_mut(8) {
            val = val.wrapping_mul(6364136223846793005).wrapping_add(1);
            let bytes = val.to_le_bytes();
            let len = chunk.len().min(8);
            chunk[..len].copy_from_slice(&bytes[..len]);
        }

        // Compute whole buffer reference hash
        let expected_root = blake3::hash(&buffer);

        // Compute segment CVs OUT OF ORDER (in reverse segment order)
        let mut cvs = vec![[0u8; 32]; total_segments];
        for i in (0..total_segments).rev() {
            let start = i * seg_len;
            let end = (start + seg_len).min(total_bytes);
            let slice = &buffer[start..end];
            assert!(!slice.is_empty());
            cvs[i] = segment_cv(i as u64, slice);
        }

        // Fold the chaining values into the Merkle root
        let folded = fold_root(&cvs).expect("fold_root failed");
        prop_assert_eq!(*folded.as_bytes(), *expected_root.as_bytes());

        // Also test high-level reference_or_folded_root
        let ref_root = reference_or_folded_root(total_bytes as u64, None, &cvs)
            .expect("reference_or_folded_root failed");
        prop_assert_eq!(ref_root, *expected_root.as_bytes());
    }
}

#[test]
fn test_exact_power_of_two_and_non_power_of_two_segment_counts() {
    let seg_len = SEGMENT_LEN as usize;

    // Test segment counts from 2 up to 10
    for total_segments in 2..=10 {
        let final_len = if total_segments % 2 == 0 {
            seg_len
        } else {
            1024
        };
        let total_bytes = (total_segments - 1) * seg_len + final_len;

        let mut buffer = vec![0u8; total_bytes];
        for (i, byte) in buffer.iter_mut().enumerate() {
            *byte = (i % 251) as u8;
        }

        let expected_root = blake3::hash(&buffer);

        let mut cvs = vec![[0u8; 32]; total_segments];
        // Out-of-order computation (odd segments first, then even segments)
        let order: Vec<usize> = (0..total_segments)
            .filter(|x| x % 2 != 0)
            .chain((0..total_segments).filter(|x| x % 2 == 0))
            .collect();

        for i in order {
            let start = i * seg_len;
            let end = (start + seg_len).min(total_bytes);
            cvs[i] = segment_cv(i as u64, &buffer[start..end]);
        }

        let folded = fold_root(&cvs).unwrap();
        assert_eq!(
            *folded.as_bytes(),
            *expected_root.as_bytes(),
            "Mismatch for total_segments={total_segments}"
        );
    }
}
