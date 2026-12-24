// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::thread;

use pb_proto::limits::SEGMENT_LEN;
use pb_storage::sanitize::{SafeRelativePath, TargetOsProfile};
use pb_storage::sink::{DurabilityMode, LocalDirStorageProvider};

#[test]
fn test_out_of_order_positional_writes_and_finalize() {
    let temp_dir = tempfile::tempdir().unwrap();
    let provider = LocalDirStorageProvider::open(temp_dir.path()).unwrap();

    // 4 segments of 8 MiB each = 32 MiB total
    let total_segments = 4usize;
    let total_size = (total_segments as u64) * SEGMENT_LEN;

    // Generate test data for 4 segments
    let mut expected_data = Vec::with_capacity(total_size as usize);
    for seg_idx in 0..total_segments {
        let pattern = (seg_idx + 1) as u8;
        expected_data.extend(vec![pattern; SEGMENT_LEN as usize]);
    }
    let expected_hash = blake3::hash(&expected_data);

    let safe_path =
        SafeRelativePath::from_wire_path("payloads/large_blob.bin", TargetOsProfile::Unix).unwrap();
    let sink = provider
        .create_sink(&safe_path, total_size, false, DurabilityMode::Safe)
        .unwrap();

    let arc_sink = Arc::new(sink);
    let mut handles = Vec::new();

    // Spawn 4 OS threads writing segments in reverse order (3, 2, 1, 0)
    for seg_idx in (0..total_segments).rev() {
        let sink_clone = Arc::clone(&arc_sink);
        let seg_data = expected_data
            [(seg_idx * SEGMENT_LEN as usize)..((seg_idx + 1) * SEGMENT_LEN as usize)]
            .to_vec();
        let offset = (seg_idx as u64) * SEGMENT_LEN;

        let handle = thread::spawn(move || {
            sink_clone
                .write_at(offset, &seg_data)
                .expect("write_at failed");
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    // Unwrap Arc to obtain owned sink and finalize
    let owned_sink = match Arc::try_unwrap(arc_sink) {
        Ok(s) => s,
        Err(_) => panic!("failed to unwrap Arc sink"),
    };

    let target_mtime_ns = 1_700_000_000_000_000_000i64; // arbitrary known timestamp
    let final_path = owned_sink
        .finalize(Some(target_mtime_ns), false)
        .expect("finalize failed");

    // 1. Verify that .part file no longer exists
    let part_path = temp_dir.path().join("payloads/large_blob.bin.pbpart");
    assert!(!part_path.exists(), ".part file should be renamed away");

    // 2. Verify that final file exists
    assert!(final_path.exists(), "final file must exist");

    // 3. Verify file contents and BLAKE3 hash
    let final_bytes = std::fs::read(&final_path).unwrap();
    assert_eq!(final_bytes.len(), total_size as usize);
    let final_hash = blake3::hash(&final_bytes);
    assert_eq!(
        final_hash, expected_hash,
        "BLAKE3 hash mismatch on out-of-order finalized file"
    );

    // 4. Verify modification time matches within 1 second resolution
    let meta = std::fs::metadata(&final_path).unwrap();
    let file_mtime = meta.modified().unwrap();
    let expected_time =
        std::time::UNIX_EPOCH + std::time::Duration::from_nanos(target_mtime_ns as u64);
    let diff = if file_mtime > expected_time {
        file_mtime.duration_since(expected_time).unwrap()
    } else {
        expected_time.duration_since(file_mtime).unwrap()
    };
    assert!(diff.as_secs() <= 1, "mtime mismatch: diff was {diff:?}");
}
