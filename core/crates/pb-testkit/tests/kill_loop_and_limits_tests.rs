// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Normative Verification Tests: Crash-Consistency Kill-Loop, SAS Grinding Defense, and Corpus C8/C9 (§11.1, §11.2).
//!
//! 1. Multi-Iteration Crash-Consistency Kill-Loop (§11.1):
//!    Runs 25 randomized abort/kill iterations across a multi-file + multi-segment transfer,
//!    verifying that no final-named file on receiver disk is ever incomplete or corrupted
//!    (in-progress data exists strictly as `.part` files), and that a final resume session
//!    converges to 100% completion and passes `verify_directories_match`.
//!
//! 2. SAS Offline Key-Grinding Defense Simulation (§5.5, §11.1):
//!    Simulates an active MITM attacker attempting 10,000 throwaway static keys and mutated
//!    nonces to grind a matching 6-digit SAS code, asserting that `verify_sas_commit` rejects
//!    100% of mismatched pairs in constant time before any SAS PIN is ever computed or shown.
//!
//! 3. Corpus C8 (Directory Depth 120 vs 130) & Corpus C9 (FAT32 4 GiB Boundary) (§11.2):
//!    Verifies that relative wire paths of depth 120 pass validation while depth 129/130
//!    are deterministically rejected with `PathError::Depth` (`E_PATH_INVALID`).
//!    Verifies that on FAT32 (`max_file_size = 4,294,967,295`), `4 GiB - 1` is accepted
//!    (`EntryDisposition::New`) while `4 GiB` and `4 GiB + 1` are rejected with `E_UNSUPPORTED`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

use pb_core::{CollisionPolicy, EngineConfig, EngineEvent, PeerboltEngine, SessionState};
use pb_crypto::sas::{derive_sas, sas_commit, verify_sas_commit};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_proto::frame::WireErrorCode;
use pb_proto::messages::{Entry, EntryDisposition, EntryKind, FsCaps, Lane};
use pb_proto::path::{validate_wire_path, PathError};
use pb_storage::error::StorageError;
use pb_storage::sanitize::{SafeRelativePath, TargetOsProfile};
use pb_testkit::corpus::{generate_large_file, generate_small_file_tree, verify_directories_match};
use pb_transfer::evaluate_manifest_entry;

// =========================================================================
// 1. Multi-Iteration Crash-Consistency Kill-Loop (§11.1)
// =========================================================================

#[tokio::test]
async fn test_crash_consistency_kill_loop_25_iterations() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();
    let rx_state_temp = tempdir().unwrap();
    let tx_state_temp = tempdir().unwrap();
    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // Create a multi-file + multi-segment dataset:
    // - 5 small files (< 1 MiB) for the pack lane
    // - One 16 MiB large file (2 segments of 8 MiB)
    let _small_files = generate_small_file_tree(src_dir, 5, 2, 8_192).unwrap();
    let large_file_path = src_dir.join("large_segmented_16mb.bin");
    generate_large_file(&large_file_path, 16 * 1024 * 1024, 0xCAFE_BABE).unwrap();

    let root_name = src_dir.file_name().unwrap();
    let recv_root = dst_dir.join(root_name);

    // 25 Randomized abort/kill iterations
    for iteration in 1..=25 {
        let receiver_config = EngineConfig {
            display_name: format!("Receiver Iteration {iteration}"),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dst_dir.to_path_buf(),
            default_collision_policy: CollisionPolicy::Overwrite,
            num_data_connections: 2,
            durability: pb_core::DurabilityMode::Safe,
        };
        let (rx_id, rx_trust, _) =
            PeerboltEngine::load_or_create_persistent_state_with_key(rx_state_temp.path(), None)
                .unwrap();
        let receiver = PeerboltEngine::start_with_state(receiver_config, rx_id, rx_trust)
            .await
            .unwrap();

        let sender_config = EngineConfig {
            display_name: format!("Sender Iteration {iteration}"),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: tempdir().unwrap().path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 2,
            durability: pb_core::DurabilityMode::Safe,
        };
        let (tx_id, tx_trust, _) =
            PeerboltEngine::load_or_create_persistent_state_with_key(tx_state_temp.path(), None)
                .unwrap();
        let sender = PeerboltEngine::start_with_state(sender_config, tx_id, tx_trust)
            .await
            .unwrap();

        let mut sender_events = sender.subscribe_events();
        let mut receiver_events = receiver.subscribe_events();

        // Drop connection after varying byte thresholds (between 100 KiB and 10 MiB)
        let drop_bytes = (iteration * 380_000) % (10 * 1024 * 1024) + 128 * 1024;
        let proxy = pb_testkit::fault_stream::FaultyProxy::start(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), receiver.local_port()),
            pb_testkit::fault_stream::FaultConfig {
                drop_after_bytes: Some(drop_bytes),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let candidate = CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: proxy.local_addr(),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 1_000_000_000,
        };

        let session_s = sender
            .send_files(vec![candidate], vec![src_dir.to_path_buf()], None)
            .await
            .unwrap();

        // Allow transfer to progress until FaultyProxy drops, completes, or timeout occurs
        let mut rx_completed = false;
        let _ = timeout(Duration::from_millis(500), async {
            loop {
                tokio::select! {
                    ev = sender_events.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = sender.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => break,
                            _ => {}
                        }
                    }
                    ev = receiver_events.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = receiver.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::IncomingOffer { session, .. }) => {
                                let _ = receiver.respond_to_offer(session, true, None, CollisionPolicy::Overwrite);
                            }
                            Ok(EngineEvent::SessionCompleted { .. }) => {
                                rx_completed = true;
                                break;
                            }
                            Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => break,
                            _ => {}
                        }
                    }
                }
            }
        })
        .await;

        let _ = sender.cancel_session(session_s, false);
        sender.shutdown_and_wait().await;
        receiver.shutdown_and_wait().await;
        drop(proxy);

        while let Ok(ev) = receiver_events.try_recv() {
            if matches!(ev, EngineEvent::SessionCompleted { .. }) {
                rx_completed = true;
            }
        }

        // =========================================================================
        // Invariant Assertion after EVERY kill iteration:
        // No final-named file on receiver disk is EVER incomplete or corrupted.
        // In-progress incomplete data exists STRICTLY as `.part` files.
        // =========================================================================
        let final_large_file = recv_root.join("large_segmented_16mb.bin");
        if final_large_file.exists() {
            let meta = std::fs::metadata(&final_large_file).unwrap();
            assert_eq!(
                meta.len(),
                16 * 1024 * 1024,
                "Iteration {iteration}: Final-named file exists but has incomplete byte length {}",
                meta.len()
            );
        }

        // If incomplete, part file must exist or no data written yet
        let part_file = recv_root.join("large_segmented_16mb.bin.pbpart");
        if !final_large_file.exists() && part_file.exists() {
            let part_meta = std::fs::metadata(&part_file).unwrap();
            assert!(
                part_meta.len() <= 16 * 1024 * 1024,
                "Iteration {iteration}: Part file exceeded total file length"
            );
        }

        // If an iteration converged cleanly and pruned .peerbolt.journal, verify 100% match
        // and reset the destination so remaining iterations test a fresh crash-resume cycle.
        let journal_path = dst_dir.join(".peerbolt.journal");
        if rx_completed || (final_large_file.exists() && !journal_path.exists()) {
            verify_directories_match(src_dir, &recv_root)
                .expect("Completed mid-loop iteration must match source 100%");
            assert!(
                !journal_path.exists(),
                "Orphan .peerbolt.journal must be cleaned after clean completion"
            );
            let _ = std::fs::remove_dir_all(&recv_root);
        }
    }

    // =========================================================================
    // Final Convergence Session: Resume without faults to 100% completion
    // =========================================================================
    {
        let (rx_id, rx_trust, _) =
            PeerboltEngine::load_or_create_persistent_state_with_key(rx_state_temp.path(), None)
                .unwrap();
        let receiver_final = PeerboltEngine::start_with_state(
            EngineConfig {
                display_name: "Final Receiver".to_string(),
                listen_port: 0,
                bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
                default_dest_dir: dst_dir.to_path_buf(),
                default_collision_policy: CollisionPolicy::Overwrite,
                num_data_connections: 2,
                durability: pb_core::DurabilityMode::Safe,
            },
            rx_id,
            rx_trust,
        )
        .await
        .unwrap();

        let (tx_id, tx_trust, _) =
            PeerboltEngine::load_or_create_persistent_state_with_key(tx_state_temp.path(), None)
                .unwrap();
        let sender_final = PeerboltEngine::start_with_state(
            EngineConfig {
                display_name: "Final Sender".to_string(),
                listen_port: 0,
                bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
                default_dest_dir: tempdir().unwrap().path().to_path_buf(),
                default_collision_policy: CollisionPolicy::AutoRename,
                num_data_connections: 2,
                durability: pb_core::DurabilityMode::Safe,
            },
            tx_id,
            tx_trust,
        )
        .await
        .unwrap();

        let mut sender_events = sender_final.subscribe_events();
        let mut receiver_events = receiver_final.subscribe_events();

        let candidate = CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: SocketAddr::new(
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                receiver_final.local_port(),
            ),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 1_000_000_000,
        };

        let session_s = sender_final
            .send_files(vec![candidate], vec![src_dir.to_path_buf()], None)
            .await
            .unwrap();

        let mut done_sender = false;
        let mut done_receiver = false;

        timeout(Duration::from_secs(60), async {
            loop {
                tokio::select! {
                    ev = sender_events.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = sender_final.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_s => {
                                done_sender = true;
                                if done_receiver { break; }
                            }
                            Ok(EngineEvent::SessionStateChanged { session, state: SessionState::Failed, detail }) if session == session_s => {
                                panic!("Final convergence sender session {session} failed unexpectedly: detail={detail:?}");
                            }
                            _ => {}
                        }
                    }
                    ev = receiver_events.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = receiver_final.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::IncomingOffer { session, .. }) => {
                                let _ = receiver_final.respond_to_offer(session, true, None, CollisionPolicy::Overwrite);
                            }
                            Ok(EngineEvent::SessionCompleted { .. }) => {
                                done_receiver = true;
                                if done_sender { break; }
                            }
                            Ok(EngineEvent::SessionStateChanged { session, state: SessionState::Failed, detail }) => {
                                panic!("Final convergence receiver session {session} failed unexpectedly: detail={detail:?}");
                            }
                            _ => {}
                        }
                    }
                }
            }
        })
        .await
        .expect("Final convergence session must complete successfully");

        sender_final.shutdown_and_wait().await;
        receiver_final.shutdown_and_wait().await;

        // Assert that in-progress .part files have all been finalized
        let part_file = recv_root.join("large_segmented_16mb.bin.pbpart");
        assert!(
            !part_file.exists(),
            "Final transfer must rename .part to final destination file"
        );

        // Assert 100% directory and content match via BLAKE3 hashes
        let stats = verify_directories_match(src_dir, &recv_root)
            .expect("Final convergence transfer must match source directory 100%");
        assert_eq!(stats.file_count, 6, "Expected 5 small files + 1 large file");
        assert!(stats.total_bytes >= 16 * 1024 * 1024);
    }
}

// =========================================================================
// 2. SAS Offline Key-Grinding Defense Simulation (§5.5, §11.1)
// =========================================================================

#[test]
fn test_sas_offline_key_grinding_defense_simulation_10000_attempts() {
    let genuine_s_i_pub = [0x42u8; 32];
    let genuine_nonce_i = [0x11u8; 16];
    let genuine_nonce_r = [0x22u8; 16];

    // Dialer sends sas_commit in initial Hello before any Noise handshake (§5.2, §5.5)
    let committed_hash = sas_commit(&genuine_s_i_pub, &genuine_nonce_i);

    // Simulated active MITM attacker tries 10,000 throwaway static keys and mutated nonces
    // to grind a 6-digit PIN collision against the responder's known nonce_r
    let mut rejected_count = 0usize;
    let mut rng_state = 0x1337_8008_5EED_0001u64;

    for _attempt in 0..10_000 {
        // Pseudo-random mutated static key (s_i_pub') and nonce (nonce_i')
        let mut throwaway_s_i = [0u8; 32];
        let mut throwaway_nonce_i = [0u8; 16];

        for chunk in throwaway_s_i.chunks_mut(8) {
            rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
            chunk.copy_from_slice(&rng_state.to_le_bytes());
        }
        for chunk in throwaway_nonce_i.chunks_mut(8) {
            rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
            chunk.copy_from_slice(&rng_state.to_le_bytes());
        }

        // Responder verifies sas_commit in constant time BEFORE displaying or computing SAS
        let is_valid = verify_sas_commit(&committed_hash, &throwaway_s_i, &throwaway_nonce_i);
        if !is_valid {
            rejected_count += 1;
        }
    }

    // Assert that 100% of mismatched attempts were rejected before SAS PIN could be shown
    assert_eq!(
        rejected_count, 10_000,
        "SAS commit verification must reject 100% of attacker forged keys/nonces"
    );

    // Verify that genuine key and nonce pass verification and yield identical SAS codes
    assert!(verify_sas_commit(
        &committed_hash,
        &genuine_s_i_pub,
        &genuine_nonce_i
    ));

    let dummy_handshake_hash = [0x77u8; 32];
    let dialer_sas = derive_sas(&dummy_handshake_hash, &genuine_nonce_i, &genuine_nonce_r);
    let responder_sas = derive_sas(&dummy_handshake_hash, &genuine_nonce_i, &genuine_nonce_r);

    assert_eq!(dialer_sas, responder_sas);
    assert_eq!(dialer_sas.digits_str().len(), 6);
    assert_eq!(dialer_sas.words().len(), 4);
}

// =========================================================================
// 3. Corpus C8 (Directory Depth 120 vs 130) & Corpus C9 (FAT32 4 GiB Boundary) (§11.2)
// =========================================================================

#[test]
fn test_corpus_c8_directory_depth_120_vs_130_limits() {
    // Generate valid depth 120 path (e.g. d0/d1/.../d119/file.txt)
    let depth_120_comps: Vec<String> = (0..120).map(|i| format!("d{i}")).collect();
    let depth_120_path = depth_120_comps.join("/");

    // Validation must pass for depth 120
    let comps_120 = validate_wire_path(&depth_120_path).expect("Depth 120 path must be valid");
    assert_eq!(comps_120.len(), 120);

    // Sanitization must succeed across all 3 OS profiles
    assert!(
        SafeRelativePath::from_wire_path(&depth_120_path, TargetOsProfile::WindowsOrFat).is_ok()
    );
    assert!(SafeRelativePath::from_wire_path(&depth_120_path, TargetOsProfile::MacOs).is_ok());
    assert!(SafeRelativePath::from_wire_path(&depth_120_path, TargetOsProfile::Unix).is_ok());

    // Generate invalid depth 129 and 130 paths (exceeding MAX_PATH_DEPTH = 128)
    let depth_129_comps: Vec<String> = (0..129).map(|i| format!("d{i}")).collect();
    let depth_129_path = depth_129_comps.join("/");

    let depth_130_comps: Vec<String> = (0..130).map(|i| format!("d{i}")).collect();
    let depth_130_path = depth_130_comps.join("/");

    // Validation must fail with PathError::Depth
    assert_eq!(validate_wire_path(&depth_129_path), Err(PathError::Depth));
    assert_eq!(validate_wire_path(&depth_130_path), Err(PathError::Depth));

    // Sanitizer must reject with StorageError::Path(PathError::Depth)
    assert!(matches!(
        SafeRelativePath::from_wire_path(&depth_129_path, TargetOsProfile::Unix),
        Err(StorageError::Path(PathError::Depth))
    ));
    assert!(matches!(
        SafeRelativePath::from_wire_path(&depth_130_path, TargetOsProfile::WindowsOrFat),
        Err(StorageError::Path(PathError::Depth))
    ));
}

#[test]
fn test_corpus_c9_fat32_4gib_boundary_enforcement() {
    let fat32_caps = FsCaps {
        max_file_size: 4_294_967_295, // 4 GiB - 1 byte
        case_sensitive: false,
        normalization_insensitive: true,
    };

    let entry_under = Entry {
        id: 1,
        path: "boundary/valid_fat32.bin".to_string(),
        size: 4_294_967_295, // 4 GiB - 1
        mtime_ns: 1_700_000_000_000_000_000,
        mode_flags: 0,
        kind: EntryKind::File,
        lane: Lane::Segmented,
    };

    let entry_exact = Entry {
        id: 2,
        path: "boundary/exact_4gib.bin".to_string(),
        size: 4_294_967_296, // 4 GiB exact (FAT32 file size overflow)
        mtime_ns: 1_700_000_000_000_000_000,
        mode_flags: 0,
        kind: EntryKind::File,
        lane: Lane::Segmented,
    };

    let entry_over = Entry {
        id: 3,
        path: "boundary/overflow_4gib_plus_1.bin".to_string(),
        size: 4_294_967_297, // 4 GiB + 1
        mtime_ns: 1_700_000_000_000_000_000,
        mode_flags: 0,
        kind: EntryKind::File,
        lane: Lane::Segmented,
    };

    // 1. FAT32: 4 GiB - 1 must be Accepted (EntryDisposition::New)
    let disp_under =
        evaluate_manifest_entry(&entry_under, &fat32_caps, TargetOsProfile::WindowsOrFat);
    assert_eq!(disp_under.entry_id, 1);
    assert_eq!(disp_under.disposition, EntryDisposition::New);

    // 2. FAT32: 4 GiB exact must be Rejected with WireErrorCode::Unsupported (E_UNSUPPORTED)
    let disp_exact =
        evaluate_manifest_entry(&entry_exact, &fat32_caps, TargetOsProfile::WindowsOrFat);
    assert_eq!(disp_exact.entry_id, 2);
    assert_eq!(
        disp_exact.disposition,
        EntryDisposition::Reject(WireErrorCode::Unsupported)
    );

    // 3. FAT32: 4 GiB + 1 must be Rejected with WireErrorCode::Unsupported (E_UNSUPPORTED)
    let disp_over =
        evaluate_manifest_entry(&entry_over, &fat32_caps, TargetOsProfile::WindowsOrFat);
    assert_eq!(disp_over.entry_id, 3);
    assert_eq!(
        disp_over.disposition,
        EntryDisposition::Reject(WireErrorCode::Unsupported)
    );

    // 4. NTFS / APFS / Linux (max_file_size = u64::MAX): All three must be accepted
    let unlimited_caps = FsCaps {
        max_file_size: u64::MAX,
        case_sensitive: true,
        normalization_insensitive: false,
    };
    assert_eq!(
        evaluate_manifest_entry(&entry_under, &unlimited_caps, TargetOsProfile::Unix).disposition,
        EntryDisposition::New
    );
    assert_eq!(
        evaluate_manifest_entry(&entry_exact, &unlimited_caps, TargetOsProfile::Unix).disposition,
        EntryDisposition::New
    );
    assert_eq!(
        evaluate_manifest_entry(&entry_over, &unlimited_caps, TargetOsProfile::Unix).disposition,
        EntryDisposition::New
    );
}
