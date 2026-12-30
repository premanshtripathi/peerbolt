// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Comprehensive integration tests for `pb-transfer`.
//!
//! Tests:
//! 1. End-to-end multi-connection transfer (1 control + 3 data streams) with mixed files.
//! 2. Corrupted segment NACK and retry test.
//! 3. Mid-transfer crash and journal resume test.
//! 4. Zstd compression and decompression bomb defense test.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::noise::{
    control_prologue, ControlDialerHandshake, ControlListenerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload, RecordSession,
};
use pb_crypto::sas::sas_commit;
use pb_proto::hello::CipherSuite;
use pb_proto::{CollisionPolicy, WireErrorCode};
use pb_storage::journal::Journal;
use pb_storage::sink::{DurabilityMode, LocalDirStorageProvider};
use pb_storage::source::{SourceReader, SourceScanner};
use pb_transfer::compress::{decompress_bounded, maybe_compress_unit};
use pb_transfer::error::TransferError;
use pb_transfer::pipeline::{
    run_receiver_session, run_sender_session, ReceiverConfig, SenderConfig,
};
use pb_transfer::telemetry::TransferTelemetry;
use pb_transfer::wire::FramedRecordStream;
use tempfile::TempDir;
use tokio::io::{duplex, DuplexStream};
use tokio::sync::Mutex;

/// Creates an authenticated pair of Noise `RecordSession`s for test streams.
fn create_record_session_pair() -> (RecordSession, RecordSession) {
    let dialer_id = IdentityKeyPair::generate().unwrap();
    let listener_id = IdentityKeyPair::generate().unwrap();

    let hello_d = [1u8; 64];
    let hello_l = [2u8; 64];
    let prologue = control_prologue(&hello_d, &hello_l);

    let nonce_i = [10u8; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

    let mut dialer = ControlDialerHandshake::new(
        dialer_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &prologue,
    )
    .unwrap();

    let mut listener = ControlListenerHandshake::new(
        listener_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &prologue,
        dialer_commit,
    )
    .unwrap();

    let mut msg1_buf = [0u8; 2048];
    let len1 = dialer.write_msg1(&mut msg1_buf).unwrap();
    listener.read_msg1(&msg1_buf[..len1]).unwrap();

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [20u8; 16],
        session_id: [30u8; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };

    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf).unwrap();
    let _ = dialer.read_msg2(&msg2_buf[..len2]).unwrap();

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        display_name: "test".into(),
        os: None,
        os_version: None,
    };

    let mut msg3_buf = [0u8; 2048];
    let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf).unwrap();
    let listener_outcome = listener.read_msg3(&msg3_buf[..len3]).unwrap();

    (
        dialer_outcome.record_session,
        listener_outcome.record_session,
    )
}

fn create_stream_pair(
    buf_size: usize,
) -> (
    FramedRecordStream<DuplexStream>,
    FramedRecordStream<DuplexStream>,
) {
    let (s1, s2) = duplex(buf_size);
    let (rec1, rec2) = create_record_session_pair();
    (
        FramedRecordStream::new(s1, rec1),
        FramedRecordStream::new(s2, rec2),
    )
}

/// Helper to recursively compare two directory trees byte-for-byte and verify mtime preservation.
fn verify_directories_match(src_root: &Path, dst_root: &Path) {
    fn walk_compare(src_current: &Path, src_root: &Path, dst_root: &Path) {
        for entry in std::fs::read_dir(src_current).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel_path = path.strip_prefix(src_root).unwrap();
            let dst_path = dst_root.join(rel_path);

            if path.is_dir() {
                assert!(
                    dst_path.is_dir(),
                    "Expected directory at {}",
                    dst_path.display()
                );
                walk_compare(&path, src_root, dst_root);
            } else if path.is_file() {
                assert!(
                    dst_path.is_file(),
                    "Expected regular file at {}",
                    dst_path.display()
                );

                let src_meta = entry.metadata().unwrap();
                let dst_meta = std::fs::metadata(&dst_path).unwrap();

                assert_eq!(
                    src_meta.len(),
                    dst_meta.len(),
                    "Length mismatch for {}",
                    rel_path.display()
                );

                let src_bytes = std::fs::read(&path).unwrap();
                let dst_bytes = std::fs::read(&dst_path).unwrap();
                assert_eq!(
                    src_bytes,
                    dst_bytes,
                    "Content mismatch for {}",
                    rel_path.display()
                );

                // Verify mtime within 2s resolution
                let src_mtime = src_meta.modified().unwrap();
                let dst_mtime = dst_meta.modified().unwrap();
                let diff = if src_mtime > dst_mtime {
                    src_mtime.duration_since(dst_mtime).unwrap()
                } else {
                    dst_mtime.duration_since(src_mtime).unwrap()
                };
                assert!(
                    diff.as_secs() <= 2,
                    "Mtime mismatch for {}: diff {:?}",
                    rel_path.display(),
                    diff
                );
            }
        }
    }

    walk_compare(src_root, src_root, dst_root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_end_to_end_multi_connection_transfer() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 1. Create source directory structure
    // Empty files
    File::create(src_dir.join("empty1.txt")).unwrap();
    std::fs::create_dir_all(src_dir.join("nested/dir/level")).unwrap();
    File::create(src_dir.join("nested/dir/level/empty2.txt")).unwrap();

    // 50 small files (< 1 MiB): 25 compressible text, 25 incompressible binary
    for i in 0..25 {
        let mut text = String::new();
        for j in 0..50 {
            text.push_str(&format!(
                "File {i} paragraph {j}: Peerbolt distributed transfers deliver high goodput over LAN, Wi-Fi, and USB links with end-to-end BLAKE3 verification and crash consistency.\n"
            ));
        }
        let path = src_dir.join(format!("text_{i}.txt"));
        std::fs::write(&path, text.as_bytes()).unwrap();
    }

    for i in 0..25 {
        let mut bin = vec![0u8; 16 * 1024 + i * 512];
        let mut rng = 0x9E3779B9u64.wrapping_add((i as u64) << 32);
        for b in bin.iter_mut() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            *b = (rng & 0xFF) as u8;
        }
        let path = src_dir.join(format!("nested/binary_{i}.bin"));
        std::fs::write(&path, &bin).unwrap();
    }

    // 20 MiB multi-segment file (3 segments: 8 MiB + 8 MiB + 4 MiB)
    let mut large_file = File::create(src_dir.join("large_20mb.dat")).unwrap();
    let mut chunk = vec![0u8; 1024 * 1024];
    let mut rng = 0x12345678u64;
    for _ in 0..20 {
        for b in chunk.iter_mut() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            *b = (rng & 0xFF) as u8;
        }
        large_file.write_all(&chunk).unwrap();
    }
    large_file.flush().unwrap();
    drop(large_file);

    // 2. Scan source directory
    let scan_result = SourceScanner::scan(&[src_dir.to_path_buf()]).unwrap();
    let source_reader = Arc::new(SourceReader::new(&scan_result));

    // 3. Setup receiver storage & journal
    let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
    let journal_path = journal_temp.path().join("receiver.journal");
    let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

    let sender_peer_id = [42u8; 16];

    // 4. Create 1 control duplex stream + 3 parallel data duplex streams
    let (c_send, c_recv) = create_stream_pair(1024 * 1024);
    let (d_send0, d_recv0) = create_stream_pair(2 * 1024 * 1024);
    let (d_send1, d_recv1) = create_stream_pair(2 * 1024 * 1024);
    let (d_send2, d_recv2) = create_stream_pair(2 * 1024 * 1024);

    let sender_data_streams = vec![d_send0, d_send1, d_send2];
    let receiver_data_streams = vec![d_recv0, d_recv1, d_recv2];

    let sender_telemetry = Arc::new(TransferTelemetry::new());
    let receiver_telemetry = Arc::new(TransferTelemetry::new());

    let sender_cfg = SenderConfig {
        chunk_size: 512 * 1024,
        link_speed_bps: 100_000_000,
        compression_level: 1,
        enable_compression: true,
        corrupt_segment_once: None,
        offer_id: None,
        is_clipboard: false,
    };

    let receiver_cfg = ReceiverConfig {
        untrusted_quarantine: false,
        collision_policy: CollisionPolicy::AutoRename,
        reserve_bytes: 10 * 1024 * 1024,
        durability: DurabilityMode::Safe,
        abort_after_committed_segments: None,
        offer_gate: None,
    };

    let receiver_task = tokio::spawn(run_receiver_session(
        c_recv,
        receiver_data_streams,
        storage_provider,
        journal,
        dst_dir.to_path_buf(),
        sender_peer_id,
        receiver_telemetry.clone(),
        receiver_cfg,
    ));

    let sender_task = tokio::spawn(run_sender_session(
        c_send,
        sender_data_streams,
        scan_result,
        source_reader,
        sender_peer_id,
        sender_telemetry.clone(),
        sender_cfg,
    ));

    let (sender_res, receiver_res) = tokio::join!(sender_task, receiver_task);
    let sender_outcome = sender_res.unwrap().unwrap();
    let receiver_outcome = receiver_res.unwrap().unwrap();

    assert_eq!(sender_outcome.failures, 0);
    assert_eq!(receiver_outcome.failures, 0);
    assert!(sender_outcome.files_transferred >= 52); // empty1, empty2, 25 text, 25 bin, 1 20mb
    assert!(receiver_outcome.files_transferred >= 52);

    // 5. Verify every received file matches source byte-for-byte and mtime is preserved
    let received_root = dst_dir.join(src_dir.file_name().unwrap());
    verify_directories_match(src_dir, &received_root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_corrupted_segment_nack_and_retry() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 20 MiB file (3 segments: 8 MiB + 8 MiB + 4 MiB)
    let large_path = src_dir.join("large_20mb.dat");
    let mut large_file = File::create(&large_path).unwrap();
    let chunk = vec![0xA5; 1024 * 1024];
    for _ in 0..20 {
        large_file.write_all(&chunk).unwrap();
    }
    large_file.flush().unwrap();
    drop(large_file);

    let scan_result = SourceScanner::scan(&[src_dir.to_path_buf()]).unwrap();
    let source_reader = Arc::new(SourceReader::new(&scan_result));

    let large_file_id = scan_result
        .entries
        .iter()
        .find(|e| e.path.contains("large_20mb.dat"))
        .unwrap()
        .id;

    let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
    let journal_path = journal_temp.path().join("receiver.journal");
    let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

    let sender_peer_id = [99u8; 16];

    let (c_send, c_recv) = create_stream_pair(1024 * 1024);
    let (d_send0, d_recv0) = create_stream_pair(2 * 1024 * 1024);
    let (d_send1, d_recv1) = create_stream_pair(2 * 1024 * 1024);

    let sender_data_streams = vec![d_send0, d_send1];
    let receiver_data_streams = vec![d_recv0, d_recv1];

    // Corrupt segment 1 on first transmission!
    let sender_cfg = SenderConfig {
        chunk_size: 512 * 1024,
        link_speed_bps: 100_000_000,
        compression_level: 1,
        enable_compression: false,
        corrupt_segment_once: Some((large_file_id, 1)),
        offer_id: None,
        is_clipboard: false,
    };

    let receiver_cfg = ReceiverConfig {
        untrusted_quarantine: false,
        collision_policy: CollisionPolicy::AutoRename,
        reserve_bytes: 10 * 1024 * 1024,
        durability: DurabilityMode::Safe,
        abort_after_committed_segments: None,
        offer_gate: None,
    };

    let receiver_task = tokio::spawn(run_receiver_session(
        c_recv,
        receiver_data_streams,
        storage_provider,
        journal,
        dst_dir.to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        receiver_cfg,
    ));

    let expected_total_bytes = scan_result.summary.bytes_est;

    let sender_task = tokio::spawn(run_sender_session(
        c_send,
        sender_data_streams,
        scan_result,
        source_reader,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        sender_cfg,
    ));

    let (sender_res, receiver_res) = tokio::join!(sender_task, receiver_task);
    let sender_outcome = sender_res
        .unwrap()
        .expect("sender should recover from NACK");
    let receiver_outcome = receiver_res
        .unwrap()
        .expect("receiver should recover from NACK");
    assert_eq!(sender_outcome.hash_retries, 1);
    assert_eq!(receiver_outcome.hash_retries, 1);
    assert_eq!(
        sender_outcome.bytes_transferred, expected_total_bytes,
        "sender must not double-count NACKed segment bytes"
    );
    assert_eq!(
        receiver_outcome.bytes_transferred, expected_total_bytes,
        "receiver must not double-count NACKed segment bytes"
    );

    // File must be verified and 100% identical on disk
    let received_root = dst_dir.join(src_dir.file_name().unwrap());
    verify_directories_match(src_dir, &received_root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_mid_transfer_crash_and_journal_resume() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 20 MiB file (3 segments: 8 MiB + 8 MiB + 4 MiB)
    let large_path = src_dir.join("large_20mb.dat");
    let mut large_file = File::create(&large_path).unwrap();
    let chunk = vec![0x3C; 1024 * 1024];
    for _ in 0..20 {
        large_file.write_all(&chunk).unwrap();
    }
    large_file.flush().unwrap();
    drop(large_file);

    let scan_result = SourceScanner::scan(&[src_dir.to_path_buf()]).unwrap();
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let journal_path = journal_temp.path().join("resume.journal");
    let sender_peer_id = [123u8; 16];

    // ==========================================
    // SESSION 1: Abort after 2 segments committed
    // ==========================================
    {
        let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

        let (c_send, c_recv) = create_stream_pair(1024 * 1024);
        let (d_send, d_recv) = create_stream_pair(2 * 1024 * 1024);

        let receiver_cfg = ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 10 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: Some(2), // Abort after 2 segments!
            offer_gate: None,
        };

        let sender_cfg = SenderConfig {
            chunk_size: 512 * 1024,
            link_speed_bps: 100_000_000,
            compression_level: 1,
            enable_compression: false,
            corrupt_segment_once: None,
            offer_id: None,
            is_clipboard: false,
        };

        let receiver_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            storage_provider,
            journal,
            dst_dir.to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            receiver_cfg,
        ));

        let sender_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan_result.clone(),
            source_reader.clone(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            sender_cfg,
        ));

        let (s_res, r_res) = tokio::join!(sender_task, receiver_task);
        // Receiver should have aborted with Cancelled
        let r_out = r_res.unwrap();
        assert!(matches!(r_out, Err(TransferError::Cancelled)));
        let _ = s_res;
    }

    // Verify .part file exists on disk
    let received_root = dst_dir.join(src_dir.file_name().unwrap());
    let part_path = received_root.join("large_20mb.dat.pbpart");
    assert!(part_path.exists());
    assert_eq!(
        std::fs::metadata(&part_path).unwrap().len(),
        20 * 1024 * 1024
    );

    // ==========================================
    // SESSION 2: Resume transfer from journal
    // ==========================================
    {
        let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
        // Re-open existing journal
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

        let (c_send, c_recv) = create_stream_pair(1024 * 1024);
        let (d_send, d_recv) = create_stream_pair(2 * 1024 * 1024);

        let receiver_cfg = ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 10 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None, // Complete normally
            offer_gate: None,
        };

        let sender_cfg = SenderConfig {
            chunk_size: 512 * 1024,
            link_speed_bps: 100_000_000,
            compression_level: 1,
            enable_compression: false,
            corrupt_segment_once: None,
            offer_id: None,
            is_clipboard: false,
        };

        let receiver_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            storage_provider,
            journal,
            dst_dir.to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            receiver_cfg,
        ));

        let sender_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan_result,
            source_reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            sender_cfg,
        ));

        let (s_res, r_res) = tokio::join!(sender_task, receiver_task);
        assert!(s_res.unwrap().is_ok());
        assert!(r_res.unwrap().is_ok());
    }

    // Final file must be 100% verified and match source byte-for-byte
    verify_directories_match(src_dir, &received_root);
}

#[test]
fn test_zstd_compression_and_bomb_rejection() {
    // 1. Compressible pack compression under 300 MB/s
    let pattern = b"Peerbolt high-performance chunked block data pattern.\n";
    let compressible_data = pattern.repeat(1000); // ~57 KiB

    let (comp_bytes, is_compressed) =
        maybe_compress_unit(&compressible_data, false, 150_000_000, 3);
    assert!(is_compressed);
    assert!(comp_bytes.len() < compressible_data.len());

    let decompressed = decompress_bounded(&comp_bytes, compressible_data.len()).unwrap();
    assert_eq!(decompressed, compressible_data);

    // 2. High-speed bypass (>= 300 MB/s)
    let (_, high_speed_comp) = maybe_compress_unit(&compressible_data, false, 350_000_000, 3);
    assert!(!high_speed_comp);

    // 3. Decompression bomb rejection: payload exceeding max expected length
    let bomb_payload = vec![0u8; 1024 * 1024]; // 1 MiB zeroes
    let bomb_compressed = zstd::encode_all(&bomb_payload[..], 3).unwrap();

    // Limit to 10 KiB expected length
    let res_exceed = decompress_bounded(&bomb_compressed, 10 * 1024);
    assert!(matches!(
        res_exceed,
        Err(TransferError::DecompressionBomb { .. })
    ));
    if let Err(e) = res_exceed {
        assert_eq!(e.to_wire_code(), WireErrorCode::Limit);
    }

    // 4. Legitimate high-compression zero-filled payload (e.g., .iso / sparse .bin)
    // must round-trip cleanly when within declared expected length, and reject at expected - 1.
    let zero_chunk = vec![0u8; 2 * 1024 * 1024];
    let zero_comp = zstd::encode_all(&zero_chunk[..], 3).unwrap();
    let decomp_zeros = decompress_bounded(&zero_comp, zero_chunk.len()).unwrap();
    assert_eq!(decomp_zeros.len(), zero_chunk.len());

    let res_plus_one = decompress_bounded(&zero_comp, zero_chunk.len() - 1);
    assert!(matches!(
        res_plus_one,
        Err(TransferError::DecompressionBomb { .. })
    ));
    if let Err(e) = res_plus_one {
        assert_eq!(e.to_wire_code(), WireErrorCode::Limit);
    }
}

#[tokio::test]
async fn test_collision_policies_auto_rename_skip_overwrite_and_folder_merge() {
    fn make_large_bytes(len: usize, tag: u8) -> Vec<u8> {
        let mut out = vec![0u8; len];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15 ^ (tag as u64);
        for b in &mut out {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = (state & 0xFF) as u8;
        }
        out[0] = tag;
        out
    }

    async fn run_one(
        src_dir: &Path,
        dst_dir: &Path,
        policy: CollisionPolicy,
    ) -> pb_transfer::pipeline::ReceiverOutcome {
        let scan_result = SourceScanner::scan(&[src_dir.to_path_buf()]).unwrap();
        let source_reader = Arc::new(SourceReader::new(&scan_result));

        let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
        let journal_path = dst_dir.join(".peerbolt.journal");
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

        let sender_peer_id = [0x42u8; 16];
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send0, d_recv0) = create_stream_pair(1024 * 1024);

        let rx_tel = Arc::new(TransferTelemetry::new());
        let tx_tel = Arc::new(TransferTelemetry::new());

        let rx_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv0],
            storage_provider,
            journal,
            dst_dir.to_path_buf(),
            sender_peer_id,
            rx_tel,
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: policy,
                reserve_bytes: 1024 * 1024,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));

        let tx_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send0],
            scan_result,
            source_reader,
            sender_peer_id,
            tx_tel,
            SenderConfig::default(),
        ));

        let (tx_res, rx_res) = tokio::join!(tx_task, rx_task);
        let rx_out = rx_res.unwrap().expect("receiver session failed");
        tx_res.unwrap().expect("sender session failed");
        rx_out
    }

    let src_parent = TempDir::new().unwrap();
    let src_dir = src_parent.path().join("bundle");
    std::fs::create_dir_all(src_dir.join("nested")).unwrap();
    std::fs::write(src_dir.join("note.txt"), b"v1-small").unwrap();
    std::fs::write(src_dir.join("nested/keep.txt"), b"v1-nested").unwrap();
    std::fs::write(
        src_dir.join("big.bin"),
        make_large_bytes(2 * 1024 * 1024, 0x11),
    )
    .unwrap();

    let dst_temp = TempDir::new().unwrap();
    let dst_dir = dst_temp.path();

    // 1. Initial transfer (Pack + Segmented lanes)
    run_one(&src_dir, dst_dir, CollisionPolicy::AutoRename).await;
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/note.txt")).unwrap(),
        b"v1-small"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/nested/keep.txt")).unwrap(),
        b"v1-nested"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/big.bin")).unwrap()[0],
        0x11u8
    );

    // 2. AutoRename + folder merge with updated content + new sibling file
    std::fs::write(src_dir.join("note.txt"), b"v2-small-updated").unwrap();
    std::fs::write(src_dir.join("nested/added.txt"), b"v2-added").unwrap();
    std::fs::write(
        src_dir.join("big.bin"),
        make_large_bytes(2 * 1024 * 1024 + 1024, 0x22),
    )
    .unwrap();
    run_one(&src_dir, dst_dir, CollisionPolicy::AutoRename).await;
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/note.txt")).unwrap(),
        b"v1-small"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/note (1).txt")).unwrap(),
        b"v2-small-updated"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/nested/added.txt")).unwrap(),
        b"v2-added"
    );
    assert!(
        !dst_dir.join("bundle/nested/keep (1).txt").exists(),
        "unchanged file already finalized in active journal must be skipped as Identical"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/big (1).bin")).unwrap()[0],
        0x22u8
    );

    // 3. Skip: existing small + large files stay untouched; new file inside same pack is written
    std::fs::write(src_dir.join("note.txt"), b"v3-skipped").unwrap();
    std::fs::write(src_dir.join("nested/brand_new.txt"), b"v3-new").unwrap();
    std::fs::write(
        src_dir.join("big.bin"),
        make_large_bytes(2 * 1024 * 1024, 0x33),
    )
    .unwrap();
    run_one(&src_dir, dst_dir, CollisionPolicy::Skip).await;
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/note.txt")).unwrap(),
        b"v1-small"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/nested/brand_new.txt")).unwrap(),
        b"v3-new"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/big.bin")).unwrap()[0],
        0x11u8
    );

    // 4. Overwrite: atomically replaces existing small + large files
    std::fs::write(src_dir.join("note.txt"), b"v4-overwritten").unwrap();
    std::fs::write(
        src_dir.join("big.bin"),
        make_large_bytes(2 * 1024 * 1024, 0x44),
    )
    .unwrap();
    run_one(&src_dir, dst_dir, CollisionPolicy::Overwrite).await;
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/note.txt")).unwrap(),
        b"v4-overwritten"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("bundle/big.bin")).unwrap()[0],
        0x44u8
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_adaptive_parallelism_scales_up_mid_transfer() {
    use pb_transfer::pipeline::{
        run_receiver_session_adaptive, run_sender_session_adaptive, ReceiverAdaptiveHooks,
        SenderAdaptiveHooks,
    };
    use pb_transfer::scheduler::LinkClass;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::time::Duration;

    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    // 64 MiB file (8 segments) so transfer spans multiple evaluation intervals even on 2-core CI runners
    let large_path = src_temp.path().join("adaptive_64mb.bin");
    let mut f = File::create(&large_path).unwrap();
    let block = vec![0xA5u8; 1024 * 1024];
    for _ in 0..64 {
        f.write_all(&block).unwrap();
    }
    f.sync_all().unwrap();

    let scan_result = SourceScanner::scan(&[src_temp.path().to_path_buf()]).unwrap();
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_temp.path()).unwrap());
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&journal_temp.path().join("adaptive.journal")).unwrap(),
    ));

    let (c_send, c_recv) = create_stream_pair(1024 * 1024);
    let (d_send0, d_recv0) = create_stream_pair(256 * 1024);
    let (extra_tx, extra_rx) = tokio::sync::mpsc::channel(8);

    let dialed_count = Arc::new(AtomicU8::new(0));
    let dialed_clone = Arc::clone(&dialed_count);
    let dial_fn: pb_transfer::DialDataStreamFn<tokio::io::DuplexStream> =
        Arc::new(move |_conn_index: u8| {
            let tx = extra_tx.clone();
            let counter = Arc::clone(&dialed_clone);
            Box::pin(async move {
                let (s_stream, r_stream) = create_stream_pair(256 * 1024);
                tx.send(r_stream)
                    .await
                    .map_err(|_| pb_transfer::TransferError::ChannelClosed)?;
                counter.fetch_add(1, Ordering::Relaxed);
                Ok(s_stream)
            })
        });

    let sender_hooks = SenderAdaptiveHooks {
        link_class: LinkClass::WiredEthernet1G,
        max_connections: 3,
        baseline_rtt_ms: 1,
        max_pending_acks: 1,
        eval_interval: Duration::from_millis(2),
        hold_duration: Duration::from_millis(5),
        dial_stream: Some(dial_fn),
        on_active_conns_changed: None,
        ignore_cpu_pressure: true,
    };

    let receiver_hooks = ReceiverAdaptiveHooks {
        extra_data_rx: extra_rx,
        on_active_conns_changed: None,
    };

    let sender_cfg = SenderConfig {
        chunk_size: 256 * 1024,
        link_speed_bps: 500_000_000,
        compression_level: 1,
        enable_compression: false,
        corrupt_segment_once: None,
        offer_id: None,
        is_clipboard: false,
    };

    let receiver_cfg = ReceiverConfig {
        untrusted_quarantine: false,
        collision_policy: CollisionPolicy::AutoRename,
        reserve_bytes: 10 * 1024 * 1024,
        durability: DurabilityMode::Safe,
        abort_after_committed_segments: None,
        offer_gate: None,
    };

    let recv_task = tokio::spawn(run_receiver_session_adaptive(
        c_recv,
        vec![d_recv0],
        storage_provider,
        journal,
        dst_temp.path().to_path_buf(),
        [77u8; 16],
        Arc::new(TransferTelemetry::new()),
        receiver_cfg,
        Some(receiver_hooks),
    ));

    let send_task = tokio::spawn(run_sender_session_adaptive(
        c_send,
        vec![d_send0],
        scan_result,
        source_reader,
        [77u8; 16],
        Arc::new(TransferTelemetry::new()),
        sender_cfg,
        Some(sender_hooks),
    ));

    let (send_res, recv_res) = tokio::join!(send_task, recv_task);
    let send_out = send_res.unwrap().expect("adaptive sender must succeed");
    let recv_out = recv_res.unwrap().expect("adaptive receiver must succeed");
    assert_eq!(send_out.bytes_transferred, 64 * 1024 * 1024);
    assert_eq!(recv_out.bytes_transferred, 64 * 1024 * 1024);
    assert!(
        dialed_count.load(Ordering::Relaxed) >= 1 && send_out.streams_peak >= 2,
        "expected adaptive controller to scale up >= 2 streams (dialed={}, peak={})",
        dialed_count.load(Ordering::Relaxed),
        send_out.streams_peak
    );
    assert!(recv_out.streams_peak >= 2);

    let received_root = dst_temp.path().join(src_temp.path().file_name().unwrap());
    verify_directories_match(src_temp.path(), &received_root);
}

#[tokio::test]
async fn test_same_transfer_case_insensitive_collision_auto_rename() {
    let src_tmp = TempDir::new().unwrap();
    let dst_tmp = TempDir::new().unwrap();

    let bundle_dir = src_tmp.path().join("case_bundle");
    std::fs::create_dir_all(&bundle_dir).unwrap();
    std::fs::write(bundle_dir.join("A.txt"), b"PAYLOAD_UPPERCASE_A").unwrap();
    std::fs::write(bundle_dir.join("a.txt"), b"PAYLOAD_LOWERCASE_a").unwrap();

    // If the host filesystem itself is case-insensitive, both writes hit one file;
    // only run the dual-file assertion when the source FS can hold both names.
    if std::fs::read_dir(&bundle_dir).unwrap().count() < 2 {
        return;
    }

    let scan_result = SourceScanner::scan(&[bundle_dir]).unwrap();
    // 1 directory entry (`case_bundle`) + 2 file entries (`A.txt` and `a.txt`).
    assert_eq!(scan_result.entries.len(), 3);
    let source_reader = Arc::new(SourceReader::new(&scan_result));

    // Simulate a Windows/macOS case-insensitive, normalization-insensitive destination.
    let mut simulated_caps = LocalDirStorageProvider::open(dst_tmp.path())
        .unwrap()
        .fs_caps();
    simulated_caps.case_sensitive = false;
    simulated_caps.normalization_insensitive = true;
    let storage_provider = Arc::new(
        LocalDirStorageProvider::open(dst_tmp.path())
            .unwrap()
            .with_fs_caps(simulated_caps),
    );

    let journal_path = dst_tmp.path().join(".peerbolt.journal");
    let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
    let sender_peer_id = [0x55u8; 16];

    let (c_send, c_recv) = create_stream_pair(512 * 1024);
    let (d_send0, d_recv0) = create_stream_pair(1024 * 1024);

    let rx_tel = Arc::new(TransferTelemetry::new());
    let tx_tel = Arc::new(TransferTelemetry::new());

    let rx_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d_recv0],
        storage_provider,
        journal,
        dst_tmp.path().to_path_buf(),
        sender_peer_id,
        rx_tel,
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));

    let tx_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d_send0],
        scan_result,
        source_reader,
        sender_peer_id,
        tx_tel,
        SenderConfig::default(),
    ));

    let (rx_res, tx_res) = tokio::join!(rx_task, tx_task);
    let rx_out = rx_res.unwrap().unwrap();
    let _tx_out = tx_res.unwrap().unwrap();
    assert_eq!(rx_out.files_transferred, 2);

    let recv_dir = dst_tmp.path().join("case_bundle");
    let mut received_files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&recv_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let data = std::fs::read(e.path()).unwrap();
            (name, data)
        })
        .collect();
    received_files.sort_by(|a, b| a.0.cmp(&b.0));

    assert_eq!(
        received_files.len(),
        2,
        "Expected 2 distinct files after case-insensitive collision auto-rename, got: {:?}",
        received_files.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
    assert!(
        received_files.iter().any(|(n, _)| n.contains("(1)")),
        "Expected one colliding file to be auto-renamed with (1): {:?}",
        received_files.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
    let mut payloads: Vec<Vec<u8>> = received_files.into_iter().map(|(_, d)| d).collect();
    payloads.sort();
    assert_eq!(
        payloads,
        vec![
            b"PAYLOAD_LOWERCASE_a".to_vec(),
            b"PAYLOAD_UPPERCASE_A".to_vec()
        ]
    );
}

#[tokio::test]
async fn test_preflight_margin_and_batched_nested_tree_e2_d1() {
    use pb_transfer::{compute_preflight_required_bytes, DeviceMemoryTier};

    // E2: Free-space safety margin = max(reserve_bytes, 100 MiB, 1% of volume)
    let mib = 1024 * 1024;
    let gib = 1024 * mib;
    assert_eq!(
        compute_preflight_required_bytes(50 * mib, 10 * mib, Some(4 * gib)),
        150 * mib,
        "100 MiB floor beats 1% of 4 GiB (40.96 MiB) and 10 MiB reserve"
    );
    assert_eq!(
        compute_preflight_required_bytes(50 * mib, 100 * mib, Some(100 * gib)),
        50 * mib + gib,
        "1% of 100 GiB (1 GiB) beats 100 MiB floor"
    );
    assert_eq!(
        compute_preflight_required_bytes(50 * mib, 256 * mib, Some(10 * gib)),
        306 * mib,
        "explicit 256 MiB reserve beats 100 MiB and 1% of 10 GiB"
    );

    // E2: Device-tier max_entries bounds
    assert_eq!(DeviceMemoryTier::Mobile.max_offer_entries(), 1_000_000);
    assert_eq!(DeviceMemoryTier::Desktop.max_offer_entries(), 10_000_000);

    // D1: Batched multi-directory + mixed small/segmented tree completes cleanly
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    for d in 0..12 {
        let sub = src_temp.path().join(format!("dir_{d:02}/nested"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..8 {
            let p = sub.join(format!("item_{f:02}.txt"));
            std::fs::write(&p, format!("folder {d} file {f} payload\n").repeat(64)).unwrap();
        }
    }
    let big_file = src_temp.path().join("dir_00/nested/large_2mb.bin");
    std::fs::write(&big_file, vec![0x3Cu8; 2 * 1024 * 1024]).unwrap();

    let scan_result = SourceScanner::scan(&[src_temp.path().to_path_buf()]).unwrap();
    let expected_files = scan_result
        .entries
        .iter()
        .filter(|e| e.kind == pb_proto::messages::EntryKind::File)
        .count() as u64;
    let expected_bytes = scan_result.summary.bytes_est;
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_temp.path()).unwrap());
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&journal_temp.path().join("batched.journal")).unwrap(),
    ));

    let (c_send, c_recv) = create_stream_pair(512 * 1024);
    let (d_send, d_recv) = create_stream_pair(512 * 1024);
    let sender_peer_id = [0x5Au8; 16];

    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d_recv],
        storage_provider,
        journal,
        dst_temp.path().to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
            reserve_bytes: 100 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));

    let send_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d_send],
        scan_result,
        source_reader,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig::default(),
    ));

    let (send_res, recv_res) = tokio::join!(send_task, recv_task);
    let s_out = send_res.unwrap().unwrap();
    let r_out = recv_res.unwrap().unwrap();
    assert_eq!(s_out.files_transferred, expected_files);
    assert_eq!(r_out.files_transferred, expected_files);
    assert_eq!(r_out.bytes_transferred, expected_bytes);
}

#[tokio::test]
async fn test_receiver_rejects_manifest_exceeding_final_offer_bytes_e2() {
    use pb_proto::frame::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
    use pb_proto::messages::{
        Entry, EntryKind, Lane, ManifestPagePayload, Offer, OfferFeatures, OfferReply, OfferSummary,
    };

    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();
    let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_temp.path()).unwrap());
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&journal_temp.path().join("cap.journal")).unwrap(),
    ));

    let (mut c_send, c_recv) = create_stream_pair(256 * 1024);
    let (_d_send, d_recv) = create_stream_pair(256 * 1024);

    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d_recv],
        storage_provider,
        journal,
        dst_temp.path().to_path_buf(),
        [0x77u8; 16],
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
            reserve_bytes: 100 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));

    // Malicious sender declares 100 bytes in final Offer, then sends a 10 KiB entry in ManifestPage
    let offer = Offer {
        offer_id: [1u8; 16],
        summary: OfferSummary {
            root_names: vec!["tiny.bin".into()],
            files_est: 1,
            dirs_est: 0,
            bytes_est: 100,
            estimate_final: true,
            has_executables_hint: false,
        },
        features: OfferFeatures {
            zstd: false,
            ..OfferFeatures::default()
        },
    };
    c_send
        .send_cbor(FrameType::Offer, 0, 0, &offer)
        .await
        .unwrap();
    let (hdr, reply): (FrameHeader, OfferReply) = c_send.recv_cbor().await.unwrap().unwrap();
    assert_eq!(hdr.ty, FrameType::OfferReply);
    assert!(reply.accept);

    let page = ManifestPagePayload {
        page_no: 0,
        entries: vec![Entry {
            id: 1,
            kind: EntryKind::File,
            path: "tiny.bin".into(),
            size: 10_240,
            mtime_ns: 1_700_000_000_000_000_000,
            mode_flags: 0,
            lane: Lane::Pack,
        }],
        packs: vec![],
    };
    let encoded = pb_proto::encode_cbor(&page).unwrap();
    let page_hdr = FrameHeader {
        ty: FrameType::ManifestPage,
        flags: FrameFlags::empty(),
        unit_id: 0,
        offset: 0,
        len: encoded.len() as u32,
    };
    c_send.send_frame(&page_hdr, &encoded).await.unwrap();

    let err = recv_task.await.unwrap().unwrap_err();
    assert!(
        matches!(err, pb_transfer::TransferError::Wire(WireErrorCode::Limit)),
        "expected WireErrorCode::Limit on manifest byte inflation, got: {err:?}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn test_end_to_end_scoped_storage_provider_zero_copy_transfer() {
    use pb_storage::scoped::{
        ScopedOpenedSink, ScopedPartialEntry, ScopedStorageBackend, ScopedStorageProvider,
    };
    use pb_storage::sink::{FileMetadataLite, StorageProvider};
    use std::collections::HashMap;
    use std::os::unix::io::IntoRawFd;
    use std::path::PathBuf;
    use std::sync::Mutex as StdMutex;

    struct TempScopedBackend {
        root: PathBuf,
        tokens: StdMutex<HashMap<String, (PathBuf, PathBuf)>>,
        next_id: StdMutex<u64>,
    }

    impl ScopedStorageBackend for TempScopedBackend {
        fn free_space(&self, _root_uri: &str) -> Result<u64, pb_storage::StorageError> {
            Ok(16 * 1024 * 1024 * 1024)
        }
        fn total_space(&self, _root_uri: &str) -> Result<u64, pb_storage::StorageError> {
            Ok(64 * 1024 * 1024 * 1024)
        }
        fn ensure_dir(
            &self,
            _root_uri: &str,
            rel_dir: &str,
        ) -> Result<(), pb_storage::StorageError> {
            std::fs::create_dir_all(self.root.join(rel_dir))?;
            Ok(())
        }
        fn file_metadata(
            &self,
            _root_uri: &str,
            rel_path: &str,
        ) -> Result<Option<FileMetadataLite>, pb_storage::StorageError> {
            match std::fs::metadata(self.root.join(rel_path)) {
                Ok(m) => Ok(Some(FileMetadataLite {
                    is_file: m.is_file(),
                    len: m.len(),
                    modified: m.modified().ok(),
                })),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(pb_storage::StorageError::Io(e)),
            }
        }
        fn open_existing_part_fd(
            &self,
            _root_uri: &str,
            rel_part_path: &str,
        ) -> Result<Option<i32>, pb_storage::StorageError> {
            match std::fs::File::open(self.root.join(rel_part_path)) {
                Ok(f) => Ok(Some(f.into_raw_fd())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(pb_storage::StorageError::Io(e)),
            }
        }
        fn open_sink_fd(
            &self,
            _root_uri: &str,
            rel_path: &str,
            size: u64,
            resume: bool,
        ) -> Result<ScopedOpenedSink, pb_storage::StorageError> {
            let final_p = self.root.join(rel_path);
            let part_p = self.root.join(format!("{rel_path}.pbpart"));
            if let Some(parent) = part_p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true).create(true);
            if !resume {
                opts.truncate(true);
            }
            let file = opts.open(&part_p)?;
            if !resume && size > 0 {
                let _ = file.set_len(size);
            }
            let fd = file.into_raw_fd();
            let mut g = self.next_id.lock().unwrap();
            let tok = format!("scoped-tok-{}", *g);
            *g += 1;
            self.tokens
                .lock()
                .unwrap()
                .insert(tok.clone(), (part_p, final_p));
            Ok(ScopedOpenedSink { fd, token: tok })
        }
        fn finalize_sink(
            &self,
            token: &str,
            _mtime_ns: Option<i64>,
        ) -> Result<String, pb_storage::StorageError> {
            let (part_p, final_p) =
                self.tokens.lock().unwrap().remove(token).ok_or_else(|| {
                    pb_storage::StorageError::Io(std::io::Error::other("bad token"))
                })?;
            std::fs::rename(&part_p, &final_p)?;
            Ok(final_p.to_string_lossy().into_owned())
        }
        fn abort_sink(
            &self,
            token: &str,
            keep_partial: bool,
        ) -> Result<(), pb_storage::StorageError> {
            if let Some((part_p, _)) = self.tokens.lock().unwrap().remove(token) {
                if !keep_partial {
                    let _ = std::fs::remove_file(part_p);
                }
            }
            Ok(())
        }
        fn list_partials(
            &self,
            _root_uri: &str,
        ) -> Result<Vec<ScopedPartialEntry>, pb_storage::StorageError> {
            Ok(Vec::new())
        }
        fn delete_partial(
            &self,
            _root_uri: &str,
            _part_name: &str,
        ) -> Result<(), pb_storage::StorageError> {
            Ok(())
        }
    }

    let make_pair = || {
        let (a, b) = duplex(1024 * 1024);
        let (sa, sb) = create_record_session_pair();
        (
            FramedRecordStream::new(a, sa),
            FramedRecordStream::new(b, sb),
        )
    };

    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let journal_dir = tempfile::tempdir().unwrap();

    // Mixed large file (5 MiB, multi-segment) + nested small files (pack lane)
    let large_data: Vec<u8> = (0..(5 * 1024 * 1024))
        .map(|i| ((i * 31) & 0xFF) as u8)
        .collect();
    std::fs::write(src_dir.path().join("video.bin"), &large_data).unwrap();
    std::fs::create_dir_all(src_dir.path().join("docs/notes")).unwrap();
    std::fs::write(src_dir.path().join("docs/notes/a.txt"), b"scoped-small-a").unwrap();
    std::fs::write(src_dir.path().join("docs/notes/b.txt"), b"scoped-small-b").unwrap();

    let scan = SourceScanner::scan(&[
        src_dir.path().join("video.bin"),
        src_dir.path().join("docs"),
    ])
    .unwrap();
    let reader = Arc::new(SourceReader::new(&scan));

    let (s_ctrl, r_ctrl) = make_pair();
    let (s_d1, r_d1) = make_pair();
    let (s_d2, r_d2) = make_pair();

    let backend = Arc::new(TempScopedBackend {
        root: dst_dir.path().to_path_buf(),
        tokens: StdMutex::new(HashMap::new()),
        next_id: StdMutex::new(1),
    });
    let provider: Arc<dyn StorageProvider> = Arc::new(ScopedStorageProvider::new(
        "mediastore://Download/PeerBolt".to_string(),
        backend,
    ));
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&journal_dir.path().join("scoped.peerbolt.journal")).unwrap(),
    ));

    let s_telem = Arc::new(TransferTelemetry::new());
    let r_telem = Arc::new(TransferTelemetry::new());

    let sender_task = tokio::spawn(run_sender_session(
        s_ctrl,
        vec![s_d1, s_d2],
        scan,
        reader,
        [0x42; 16],
        s_telem,
        SenderConfig::default(),
    ));
    let receiver_task = tokio::spawn(run_receiver_session(
        r_ctrl,
        vec![r_d1, r_d2],
        provider,
        journal,
        PathBuf::from("mediastore://Download/PeerBolt"),
        [0x55; 16],
        r_telem,
        ReceiverConfig::default(),
    ));

    let (s_out, r_out) = tokio::try_join!(sender_task, receiver_task).unwrap();
    let _ = s_out.unwrap();
    let r_out = r_out.unwrap();

    assert_eq!(r_out.failures, 0);
    assert_eq!(
        std::fs::read(dst_dir.path().join("video.bin")).unwrap(),
        large_data
    );
    assert_eq!(
        std::fs::read(dst_dir.path().join("docs/notes/a.txt")).unwrap(),
        b"scoped-small-a"
    );
    assert_eq!(
        std::fs::read(dst_dir.path().join("docs/notes/b.txt")).unwrap(),
        b"scoped-small-b"
    );
    // Ensure .peerbolt.journal never leaked into the public MediaStore directory
    assert!(!dst_dir.path().join(".peerbolt.journal").exists());
}

struct QuotaOverrideStorageProvider {
    inner: LocalDirStorageProvider,
    free_bytes: std::sync::atomic::AtomicU64,
    total_bytes: u64,
}

impl QuotaOverrideStorageProvider {
    fn new(inner: LocalDirStorageProvider, free_bytes: u64, total_bytes: u64) -> Self {
        Self {
            inner,
            free_bytes: std::sync::atomic::AtomicU64::new(free_bytes),
            total_bytes,
        }
    }

    fn set_free_bytes(&self, free_bytes: u64) {
        self.free_bytes
            .store(free_bytes, std::sync::atomic::Ordering::SeqCst);
    }
}

impl pb_storage::StorageProvider for QuotaOverrideStorageProvider {
    fn fs_caps(&self) -> pb_proto::messages::FsCaps {
        self.inner.fs_caps()
    }

    fn free_space(&self) -> Result<u64, pb_storage::StorageError> {
        Ok(self.free_bytes.load(std::sync::atomic::Ordering::SeqCst))
    }

    fn total_space(&self) -> Result<u64, pb_storage::StorageError> {
        Ok(self.total_bytes)
    }

    fn create_dir_all(&self, rel: &std::path::Path) -> Result<(), pb_storage::StorageError> {
        self.inner.create_dir_all(rel)
    }

    fn reject_symlink_components(
        &self,
        rel: &std::path::Path,
    ) -> Result<(), pb_storage::StorageError> {
        self.inner.reject_symlink_components(rel)
    }

    fn path_exists(&self, rel: &std::path::Path) -> bool {
        self.inner.path_exists(rel)
    }

    fn file_metadata(
        &self,
        rel: &std::path::Path,
    ) -> std::io::Result<pb_storage::FileMetadataLite> {
        self.inner.file_metadata(rel)
    }

    fn open_existing_file(&self, rel: &std::path::Path) -> std::io::Result<std::fs::File> {
        self.inner.open_existing_file(rel)
    }

    fn create_sink(
        &self,
        safe_rel_path: &pb_storage::SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn pb_storage::FileSink>, pb_storage::StorageError> {
        self.inner
            .create_sink(safe_rel_path, size, resume, durability)
    }

    fn supports_pack_boundary_sync(&self) -> bool {
        self.inner.supports_pack_boundary_sync()
    }

    fn sync_pack_boundary(&self) -> Result<(), pb_storage::StorageError> {
        self.inner.sync_pack_boundary()
    }
}

#[tokio::test]
async fn test_resume_preallocated_pbpart_succeeds_when_free_space_below_file_size() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    // 24 MiB file = 3 x 8 MiB segments
    let mib = 1024 * 1024u64;
    let file_size = (24 * mib) as usize;
    let mut payload = vec![0u8; file_size];
    for (i, b) in payload.iter_mut().enumerate() {
        *b = ((i * 31 + 17) & 0xFF) as u8;
    }
    let src_file = src_temp.path().join("huge_archive.bin");
    std::fs::write(&src_file, &payload).unwrap();

    let scan1 = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
    let reader1 = Arc::new(SourceReader::new(&scan1));
    let local_prov = LocalDirStorageProvider::open(dst_temp.path()).unwrap();
    // 1 GiB volume => 100 MiB safety margin. Start with 150 MiB free so attempt 1 passes.
    let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
        local_prov,
        150 * mib,
        1024 * mib,
    ));
    let journal_path = journal_temp.path().join("resume_space.journal");
    let sender_peer_id = [0x91u8; 16];

    // Attempt 1: commit 1 segment (8 MiB), leaving the full 24 MiB preallocated .pbpart on disk.
    {
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: Some(1),
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan1,
            reader1,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (_s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::Cancelled)
        ));
    }

    assert!(dst_temp.path().join("huge_archive.bin.pbpart").exists());

    // Attempt 2: simulate free space now strictly BELOW the 24 MiB file size (10 MiB free vs 24 MiB file + 100 MiB margin).
    quota_prov.set_free_bytes(10 * mib);

    let scan2 = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
    let reader2 = Arc::new(SourceReader::new(&scan2));
    let journal2 = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
    let (c_send, c_recv) = create_stream_pair(512 * 1024);
    let (d_send, d_recv) = create_stream_pair(512 * 1024);

    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d_recv],
        quota_prov.clone(),
        journal2,
        dst_temp.path().to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
            reserve_bytes: 0,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d_send],
        scan2,
        reader2,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig::default(),
    ));
    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    let _s_out = s_res.unwrap().unwrap();
    let r_out = r_res.unwrap().unwrap();
    assert_eq!(r_out.files_transferred, 1);
    assert!(r_out.resumed_bytes >= 8 * mib);

    let received = std::fs::read(dst_temp.path().join("huge_archive.bin")).unwrap();
    assert_eq!(received.len(), payload.len());
    assert_eq!(blake3::hash(&received), blake3::hash(&payload));
}

#[tokio::test]
async fn test_preflight_nospace_fast_fails_new_offer_and_propagates_manifest_nospace() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let mib = 1024 * 1024u64;
    let src_file = src_temp.path().join("new_16mb.bin");
    std::fs::write(&src_file, vec![0xABu8; (16 * mib) as usize]).unwrap();
    let sender_peer_id = [0x92u8; 16];

    // 1. Brand-new transfer (empty journal, AutoRename): fast-fails at OfferReply with NoSpace.
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
            LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
            50 * mib,
            1024 * mib,
        ));
        let journal = Arc::new(Mutex::new(
            Journal::open_or_create(&journal_temp.path().join("empty.journal")).unwrap(),
        ));
        let (c_send, c_recv) = create_stream_pair(256 * 1024);
        let (d_send, d_recv) = create_stream_pair(256 * 1024);

        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov,
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::NoSpace { .. })
        ));
        assert!(matches!(
            s_res.unwrap(),
            Err(pb_transfer::TransferError::OfferRejected(Some(
                pb_proto::WireErrorCode::NoSpace
            )))
        ));
    }

    // 2. Skip policy enters ManifestPage; non-existing 16 MiB file exceeds 50 MiB free (100 MiB margin),
    //    so receiver sends FrameType::Error(NoSpace), sender gets Wire(NoSpace), and no .pbpart leaks.
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
            LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
            50 * mib,
            1024 * mib,
        ));
        let journal = Arc::new(Mutex::new(
            Journal::open_or_create(&journal_temp.path().join("skip.journal")).unwrap(),
        ));
        let (c_send, c_recv) = create_stream_pair(256 * 1024);
        let (d_send, d_recv) = create_stream_pair(256 * 1024);

        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov,
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::Skip,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::NoSpace { .. })
        ));
        assert!(matches!(
            s_res.unwrap(),
            Err(pb_transfer::TransferError::Wire(
                pb_proto::WireErrorCode::NoSpace
            ))
        ));
        assert!(!dst_temp.path().join("new_16mb.bin.pbpart").exists());
    }
}

struct DelayedReorderFileSink {
    inner: Box<dyn pb_storage::FileSink>,
    pending: std::sync::Mutex<std::collections::BTreeMap<u64, Vec<u8>>>,
    hold_until_count: usize,
    buffered_writes: Arc<std::sync::atomic::AtomicUsize>,
    flush_calls: Arc<std::sync::atomic::AtomicUsize>,
    sync_committed_calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl DelayedReorderFileSink {
    fn drain_pending(&self) -> Result<Vec<(u64, usize)>, pb_storage::StorageError> {
        let mut guard = self.pending.lock().unwrap();
        let mut written = Vec::with_capacity(guard.len());
        while let Some((off, data)) = guard.pop_first() {
            written.extend(self.inner.write_at_tracked(off, &data)?);
        }
        written.extend(self.inner.flush_buffered_tracked()?);
        Ok(written)
    }
}

impl pb_storage::FileSink for DelayedReorderFileSink {
    fn write_at(&self, offset: u64, buf: &[u8]) -> Result<(), pb_storage::StorageError> {
        let _ = self.write_at_tracked(offset, buf)?;
        Ok(())
    }

    fn write_at_tracked(
        &self,
        offset: u64,
        buf: &[u8],
    ) -> Result<Vec<(u64, usize)>, pb_storage::StorageError> {
        let mut guard = self.pending.lock().unwrap();
        guard.insert(offset, buf.to_vec());
        if guard.len() < self.hold_until_count {
            self.buffered_writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return Ok(Vec::new());
        }
        let mut written = Vec::with_capacity(guard.len());
        while let Some((off, data)) = guard.pop_first() {
            written.extend(self.inner.write_at_tracked(off, &data)?);
        }
        Ok(written)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, pb_storage::StorageError> {
        let _ = self.drain_pending()?;
        self.inner.read_at(offset, buf)
    }

    fn flush_buffered_tracked(&self) -> Result<Vec<(u64, usize)>, pb_storage::StorageError> {
        self.flush_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.drain_pending()
    }

    fn sync_committed_data(&self) -> Result<(), pb_storage::StorageError> {
        self.sync_committed_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.sync_committed_data()
    }

    fn sync_data(&self) -> Result<(), pb_storage::StorageError> {
        let _ = self.drain_pending()?;
        self.inner.sync_data()
    }

    fn finalize(
        self: Box<Self>,
        mtime_ns: Option<i64>,
        untrusted_quarantine: bool,
    ) -> Result<std::path::PathBuf, pb_storage::StorageError> {
        let _ = self.drain_pending()?;
        self.inner.finalize(mtime_ns, untrusted_quarantine)
    }

    fn abort(self: Box<Self>, keep_partial: bool) -> Result<(), pb_storage::StorageError> {
        if keep_partial {
            let _ = self.drain_pending();
        }
        self.inner.abort(keep_partial)
    }
}

struct ReorderingStorageProvider {
    inner: LocalDirStorageProvider,
    hold_until_count: usize,
    buffered_writes: Arc<std::sync::atomic::AtomicUsize>,
    flush_calls: Arc<std::sync::atomic::AtomicUsize>,
    sync_committed_calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl pb_storage::StorageProvider for ReorderingStorageProvider {
    fn fs_caps(&self) -> pb_proto::messages::FsCaps {
        self.inner.fs_caps()
    }

    fn free_space(&self) -> Result<u64, pb_storage::StorageError> {
        self.inner.free_space()
    }

    fn total_space(&self) -> Result<u64, pb_storage::StorageError> {
        self.inner.total_space()
    }

    fn create_dir_all(&self, rel: &std::path::Path) -> Result<(), pb_storage::StorageError> {
        self.inner.create_dir_all(rel)
    }

    fn reject_symlink_components(
        &self,
        rel: &std::path::Path,
    ) -> Result<(), pb_storage::StorageError> {
        self.inner.reject_symlink_components(rel)
    }

    fn path_exists(&self, rel: &std::path::Path) -> bool {
        self.inner.path_exists(rel)
    }

    fn file_metadata(
        &self,
        rel: &std::path::Path,
    ) -> std::io::Result<pb_storage::FileMetadataLite> {
        self.inner.file_metadata(rel)
    }

    fn open_existing_file(&self, rel: &std::path::Path) -> std::io::Result<std::fs::File> {
        self.inner.open_existing_file(rel)
    }

    fn create_sink(
        &self,
        safe_rel_path: &pb_storage::SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn pb_storage::FileSink>, pb_storage::StorageError> {
        let inner = self
            .inner
            .create_sink(safe_rel_path, size, resume, durability)?;
        Ok(Box::new(DelayedReorderFileSink {
            inner,
            pending: std::sync::Mutex::new(std::collections::BTreeMap::new()),
            hold_until_count: self.hold_until_count,
            buffered_writes: Arc::clone(&self.buffered_writes),
            flush_calls: Arc::clone(&self.flush_calls),
            sync_committed_calls: Arc::clone(&self.sync_committed_calls),
        }))
    }
}

#[tokio::test]
async fn test_deferred_seg_journal_with_reorder_buffer_crash_and_resume() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    // 32 MiB = 4 x 8 MiB segments across 2 parallel streams
    let mib = 1024 * 1024usize;
    let mut payload = vec![0u8; 32 * mib];
    for (i, b) in payload.iter_mut().enumerate() {
        *b = ((i * 73 + 11) & 0xFF) as u8;
    }
    let src_file = src_temp.path().join("reordered_32mb.bin");
    std::fs::write(&src_file, &payload).unwrap();

    let buffered_writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let flush_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let sync_committed_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let reorder_prov = Arc::new(ReorderingStorageProvider {
        inner: LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
        hold_until_count: 2,
        buffered_writes: Arc::clone(&buffered_writes),
        flush_calls: Arc::clone(&flush_calls),
        sync_committed_calls: Arc::clone(&sync_committed_calls),
    });
    let journal_path = journal_temp.path().join("deferred_reorder.journal");
    let sender_peer_id = [0xA1u8; 16];

    // Attempt 1: abort after 1 committed segment while that segment is held in the reorder buffer.
    // Forced flush must drain the buffer before journaling SegDone.
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d1_send, d1_recv) = create_stream_pair(512 * 1024);
        let (d2_send, d2_recv) = create_stream_pair(512 * 1024);

        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d1_recv, d2_recv],
            reorder_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: Some(1),
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d1_send, d2_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (_s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::Cancelled)
        ));
    }

    assert!(
        buffered_writes.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "expected at least one segment buffered in reorder queue"
    );
    assert!(
        flush_calls.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "expected forced flush to drain buffered reorder queue before journaling"
    );

    // Attempt 2: resume from journal + .pbpart with reorder buffer active and verify exact BLAKE3.
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d1_send, d1_recv) = create_stream_pair(512 * 1024);
        let (d2_send, d2_recv) = create_stream_pair(512 * 1024);

        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d1_recv, d2_recv],
            reorder_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d1_send, d2_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        let _s_out = s_res.unwrap().unwrap();
        let r_out = r_res.unwrap().unwrap();
        assert_eq!(r_out.files_transferred, 1);
        assert!(r_out.resumed_bytes >= 8 * mib as u64);
    }

    assert!(
        sync_committed_calls.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "expected sync_committed_data to be exercised on Safe durability flush"
    );
    let received = std::fs::read(dst_temp.path().join("reordered_32mb.bin")).unwrap();
    assert_eq!(received.len(), payload.len());
    assert_eq!(blake3::hash(&received), blake3::hash(&payload));
}

#[cfg(unix)]
#[tokio::test]
async fn test_resume_sparse_pbpart_credits_only_allocated_blocks() {
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;

    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let mib = 1024 * 1024u64;
    let file_size = (24 * mib) as usize;
    let mut payload = vec![0u8; file_size];
    for (i, b) in payload.iter_mut().enumerate() {
        *b = ((i * 19 + 5) & 0xFF) as u8;
    }
    let src_file = src_temp.path().join("sparse_resume.bin");
    std::fs::write(&src_file, &payload).unwrap();

    let journal_path = journal_temp.path().join("sparse_resume.journal");
    let sender_peer_id = [0xA2u8; 16];
    let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
        LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
        200 * mib,
        1024 * mib,
    ));

    // Attempt 1: commit 1 segment (8 MiB)
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: Some(1),
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (_s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::Cancelled)
        ));
    }

    // Rewrite .pbpart as a true sparse file (simulating exFAT/FUSE set_len fallback):
    // copy only the written first 8 MiB, leaving the remaining 16 MiB unallocated.
    let part_path = dst_temp.path().join("sparse_resume.bin.pbpart");
    let existing = std::fs::read(&part_path).unwrap();
    std::fs::remove_file(&part_path).unwrap();
    {
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part_path)
            .unwrap();
        f.write_all(&existing[..(8 * mib) as usize]).unwrap();
        f.set_len(24 * mib).unwrap();
        f.sync_all().unwrap();
    }
    let allocated = std::fs::metadata(&part_path)
        .unwrap()
        .blocks()
        .saturating_mul(512);
    assert!(
        allocated < 16 * mib,
        "expected sparse .pbpart allocated blocks < 16 MiB, got {allocated}"
    );

    // 108 MiB free (100 MiB margin + 8 MiB): must REJECT because ~16 MiB unallocated tail needs ~116 MiB.
    quota_prov.set_free_bytes(108 * mib);
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::NoSpace { .. })
        ));
        assert!(matches!(
            s_res.unwrap(),
            Err(pb_transfer::TransferError::Wire(
                pb_proto::WireErrorCode::NoSpace
            ))
        ));
        assert!(
            part_path.exists(),
            "resumable sparse .pbpart must remain intact"
        );
    }

    // 118 MiB free (still < full 24 MiB + 100 MiB margin = 124 MiB, but >= 16 MiB tail + 100 MiB margin):
    // must SUCCEED!
    quota_prov.set_free_bytes(118 * mib);
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&src_file)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        let _s_out = s_res.unwrap().unwrap();
        let r_out = r_res.unwrap().unwrap();
        assert_eq!(r_out.files_transferred, 1);
    }

    let received = std::fs::read(dst_temp.path().join("sparse_resume.bin")).unwrap();
    assert_eq!(blake3::hash(&received), blake3::hash(&payload));
}

#[tokio::test]
async fn test_preflight_skip_and_completed_folder_credit_allows_tight_free_space() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let mib = 1024 * 1024u64;
    let folder = src_temp.path().join("media_batch");
    std::fs::create_dir_all(&folder).unwrap();
    let existing_payload = vec![0x11u8; (16 * mib) as usize];
    let new_payload = vec![0x22u8; (8 * mib) as usize];
    std::fs::write(folder.join("already_there.bin"), &existing_payload).unwrap();
    std::fs::write(folder.join("new_file.bin"), &new_payload).unwrap();

    // Destination already has `media_batch/already_there.bin`
    let dst_folder = dst_temp.path().join("media_batch");
    std::fs::create_dir_all(&dst_folder).unwrap();
    std::fs::write(dst_folder.join("already_there.bin"), &existing_payload).unwrap();

    // 110 MiB free fits new_file (8 MiB) + 100 MiB margin (108 MiB), NOT total 24 MiB + 100 MiB (124 MiB).
    let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
        LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
        110 * mib,
        1024 * mib,
    ));
    let scan = SourceScanner::scan(&[folder]).unwrap();
    let reader = Arc::new(SourceReader::new(&scan));
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&journal_temp.path().join("skip_credit.journal")).unwrap(),
    ));
    let sender_peer_id = [0xA3u8; 16];
    let (c_send, c_recv) = create_stream_pair(512 * 1024);
    let (d_send, d_recv) = create_stream_pair(512 * 1024);

    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d_recv],
        quota_prov,
        journal,
        dst_temp.path().to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: pb_proto::messages::CollisionPolicy::Skip,
            reserve_bytes: 0,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d_send],
        scan,
        reader,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig::default(),
    ));
    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    let _s_out = s_res.unwrap().unwrap();
    let r_out = r_res.unwrap().unwrap();
    assert_eq!(r_out.files_transferred, 1);

    let got_new = std::fs::read(dst_folder.join("new_file.bin")).unwrap();
    assert_eq!(blake3::hash(&got_new), blake3::hash(&new_payload));
}

#[tokio::test]
async fn test_manifest_nospace_aborts_new_sinks_but_preserves_resumed_pbpart() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let mib = 1024 * 1024u64;
    let f1 = src_temp.path().join("01_resumed.bin");
    let f2 = src_temp.path().join("02_new.bin");
    let f3 = src_temp.path().join("03_too_big.bin");
    std::fs::write(&f1, vec![0x33u8; (16 * mib) as usize]).unwrap();
    std::fs::write(&f2, vec![0x44u8; (8 * mib) as usize]).unwrap();
    std::fs::write(&f3, vec![0x55u8; (16 * mib) as usize]).unwrap();

    let journal_path = journal_temp.path().join("isolation.journal");
    let sender_peer_id = [0xA4u8; 16];
    let quota_prov = Arc::new(QuotaOverrideStorageProvider::new(
        LocalDirStorageProvider::open(dst_temp.path()).unwrap(),
        200 * mib,
        1024 * mib,
    ));

    // Attempt 1: create verified resumable 16 MiB preallocated 01_resumed.bin.pbpart
    {
        let scan = SourceScanner::scan(std::slice::from_ref(&f1)).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: Some(1),
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (_s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::Cancelled)
        ));
    }
    assert!(dst_temp.path().join("01_resumed.bin.pbpart").exists());

    // Attempt 2: 110 MiB free => 01_resumed needs 0 B, 02_new needs 8 MiB (108 <= 110),
    // 03_too_big needs +16 MiB (124 > 110) => triggers NoSpace.
    quota_prov.set_free_bytes(110 * mib);
    {
        let scan = SourceScanner::scan(&[f1, f2, f3]).unwrap();
        let reader = Arc::new(SourceReader::new(&scan));
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));
        let (c_send, c_recv) = create_stream_pair(512 * 1024);
        let (d_send, d_recv) = create_stream_pair(512 * 1024);
        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv],
            quota_prov.clone(),
            journal,
            dst_temp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: None,
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig::default(),
        ));
        let (s_res, r_res) = tokio::join!(send_task, recv_task);
        assert!(matches!(
            r_res.unwrap(),
            Err(pb_transfer::TransferError::NoSpace { .. })
        ));
        assert!(matches!(
            s_res.unwrap(),
            Err(pb_transfer::TransferError::Wire(
                pb_proto::WireErrorCode::NoSpace
            ))
        ));
    }

    // Critical invariants: resumed .pbpart preserved, newly created .pbpart deleted, oversized never created.
    assert!(
        dst_temp.path().join("01_resumed.bin.pbpart").exists(),
        "existing resumable .pbpart must never be deleted on manifest NoSpace"
    );
    assert!(
        !dst_temp.path().join("02_new.bin.pbpart").exists(),
        "newly created .pbpart from failed manifest must be cleaned up"
    );
    assert!(
        !dst_temp.path().join("03_too_big.bin.pbpart").exists(),
        "oversized file .pbpart must never be allocated"
    );
}

#[tokio::test]
async fn test_receiver_fatal_storage_error_never_swallowed_with_multiple_streams() {
    use pb_proto::messages::FsCaps;
    use pb_storage::{
        FileMetadataLite, FileSink, LocalDirStorageProvider, SafeRelativePath, StorageError,
        StorageProvider,
    };

    struct FailFinalizeOnceSink {
        inner: Box<dyn FileSink>,
        fail_finalize: bool,
    }

    impl FileSink for FailFinalizeOnceSink {
        fn write_at(&self, offset: u64, buf: &[u8]) -> Result<(), StorageError> {
            self.inner.write_at(offset, buf)
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, StorageError> {
            self.inner.read_at(offset, buf)
        }
        fn sync_data(&self) -> Result<(), StorageError> {
            self.inner.sync_data()
        }
        fn finalize(
            self: Box<Self>,
            mtime_ns: Option<i64>,
            untrusted_quarantine: bool,
        ) -> Result<std::path::PathBuf, StorageError> {
            if self.fail_finalize {
                return Err(StorageError::Io(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated permanent finalize rename failure",
                )));
            }
            self.inner.finalize(mtime_ns, untrusted_quarantine)
        }
        fn abort(self: Box<Self>, keep_partial: bool) -> Result<(), StorageError> {
            self.inner.abort(keep_partial)
        }
    }

    struct FailOneFileProvider {
        inner: LocalDirStorageProvider,
        target_name: String,
    }

    impl StorageProvider for FailOneFileProvider {
        fn fs_caps(&self) -> FsCaps {
            self.inner.fs_caps()
        }
        fn free_space(&self) -> Result<u64, StorageError> {
            self.inner.free_space()
        }
        fn total_space(&self) -> Result<u64, StorageError> {
            self.inner.total_space()
        }
        fn create_dir_all(&self, rel: &std::path::Path) -> Result<(), StorageError> {
            self.inner.create_dir_all(rel)
        }
        fn reject_symlink_components(&self, rel: &std::path::Path) -> Result<(), StorageError> {
            self.inner.reject_symlink_components(rel)
        }
        fn path_exists(&self, rel: &std::path::Path) -> bool {
            self.inner.path_exists(rel)
        }
        fn file_metadata(&self, rel: &std::path::Path) -> std::io::Result<FileMetadataLite> {
            self.inner.file_metadata(rel)
        }
        fn open_existing_file(&self, rel: &std::path::Path) -> std::io::Result<std::fs::File> {
            self.inner.open_existing_file(rel)
        }
        fn create_sink(
            &self,
            safe_rel_path: &SafeRelativePath,
            size: u64,
            resume: bool,
            durability: DurabilityMode,
        ) -> Result<Box<dyn FileSink>, StorageError> {
            let inner = self
                .inner
                .create_sink(safe_rel_path, size, resume, durability)?;
            let should_fail = safe_rel_path
                .as_path()
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == self.target_name);
            Ok(Box::new(FailFinalizeOnceSink {
                inner,
                fail_finalize: should_fail,
            }))
        }
    }

    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let j_dir = tempfile::tempdir().unwrap();

    // Two 4 MiB non-pack files over 2 concurrent data streams; file_b fails finalize().
    std::fs::write(
        src_dir.path().join("file_a.bin"),
        vec![0x11u8; 4 * 1024 * 1024],
    )
    .unwrap();
    std::fs::write(
        src_dir.path().join("file_b.bin"),
        vec![0x22u8; 4 * 1024 * 1024],
    )
    .unwrap();

    let scan = SourceScanner::scan(&[
        src_dir.path().join("file_a.bin"),
        src_dir.path().join("file_b.bin"),
    ])
    .unwrap();
    let reader = Arc::new(SourceReader::new(&scan));
    let provider = Arc::new(FailOneFileProvider {
        inner: LocalDirStorageProvider::open(dst_dir.path()).unwrap(),
        target_name: "file_b.bin".to_string(),
    });
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&j_dir.path().join("fatal_storage.journal")).unwrap(),
    ));

    let (c_send, c_recv) = create_stream_pair(1024 * 1024);
    let (d1_s, d1_r) = create_stream_pair(1024 * 1024);
    let (d2_s, d2_r) = create_stream_pair(1024 * 1024);
    let peer_id = [0x44u8; 16];

    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d1_r, d2_r],
        provider,
        journal,
        dst_dir.path().to_path_buf(),
        peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig::default(),
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d1_s, d2_s],
        scan,
        reader,
        peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig::default(),
    ));

    let (_s_res, r_res) = tokio::join!(send_task, recv_task);
    let recv_outcome = r_res.expect("receiver task should not panic");
    assert!(
        recv_outcome.is_err(),
        "Receiver must fail the session on fatal StorageError even when another stream is active"
    );
}

#[tokio::test]
async fn test_file_end_survives_single_stream_drop_without_missing_file() {
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

    struct DropAfterBytes<S> {
        inner: S,
        written: usize,
        limit: usize,
    }

    impl<S: AsyncRead + Unpin> AsyncRead for DropAfterBytes<S> {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            if self.written >= self.limit {
                return Poll::Ready(Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "simulated stream drop around FileEnd",
                )));
            }
            Pin::new(&mut self.inner).poll_read(cx, buf)
        }
    }

    impl<S: AsyncWrite + Unpin> AsyncWrite for DropAfterBytes<S> {
        fn poll_write(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            if self.written >= self.limit {
                return Poll::Ready(Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "simulated stream drop around FileEnd",
                )));
            }
            let res = Pin::new(&mut self.inner).poll_write(cx, buf);
            if let Poll::Ready(Ok(n)) = &res {
                self.written += *n;
            }
            res
        }
        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.inner).poll_flush(cx)
        }
        fn poll_shutdown(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let j_dir = tempfile::tempdir().unwrap();

    // 4 files of 4 MiB each over 2 streams; stream 0 drops right after ~4 MiB + framing
    // (the exact window around UnitCommit / FileEnd).
    let mut paths = Vec::new();
    for i in 0..4u8 {
        let p = src_dir.path().join(format!("med_{i:02}.bin"));
        std::fs::write(&p, vec![0x30u8 + i; 4 * 1024 * 1024]).unwrap();
        paths.push(p);
    }

    let scan = SourceScanner::scan(&paths).unwrap();
    let reader = Arc::new(SourceReader::new(&scan));
    let provider = Arc::new(LocalDirStorageProvider::open(dst_dir.path()).unwrap());
    let journal = Arc::new(Mutex::new(
        Journal::open_or_create(&j_dir.path().join("drop_file_end.journal")).unwrap(),
    ));

    let (c_send_raw, c_recv) = create_stream_pair(1024 * 1024);
    let (c_inner, c_sess) = c_send_raw.into_inner();
    let c_send = FramedRecordStream::new(
        DropAfterBytes {
            inner: c_inner,
            written: 0,
            limit: usize::MAX,
        },
        c_sess,
    );
    let (d1_s_raw, d1_r) = create_stream_pair(1024 * 1024);
    let (d2_s_raw, d2_r) = create_stream_pair(1024 * 1024);

    // Wrap data streams in DropAfterBytes (stream 0 drops right around first file's FileEnd;
    // stream 1 has effectively unlimited budget).
    let (d1_inner, d1_sess) = d1_s_raw.into_inner();
    let d1_s = FramedRecordStream::new(
        DropAfterBytes {
            inner: d1_inner,
            written: 0,
            limit: 4 * 1024 * 1024 + 8192,
        },
        d1_sess,
    );
    let (d2_inner, d2_sess) = d2_s_raw.into_inner();
    let d2_s = FramedRecordStream::new(
        DropAfterBytes {
            inner: d2_inner,
            written: 0,
            limit: usize::MAX,
        },
        d2_sess,
    );

    let peer_id = [0x55u8; 16];
    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        vec![d1_r, d2_r],
        provider,
        journal,
        dst_dir.path().to_path_buf(),
        peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig::default(),
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        vec![d1_s, d2_s],
        scan,
        reader,
        peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig {
            enable_compression: false,
            link_speed_bps: 10_000_000_000,
            ..SenderConfig::default()
        },
    ));

    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    s_res.unwrap().expect("sender should survive stream 0 drop");
    r_res
        .unwrap()
        .expect("receiver should complete all 4 files");

    for i in 0..4u8 {
        let out = dst_dir.path().join(format!("med_{i:02}.bin"));
        assert!(out.exists(), "missing finalized file {}", out.display());
        assert_eq!(std::fs::metadata(&out).unwrap().len(), 4 * 1024 * 1024);
    }
}

#[tokio::test]
async fn test_resume_100_percent_segments_before_file_end_finalizes_cleanly() {
    let src_temp = TempDir::new().unwrap();
    let dst_temp = TempDir::new().unwrap();
    let journal_temp = TempDir::new().unwrap();

    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 16 MiB file (exactly 2 segments of 8 MiB each)
    let file_size: usize = 16 * 1024 * 1024;
    let large_path = src_dir.join("resumed_full_16mb.dat");
    let mut large_file = File::create(&large_path).unwrap();
    let chunk = vec![0x5Au8; 1024 * 1024];
    for _ in 0..16 {
        large_file.write_all(&chunk).unwrap();
    }
    large_file.flush().unwrap();
    drop(large_file);

    let scan_result = SourceScanner::scan(&[src_dir.to_path_buf()]).unwrap();
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let journal_path = journal_temp.path().join("resume_100pct.journal");
    let sender_peer_id = [0xABu8; 16];

    // Session 1: Commit 100% of segments (2/2), then abort before FileEnd finalizes .pbpart
    {
        let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

        let (c_send, c_recv) = create_stream_pair(1024 * 1024);
        let (d_send1, d_recv1) = create_stream_pair(2 * 1024 * 1024);
        let (d_send2, d_recv2) = create_stream_pair(2 * 1024 * 1024);

        let receiver_cfg = ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::Overwrite,
            reserve_bytes: 10 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: Some(2),
            offer_gate: None,
        };
        let sender_cfg = SenderConfig {
            chunk_size: 512 * 1024,
            link_speed_bps: 100_000_000,
            compression_level: 1,
            enable_compression: false,
            corrupt_segment_once: None,
            offer_id: None,
            is_clipboard: false,
        };

        let receiver_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv1, d_recv2],
            storage_provider,
            journal,
            dst_dir.to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            receiver_cfg,
        ));
        let sender_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send1, d_send2],
            scan_result.clone(),
            source_reader.clone(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            sender_cfg,
        ));

        let (s_res, r_res) = tokio::join!(sender_task, receiver_task);
        assert!(matches!(r_res.unwrap(), Err(TransferError::Cancelled)));
        let _ = s_res;
    }

    let received_root = dst_dir.join(src_dir.file_name().unwrap());
    let final_path = received_root.join("resumed_full_16mb.dat");
    let part_path = received_root.join("resumed_full_16mb.dat.pbpart");
    assert!(
        part_path.exists(),
        ".pbpart must remain unfinalized after Session 1 abort"
    );
    assert!(
        !final_path.exists(),
        "final file must not exist before FileEnd"
    );

    // Session 2: Resume with 100% of segments already committed in journal -> must send FileEnd & finalize
    {
        let storage_provider = Arc::new(LocalDirStorageProvider::open(dst_dir).unwrap());
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path).unwrap()));

        let (c_send, c_recv) = create_stream_pair(1024 * 1024);
        let (d_send1, d_recv1) = create_stream_pair(2 * 1024 * 1024);
        let (d_send2, d_recv2) = create_stream_pair(2 * 1024 * 1024);

        let receiver_cfg = ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::Overwrite,
            reserve_bytes: 10 * 1024 * 1024,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        };
        let sender_cfg = SenderConfig {
            chunk_size: 512 * 1024,
            link_speed_bps: 100_000_000,
            compression_level: 1,
            enable_compression: false,
            corrupt_segment_once: None,
            offer_id: None,
            is_clipboard: false,
        };

        let receiver_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![d_recv1, d_recv2],
            storage_provider,
            journal,
            dst_dir.to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            receiver_cfg,
        ));
        let sender_task = tokio::spawn(run_sender_session(
            c_send,
            vec![d_send1, d_send2],
            scan_result,
            source_reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            sender_cfg,
        ));

        let (s_res, r_res) = tokio::join!(sender_task, receiver_task);
        let s_out = s_res
            .unwrap()
            .expect("sender must finalize 100%-resumed file cleanly");
        let r_out = r_res
            .unwrap()
            .expect("receiver must finalize 100%-resumed file cleanly");
        assert_eq!(s_out.resumed_bytes, file_size as u64);
        assert_eq!(r_out.resumed_bytes, file_size as u64);
    }

    assert!(
        !part_path.exists(),
        ".pbpart must be renamed on finalization"
    );
    assert!(final_path.exists(), "finalized file must exist");
    let received_bytes = std::fs::read(&final_path).unwrap();
    assert_eq!(received_bytes.len(), file_size);
    assert!(received_bytes.iter().all(|&b| b == 0x5A));
}
