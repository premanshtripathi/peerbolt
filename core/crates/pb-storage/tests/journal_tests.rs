// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{File, OpenOptions};
use std::io::Write;

use pb_proto::limits::SEGMENT_LEN;
use pb_storage::error::StorageError;
use pb_storage::journal::{
    compute_file_key, is_segment_complete, Journal, JournalRecord, JournalRecordType,
    JOURNAL_FORMAT_VERSION, JOURNAL_HEADER_LEN, JOURNAL_MAGIC, JOURNAL_RECORD_LEN,
};

#[test]
fn test_journal_crash_torn_write_and_resume_verification() {
    let temp_dir = tempfile::tempdir().unwrap();
    let journal_path = temp_dir.path().join(".peerbolt.journal");

    let peer_id = [42u8; 16];
    let file_key = compute_file_key(&peer_id, "data/large.bin", 4 * SEGMENT_LEN, 1_700_000_000);

    // 1. Prepare 4 segments with actual segment CVs
    let mut segment_cvs = Vec::new();
    let mut full_file_data = Vec::new();

    for i in 0..4u64 {
        let seg_bytes = vec![(i + 1) as u8; SEGMENT_LEN as usize];
        let cv = pb_crypto::hash::segment_cv(i, &seg_bytes);
        segment_cvs.push(cv);
        full_file_data.extend(seg_bytes);
    }

    // 2. Open journal and append 4 valid SegDone records
    let mut journal = Journal::open_or_create(&journal_path).unwrap();
    let records: Vec<JournalRecord> = (0..4u32)
        .map(|i| JournalRecord {
            record_type: JournalRecordType::SegDone,
            key: file_key,
            seg_index: i,
            hash: segment_cvs[i as usize],
        })
        .collect();

    journal.append_batch(&records, true).unwrap();
    drop(journal);

    // 3. Simulate power loss torn write: append 19 garbage bytes to the journal file
    {
        let mut file = OpenOptions::new().append(true).open(&journal_path).unwrap();
        file.write_all(b"torn_write_garbage!").unwrap();
        file.flush().unwrap();
    }

    // 4. Replay journal: verify torn tail is cleanly truncated/ignored and all 4 valid records survived
    let replayed = Journal::open_or_create(&journal_path).unwrap();
    let segs = replayed
        .state()
        .completed_segments
        .get(&file_key)
        .expect("file_key must exist in replayed journal state");
    assert_eq!(segs.len(), 4, "all 4 SegDone records must survive replay");
    for i in 0..4u32 {
        assert_eq!(segs[&i], segment_cvs[i as usize]);
    }

    // 5. Create the actual .part file on disk with the 4 valid segments
    let part_file_path = temp_dir.path().join("large.bin.pbpart");
    {
        let mut part_f = File::create(&part_file_path).unwrap();
        part_f.write_all(&full_file_data).unwrap();
        part_f.flush().unwrap();
    }

    // 6. Verify resume bitmap with intact file on disk
    let part_file = File::open(&part_file_path).unwrap();
    let bitmap = replayed
        .verify_resume_bitmap(&file_key, &part_file, 4 * SEGMENT_LEN)
        .unwrap()
        .expect("bitmap must be present");

    for i in 0..4u32 {
        assert!(
            is_segment_complete(&bitmap, i),
            "segment {i} must be complete"
        );
    }

    // 7. Corrupt the last completed segment on disk (segment 3)
    drop(part_file);
    {
        use std::io::Seek;
        let mut part_f = OpenOptions::new()
            .write(true)
            .open(&part_file_path)
            .unwrap();
        part_f
            .seek(std::io::SeekFrom::Start(3 * SEGMENT_LEN))
            .unwrap();
        part_f.write_all(&[0xFF; 1024]).unwrap(); // Corrupt beginning of segment 3
        part_f.flush().unwrap();
    }

    // 8. Call verify_resume_bitmap again: per §6.11 Step 3, mismatch on the last completed segment
    // drops the last completed segment (3) AND the one immediately preceding it (2).
    let part_file_corrupted = File::open(&part_file_path).unwrap();
    let pruned_bitmap = replayed
        .verify_resume_bitmap(&file_key, &part_file_corrupted, 4 * SEGMENT_LEN)
        .unwrap()
        .expect("pruned bitmap must be present for remaining valid segments");

    assert!(
        is_segment_complete(&pruned_bitmap, 0),
        "segment 0 must still be complete"
    );
    assert!(
        is_segment_complete(&pruned_bitmap, 1),
        "segment 1 must still be complete"
    );
    assert!(
        !is_segment_complete(&pruned_bitmap, 2),
        "segment 2 must be distrusted/dropped per §6.11"
    );
    assert!(
        !is_segment_complete(&pruned_bitmap, 3),
        "segment 3 must be dropped due to corruption"
    );
}

#[test]
fn test_journal_v1_header_legacy_v0_migration_and_future_version_guard() {
    let temp_dir = tempfile::tempdir().unwrap();

    // 1. Newly created journal writes the 8-byte PBJ1 v1 header
    let v1_path = temp_dir.path().join(".peerbolt.journal");
    let key = [0xAAu8; 16];
    let rec0 = JournalRecord {
        record_type: JournalRecordType::SegDone,
        key,
        seg_index: 0,
        hash: [0x11u8; 32],
    };
    {
        let mut j = Journal::open_or_create(&v1_path).unwrap();
        j.append_batch(&[rec0], true).unwrap();
    }
    assert_eq!(
        Journal::detect_format_version(&v1_path).unwrap(),
        JOURNAL_FORMAT_VERSION
    );
    let raw_v1 = std::fs::read(&v1_path).unwrap();
    assert_eq!(raw_v1.len(), JOURNAL_HEADER_LEN + JOURNAL_RECORD_LEN);
    assert_eq!(&raw_v1[..4], &JOURNAL_MAGIC);
    assert_eq!(u16::from_be_bytes([raw_v1[4], raw_v1[5]]), 1);
    assert_eq!(&raw_v1[6..8], &[0, 0]);

    // 2. Legacy v0 headerless journal (raw 57B-multiple records) replays and stays appendable
    let v0_path = temp_dir.path().join("legacy_v0.journal");
    let rec1 = JournalRecord {
        record_type: JournalRecordType::SegDone,
        key,
        seg_index: 1,
        hash: [0x22u8; 32],
    };
    std::fs::write(&v0_path, rec0.encode()).unwrap();
    assert_eq!(Journal::detect_format_version(&v0_path).unwrap(), 0);
    {
        let mut j_v0 = Journal::open_or_create(&v0_path).unwrap();
        assert_eq!(j_v0.state().completed_segments[&key][&0], [0x11u8; 32]);
        j_v0.append_batch(&[rec1], true).unwrap();
    }
    let replayed_v0 = Journal::replay(&v0_path).unwrap();
    assert_eq!(replayed_v0.completed_segments[&key].len(), 2);
    assert_eq!(replayed_v0.completed_segments[&key][&1], [0x22u8; 32]);

    // 3. Torn 4-byte header recovers cleanly to empty state
    let torn_path = temp_dir.path().join("torn_header.journal");
    std::fs::write(&torn_path, JOURNAL_MAGIC).unwrap();
    let torn_state = Journal::replay(&torn_path).unwrap();
    assert!(torn_state.completed_segments.is_empty());
    assert_eq!(std::fs::metadata(&torn_path).unwrap().len(), 0);

    // 4. Future v2 journal header fails explicitly with UnsupportedJournalVersion(2)
    let v2_path = temp_dir.path().join("future_v2.journal");
    let mut v2_hdr = [0u8; JOURNAL_HEADER_LEN];
    v2_hdr[..4].copy_from_slice(&JOURNAL_MAGIC);
    v2_hdr[4..6].copy_from_slice(&2u16.to_be_bytes());
    std::fs::write(&v2_path, v2_hdr).unwrap();
    assert_eq!(Journal::detect_format_version(&v2_path).unwrap(), 2);
    let err = Journal::replay(&v2_path).unwrap_err();
    assert!(
        matches!(err, StorageError::UnsupportedJournalVersion(2)),
        "expected UnsupportedJournalVersion(2), got {err:?}"
    );
}
