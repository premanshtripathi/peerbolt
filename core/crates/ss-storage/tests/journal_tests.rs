use std::fs::{File, OpenOptions};
use std::io::Write;

use ss_proto::limits::SEGMENT_LEN;
use ss_storage::journal::{
    compute_file_key, is_segment_complete, Journal, JournalRecord, JournalRecordType,
};

#[test]
fn test_journal_crash_torn_write_and_resume_verification() {
    let temp_dir = tempfile::tempdir().unwrap();
    let journal_path = temp_dir.path().join(".secureshare.journal");

    let peer_id = [42u8; 16];
    let file_key = compute_file_key(&peer_id, "data/large.bin", 4 * SEGMENT_LEN, 1_700_000_000);

    // 1. Prepare 4 segments with actual segment CVs
    let mut segment_cvs = Vec::new();
    let mut full_file_data = Vec::new();

    for i in 0..4u64 {
        let seg_bytes = vec![(i + 1) as u8; SEGMENT_LEN as usize];
        let cv = ss_crypto::hash::segment_cv(i, &seg_bytes);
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
    let part_file_path = temp_dir.path().join("large.bin.part");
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
