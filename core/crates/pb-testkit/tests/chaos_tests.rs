// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Chaos & Fault-Injection Tests (§11.1, §11.2).
//!
//! - Test 1: Generate mixed corpus (100 small files across nested folders + a 24 MiB 3-segment file),
//!   transfer via `PeerboltEngine` over localhost, and verify 100% match with `verify_directories_match`.
//! - Test 2: Simulate a mid-transfer cancellation/kill after partial segment completion, then run a
//!   second session and verify journal-based resume completes the remaining segments and passes `verify_directories_match`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

use pb_core::{CollisionPolicy, EngineConfig, EngineEvent, PeerboltEngine, SessionState};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_testkit::corpus::{generate_large_file, generate_small_file_tree, verify_directories_match};

#[tokio::test]
async fn test_chaos_mixed_corpus_transfer() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();
    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 1. Generate mixed corpus: 100 small files (< 1 MiB) across nested folders + 24 MiB file (3 segments)
    let small_files = generate_small_file_tree(src_dir, 100, 4, 16_384).unwrap();
    assert_eq!(small_files.len(), 100);

    let large_file_path = src_dir.join("large_24mb.bin");
    generate_large_file(&large_file_path, 24 * 1024 * 1024, 0x1337_C0DE).unwrap();

    // 2. Start Receiver Engine
    let config_b = EngineConfig {
        display_name: "Receiver Engine".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir.to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();

    // 3. Start Sender Engine
    let config_a = EngineConfig {
        display_name: "Sender Engine".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    let candidate_b = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let session_a = engine_a
        .send_files(vec![candidate_b], vec![src_dir.to_path_buf()], None)
        .await
        .unwrap();

    let mut session_b = None;
    let mut done_a = false;
    let mut done_b = false;

    let test_timeout = Duration::from_secs(30);
    timeout(test_timeout, async {
        loop {
            tokio::select! {
                ev = events_a.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, .. }) => {
                            let _ = engine_a.confirm_sas(session, true);
                        }
                        Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_a => {
                            done_a = true;
                            if done_b { break; }
                        }
                        _ => {}
                    }
                }
                ev = events_b.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, .. }) => {
                            session_b = Some(session);
                            let _ = engine_b.confirm_sas(session, true);
                        }
                        Ok(EngineEvent::IncomingOffer { session, .. }) => {
                            let _ = engine_b.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                        }
                        Ok(EngineEvent::SessionCompleted { session, .. }) if Some(session) == session_b => {
                            done_b = true;
                            if done_a { break; }
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("Mixed corpus transfer timed out");

    engine_a.shutdown();
    engine_b.shutdown();

    // 4. Verify 100% directory match
    let root_name = src_dir.file_name().unwrap();
    let recv_root = dst_dir.join(root_name);
    let stats = verify_directories_match(src_dir, &recv_root)
        .expect("Transferred corpus directory must match source exactly");

    assert_eq!(stats.file_count, 101, "Expected 101 files transferred");
    assert!(stats.total_bytes >= 24 * 1024 * 1024);
}

#[tokio::test]
async fn test_chaos_mid_transfer_cancellation_and_journal_resume() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();
    let src_dir = src_temp.path();
    let dst_dir = dst_temp.path();

    // 24 MiB file (3 segments of 8 MiB)
    let large_file_path = src_dir.join("resume_24mb.bin");
    generate_large_file(&large_file_path, 24 * 1024 * 1024, 0x5EED_CAFE).unwrap();

    // ========================================================
    // SESSION 1: Cancel mid-transfer after at least 1 segment
    // ========================================================
    {
        let config_b = EngineConfig {
            display_name: "Receiver 1".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dst_dir.to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1, // Single connection for deterministic progress
            durability: pb_core::DurabilityMode::Safe,
        };
        let engine_b1 = PeerboltEngine::start(config_b).await.unwrap();

        let config_a = EngineConfig {
            display_name: "Sender 1".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: tempdir().unwrap().path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1,
            durability: pb_core::DurabilityMode::Safe,
        };
        let engine_a1 = PeerboltEngine::start(config_a).await.unwrap();

        let mut events_a = engine_a1.subscribe_events();
        let mut events_b = engine_b1.subscribe_events();

        // Faulty proxy drops connection after 10 MiB (1 segment committed, mid-transfer drop)
        let proxy = pb_testkit::fault_stream::FaultyProxy::start(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b1.local_port()),
            pb_testkit::fault_stream::FaultConfig {
                drop_after_bytes: Some(10 * 1024 * 1024),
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

        let session_a1 = engine_a1
            .send_files(vec![candidate], vec![src_dir.to_path_buf()], None)
            .await
            .unwrap();

        // Handle initial handshake & offer until drop
        let cancel_timeout = Duration::from_secs(15);
        let _ = timeout(cancel_timeout, async {
            loop {
                tokio::select! {
                    ev = events_a.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = engine_a1.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => {
                                break;
                            }
                            _ => {}
                        }
                    }
                    ev = events_b.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = engine_b1.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::IncomingOffer { session, .. }) => {
                                let _ = engine_b1.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                            }
                            Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => {
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        })
        .await;

        let _ = engine_a1.cancel_session(session_a1, false);
        engine_a1.shutdown();
        engine_b1.shutdown();
        drop(proxy);

        // Verify that the destination root has `.peerbolt.journal` and the `.part` file
        let journal_path = dst_dir.join(".peerbolt.journal");
        assert!(
            journal_path.exists(),
            "Journal must exist after partial session"
        );

        let root_name = src_dir.file_name().unwrap();
        let part_file = dst_dir.join(root_name).join("resume_24mb.bin.pbpart");
        assert!(
            part_file.exists(),
            ".part file must exist after cancellation"
        );
    }

    // ========================================================
    // SESSION 2: Resume transfer from journal
    // ========================================================
    {
        let config_b2 = EngineConfig {
            display_name: "Receiver 2".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dst_dir.to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 2,
            durability: pb_core::DurabilityMode::Safe,
        };
        let engine_b2 = PeerboltEngine::start(config_b2).await.unwrap();

        let config_a2 = EngineConfig {
            display_name: "Sender 2".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: tempdir().unwrap().path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 2,
            durability: pb_core::DurabilityMode::Safe,
        };
        let engine_a2 = PeerboltEngine::start(config_a2).await.unwrap();

        let mut events_a2 = engine_a2.subscribe_events();
        let mut events_b2 = engine_b2.subscribe_events();

        let candidate = CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b2.local_port()),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 1_000_000_000,
        };

        let session_a2 = engine_a2
            .send_files(vec![candidate], vec![src_dir.to_path_buf()], None)
            .await
            .unwrap();

        let mut session_b2 = None;
        let mut done_a = false;
        let mut done_b = false;

        let resume_timeout = Duration::from_secs(30);
        timeout(resume_timeout, async {
            loop {
                tokio::select! {
                    ev = events_a2.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                let _ = engine_a2.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_a2 => {
                                done_a = true;
                                if done_b { break; }
                            }
                            _ => {}
                        }
                    }
                    ev = events_b2.recv() => {
                        match ev {
                            Ok(EngineEvent::SasReady { session, .. }) => {
                                session_b2 = Some(session);
                                let _ = engine_b2.confirm_sas(session, true);
                            }
                            Ok(EngineEvent::IncomingOffer { session, .. }) => {
                                let _ = engine_b2.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                            }
                            Ok(EngineEvent::SessionCompleted { session, .. }) if Some(session) == session_b2 => {
                                done_b = true;
                                if done_a { break; }
                            }
                            _ => {}
                        }
                    }
                }
            }
        })
        .await
        .expect("Resumed transfer timed out");

        engine_a2.shutdown();
        engine_b2.shutdown();

        // Verify final directory match
        let root_name = src_dir.file_name().unwrap();
        let recv_root = dst_dir.join(root_name);
        let stats = verify_directories_match(src_dir, &recv_root)
            .expect("Resumed transfer must match source exactly");

        assert_eq!(stats.file_count, 1);
        assert_eq!(stats.total_bytes, 24 * 1024 * 1024);

        // Ensure .part file is now gone (renamed to final)
        let part_file = recv_root.join("resume_24mb.bin.pbpart");
        assert!(
            !part_file.exists(),
            ".part file must have been finalized and renamed"
        );
    }
}
