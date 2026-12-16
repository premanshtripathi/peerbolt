// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use pb_crypto::hash::fold_root;
use pb_proto::limits::SEGMENT_LEN;
use pb_storage::{sanitize_virtual_filename, SourceInput, SourceReader, SourceScanner};
use std::sync::Arc;
#[cfg_attr(not(unix), allow(unused_imports))]
use tempfile::tempdir;

#[test]
fn test_sanitize_virtual_filename_strips_traversal_and_controls() {
    assert_eq!(
        sanitize_virtual_filename("../../evil.txt", "fb"),
        "evil.txt"
    );
    assert_eq!(
        sanitize_virtual_filename("C:\\Windows\\cmd.exe", "fb"),
        "cmd.exe"
    );
    assert_eq!(
        sanitize_virtual_filename("a:stream\x00.txt", "fb"),
        "a_stream_.txt"
    );
    assert_eq!(sanitize_virtual_filename("...", "fb"), "fb.bin");
    assert_eq!(sanitize_virtual_filename("  ", "note"), "note.bin");
}

#[test]
fn test_memory_source_pack_and_multisegment_and_dedup() {
    let small_a: Arc<[u8]> = Arc::from(b"hello quick text".as_slice());
    let small_b: Arc<[u8]> = Arc::from(b"duplicate name payload".as_slice());
    // 9 MiB (> 8 MiB SEGMENT_LEN -> 2 segments)
    let large_len = (SEGMENT_LEN as usize) + 1024 * 1024;
    let large_vec: Vec<u8> = (0..large_len)
        .map(|i| (i.wrapping_mul(31) & 0xff) as u8)
        .collect();
    let expected_large_root = *blake3::hash(&large_vec).as_bytes();
    let large_arc: Arc<[u8]> = Arc::from(large_vec);

    let inputs = vec![
        SourceInput::Memory {
            name: "note.pbnote.txt".into(),
            data: Arc::clone(&small_a),
            mtime_ns: 1_700_000_000_000_000_000,
        },
        SourceInput::Memory {
            name: "note.pbnote.txt".into(),
            data: Arc::clone(&small_b),
            mtime_ns: 1_700_000_000_000_000_001,
        },
        SourceInput::Memory {
            name: "screenshot.png".into(),
            data: Arc::clone(&large_arc),
            mtime_ns: 1_700_000_000_000_000_002,
        },
    ];

    let scan = SourceScanner::scan_inputs(&inputs).expect("scan memory inputs");
    assert_eq!(scan.entries.len(), 3);
    assert_eq!(scan.entries[0].path, "note.pbnote.txt");
    assert_eq!(scan.entries[1].path, "note.pbnote (1).txt");
    assert_eq!(scan.entries[2].path, "screenshot.png");
    assert_eq!(scan.packs.len(), 1);
    assert_eq!(scan.packs[0].members, vec![0, 1]);

    let reader = SourceReader::new(&scan);

    // Pack read matches concatenated bytes exactly
    let mut pack_buf = Vec::new();
    let pack_out = reader
        .read_pack(0, &mut pack_buf)
        .expect("read memory pack");
    assert!(pack_out.changed_entries.is_empty());
    let mut expected_pack = Vec::new();
    expected_pack.extend_from_slice(&small_a);
    expected_pack.extend_from_slice(&small_b);
    assert_eq!(pack_buf, expected_pack);

    // Multi-segment read folds to exact BLAKE3 root
    let mut seg0 = Vec::new();
    let mut seg1 = Vec::new();
    let cv0 = reader.read_segment(2, 0, &mut seg0).expect("read seg 0");
    let cv1 = reader.read_segment(2, 1, &mut seg1).expect("read seg 1");
    assert_eq!(seg0.len(), SEGMENT_LEN as usize);
    assert_eq!(seg1.len(), 1024 * 1024);
    assert_eq!(
        *fold_root(&[cv0, cv1]).unwrap().as_bytes(),
        expected_large_root
    );
}

#[cfg(unix)]
#[test]
fn test_raw_fd_source_pack_and_multisegment_pread() {
    let dir = tempdir().unwrap();

    // Small FD file (< 1 MiB -> pack lane)
    let small_path = dir.path().join("opaque_small.bin");
    let small_bytes = b"zero-copy content uri small file".to_vec();
    std::fs::write(&small_path, &small_bytes).unwrap();
    let small_file = Arc::new(std::fs::File::open(&small_path).unwrap());

    // Large FD file (9 MiB -> 2 segments via concurrent pread)
    let large_path = dir.path().join("opaque_large.bin");
    let large_len = (SEGMENT_LEN as usize) + 512 * 1024;
    let large_bytes: Vec<u8> = (0..large_len)
        .map(|i| (i.wrapping_mul(17) & 0xff) as u8)
        .collect();
    let expected_root = *blake3::hash(&large_bytes).as_bytes();
    std::fs::write(&large_path, &large_bytes).unwrap();
    let large_file = Arc::new(std::fs::File::open(&large_path).unwrap());

    let inputs = vec![
        SourceInput::RawFd {
            file: small_file,
            name: "../provider/photo.jpg".into(),
            size_hint: small_bytes.len() as u64,
            mtime_ns: 0,
        },
        SourceInput::RawFd {
            file: large_file,
            name: "video.mp4".into(),
            size_hint: large_bytes.len() as u64,
            mtime_ns: 0,
        },
    ];

    let scan = SourceScanner::scan_inputs(&inputs).expect("scan raw fd inputs");
    assert_eq!(scan.entries.len(), 2);
    assert_eq!(scan.entries[0].path, "photo.jpg");
    assert_eq!(scan.entries[1].path, "video.mp4");

    let reader = SourceReader::new(&scan);

    let mut pack_buf = Vec::new();
    let pack_out = reader.read_pack(0, &mut pack_buf).expect("read fd pack");
    assert!(pack_out.changed_entries.is_empty());
    assert_eq!(pack_buf, small_bytes);

    // Read segment 1 before segment 0 to prove positional pread independence
    let mut seg1 = Vec::new();
    let mut seg0 = Vec::new();
    let cv1 = reader.read_segment(1, 1, &mut seg1).expect("read fd seg 1");
    let cv0 = reader.read_segment(1, 0, &mut seg0).expect("read fd seg 0");
    assert_eq!(*fold_root(&[cv0, cv1]).unwrap().as_bytes(), expected_root);
}
