// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File};
use std::io::Write;

use pb_proto::messages::{EntryKind, Lane};
use pb_storage::source::{SourceReader, SourceScanner};
use pb_storage::StorageError;

#[test]
fn test_source_scanner_and_pack_reader_with_concurrent_mutation() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path().join("source_root");
    fs::create_dir_all(&root).unwrap();

    // 1. Setup mixed directory tree:
    // - empty file (0 B -> Lane::Pack)
    let empty_path = root.join("empty.txt");
    File::create(&empty_path).unwrap();

    // - small file 1 (100 KiB -> Lane::Pack)
    let small1_path = root.join("small1.bin");
    fs::write(&small1_path, vec![0x11; 100 * 1024]).unwrap();

    // - small file 2 (200 KiB -> Lane::Pack)
    let small2_path = root.join("small2.bin");
    fs::write(&small2_path, vec![0x22; 200 * 1024]).unwrap();

    // - subdirectory with small file 3 and ignored files
    let sub = root.join("sub");
    fs::create_dir_all(&sub).unwrap();

    let small3_path = sub.join("small3.bin");
    fs::write(&small3_path, vec![0x33; 300 * 1024]).unwrap();

    // Ignored files (§7.8)
    fs::write(sub.join(".DS_Store"), b"junk").unwrap();
    fs::write(sub.join("Thumbs.db"), b"thumbs").unwrap();
    fs::write(sub.join("._apple_double"), b"double").unwrap();

    // - segmented file (2 MiB >= 1 MiB -> Lane::Segmented)
    let segmented_path = root.join("segmented.bin");
    fs::write(&segmented_path, vec![0xAA; 2 * 1024 * 1024]).unwrap();

    // 2. Scan source directory
    let scan_result = SourceScanner::scan(std::slice::from_ref(&root)).unwrap();

    // Verify ignored files are absent
    for entry in &scan_result.entries {
        assert!(!entry.path.contains(".DS_Store"));
        assert!(!entry.path.contains("Thumbs.db"));
        assert!(!entry.path.contains("._apple_double"));
    }

    // Verify lanes
    let small1_entry = scan_result
        .entries
        .iter()
        .find(|e| e.path.ends_with("small1.bin"))
        .unwrap();
    assert_eq!(small1_entry.lane, Lane::Pack);

    let small2_entry = scan_result
        .entries
        .iter()
        .find(|e| e.path.ends_with("small2.bin"))
        .unwrap();
    assert_eq!(small2_entry.lane, Lane::Pack);

    let empty_entry = scan_result
        .entries
        .iter()
        .find(|e| e.path.ends_with("empty.txt"))
        .unwrap();
    assert_eq!(empty_entry.lane, Lane::Pack);
    assert_eq!(empty_entry.size, 0);

    let segmented_entry = scan_result
        .entries
        .iter()
        .find(|e| e.path.ends_with("segmented.bin"))
        .unwrap();
    assert_eq!(segmented_entry.lane, Lane::Segmented);

    // Verify directory topological ordering (directory emitted before its children)
    let sub_dir_idx = scan_result
        .entries
        .iter()
        .position(|e| e.kind == EntryKind::Dir && e.path.ends_with("sub"))
        .unwrap();
    let small3_idx = scan_result
        .entries
        .iter()
        .position(|e| e.path.ends_with("small3.bin"))
        .unwrap();
    assert!(sub_dir_idx < small3_idx, "sub dir must precede small3.bin");

    // Verify pack descriptors
    assert!(
        !scan_result.packs.is_empty(),
        "pack descriptor must be created"
    );
    let pack0 = &scan_result.packs[0];
    let expected_pack_bytes: u64 = (100 * 1024) + (200 * 1024) + (300 * 1024);
    assert_eq!(pack0.total_bytes, expected_pack_bytes);

    // Verify manifest pages and summary
    assert!(!scan_result.manifest_pages.is_empty());
    assert_eq!(scan_result.summary.files_est, 5); // empty, small1, small2, small3, segmented
    assert!(scan_result.summary.dirs_est >= 2); // source_root, sub
    assert!(scan_result.summary.estimate_final);

    // 3. Test SourceReader
    let reader = SourceReader::new(&scan_result);

    // Read pack 0 initially with unmutated files
    let mut pack_buf = Vec::new();
    let outcome1 = reader.read_pack(0, &mut pack_buf).unwrap();
    assert_eq!(outcome1.total_bytes, expected_pack_bytes as usize);
    assert!(
        outcome1.changed_entries.is_empty(),
        "no entries should be changed initially"
    );

    // 4. Mutate small2.bin mid-flight on disk (shrink from 200 KiB down to 50 KiB)
    {
        let mut f = File::create(&small2_path).unwrap();
        f.write_all(&vec![0x99; 50 * 1024]).unwrap();
        f.flush().unwrap();
    }

    // 5. Read pack 0 again with mutated file:
    // Strict Byte-Clamping Rule: pack buffer length MUST remain exactly equal to original total_bytes!
    let mut pack_buf_mutated = Vec::new();
    let outcome2 = reader.read_pack(0, &mut pack_buf_mutated).unwrap();
    assert_eq!(
        outcome2.total_bytes, expected_pack_bytes as usize,
        "pack length must be byte-clamped and padded to prevent offset drift"
    );
    assert_eq!(
        outcome2.changed_entries,
        vec![small2_entry.id],
        "changed_entries must report small2"
    );

    // 6. Test read_segment on segmented file
    let mut seg_buf = Vec::new();
    let seg_hash = reader
        .read_segment(segmented_entry.id, 0, &mut seg_buf)
        .unwrap();
    assert_eq!(seg_buf.len(), 2 * 1024 * 1024);
    assert_eq!(seg_hash, *blake3::hash(&seg_buf).as_bytes());

    // Mutate segmented file on disk and verify StorageError::SourceChanged
    {
        let mut f = File::create(&segmented_path).unwrap();
        f.write_all(&vec![0xBB; (2 * 1024 * 1024) + 10]).unwrap();
        f.flush().unwrap();
    }

    let err = reader
        .read_segment(segmented_entry.id, 0, &mut seg_buf)
        .unwrap_err();
    match err {
        StorageError::SourceChanged(id) => {
            assert_eq!(id, segmented_entry.id);
        }
        other => panic!("expected SourceChanged, got {other:?}"),
    }
}
