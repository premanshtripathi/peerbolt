// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Fault-tolerance and failover integration tests for `PeerboltEngine`.
//!
//! Defined in `docs/PLAN_V2.md` (§6.12, §11.1):
//! - Test 1: Single data-connection drop survival mid-transfer.
//!   3 data streams transfer a 32 MiB file. 1 data connection is forcibly aborted via `FaultyStream`
//!   (`drop_after_bytes`). The surviving connections seamlessly re-queue and finish the transfer
//!   with 100% BLAKE3 verification.
//! - Test 2: Auto-resume on reconnect.
//!   A transfer is interrupted mid-transfer. The sender reconnects with the same `offer_id`.
//!   The receiver auto-accepts without prompting the user a second time and resumes from
//!   the sidecar journal bitmap.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use pb_core::{
    CollisionPolicy, DurabilityMode, EngineConfig, EngineEvent, PeerboltEngine, SessionState,
};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_testkit::corpus::generate_large_file;
use pb_testkit::fault_stream::FaultyStream;

fn verify_files_match(src: &Path, dst: &Path) {
    let src_bytes = std::fs::read(src).expect("Failed to read source file");
    let dst_bytes = std::fs::read(dst).expect("Failed to read destination file");
    assert_eq!(src_bytes.len(), dst_bytes.len(), "File lengths mismatch");

    let src_hash = blake3::hash(&src_bytes);
    let dst_hash = blake3::hash(&dst_bytes);
    assert_eq!(
        src_hash, dst_hash,
        "BLAKE3 content mismatch between source and destination"
    );
}

#[tokio::test]
async fn test_single_data_connection_drop_survival() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();

    // 32 MiB file (4 segments of 8 MiB)
    let src_file = src_temp.path().join("fault_32mb.bin");
    generate_large_file(&src_file, 32 * 1024 * 1024, 0xFEEDBEEF).unwrap();

    // 1. Initialize Engine B (Receiver)
    let config_b = EngineConfig {
        display_name: "Receiver B".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();
    let b_port = engine_b.local_port();

    // 2. Start a selective fault proxy:
    // Connection 0 (control): pass-through
    // Connection 1 (data conn 1): drop after 4 MiB using FaultyStream
    // Connection 2 (data conn 2): pass-through
    // Connection 3 (data conn 3): pass-through
    let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_addr = proxy_listener.local_addr().unwrap();
    let conn_counter = Arc::new(AtomicUsize::new(0));
    let conn_counter_clone = Arc::clone(&conn_counter);

    let (proxy_kill_tx, mut proxy_kill_rx) = tokio::sync::oneshot::channel::<()>();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut proxy_kill_rx => break,
                res = proxy_listener.accept() => {
                    let (client, _) = match res {
                        Ok(p) => p,
                        Err(_) => break,
                    };
                    let conn_idx = conn_counter_clone.fetch_add(1, Ordering::SeqCst);
                    tokio::spawn(async move {
                        let target = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b_port);
                        if let Ok(mut upstream) = TcpStream::connect(target).await {
                            if conn_idx == 1 {
                                // Connection 1 (first data connection): drop abruptly after 4 MiB
                                let mut faulty_client = FaultyStream::new(client).drop_after_bytes(4 * 1024 * 1024);
                                let _ = copy_bidirectional(&mut faulty_client, &mut upstream).await;
                            } else {
                                let mut c = client;
                                let _ = copy_bidirectional(&mut c, &mut upstream).await;
                            }
                        }
                    });
                }
            }
        }
    });

    // 3. Initialize Engine A (Sender)
    let config_a = EngineConfig {
        display_name: "Sender A".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: proxy_addr,
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let session_a = engine_a
        .send_files(vec![candidate], vec![src_file.clone()], None)
        .await
        .unwrap();

    let mut done_a = false;
    let mut done_b = false;
    let mut session_b = None;

    let transfer_timeout = Duration::from_secs(30);
    timeout(transfer_timeout, async {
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
                            session_b = Some(session);
                            let _ = engine_b.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                        }
                        Ok(EngineEvent::SessionCompleted { session, .. })
                            if session_b.is_none() || session_b == Some(session) =>
                        {
                            done_b = true;
                            if done_a {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("Transfer timed out — surviving data connections failed to complete requeued segment!");

    let _ = proxy_kill_tx.send(());
    engine_a.shutdown();
    engine_b.shutdown();

    // Verify 100% BLAKE3 match on disk
    let dst_file = dst_temp.path().join("fault_32mb.bin");
    assert!(dst_file.exists(), "Received file must exist on receiver");
    verify_files_match(&src_file, &dst_file);
}

#[tokio::test]
async fn test_auto_resume_on_reconnect() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();

    // 24 MiB file (3 segments of 8 MiB)
    let src_file = src_temp.path().join("autoresume_24mb.bin");
    generate_large_file(&src_file, 24 * 1024 * 1024, 0xCAFE_BABE).unwrap();

    let shared_offer_id: [u8; 16] = rand::random();

    // 1. Initialize Engine B (Receiver)
    let config_b = EngineConfig {
        display_name: "Receiver B".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();
    let b_port = engine_b.local_port();

    // 2. Initialize Engine A (Sender)
    let config_a = EngineConfig {
        display_name: "Sender A".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    // ========================================================
    // Phase 1: Transfer interrupted mid-transfer (after 10 MiB)
    // ========================================================
    let proxy = pb_testkit::fault_stream::FaultyProxy::start(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b_port),
        pb_testkit::fault_stream::FaultConfig {
            drop_after_bytes: Some(10 * 1024 * 1024),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    let proxy_candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: proxy.local_addr(),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let session_a1 = engine_a
        .send_files_with_offer_id(
            vec![proxy_candidate],
            vec![src_file.clone()],
            None,
            Some(shared_offer_id),
        )
        .await
        .unwrap();

    let mut initial_offer_seen = false;
    let cancel_timeout = Duration::from_secs(10);
    let _ = timeout(cancel_timeout, async {
        loop {
            tokio::select! {
                ev = events_a.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, .. }) => {
                            let _ = engine_a.confirm_sas(session, true);
                        }
                        Ok(EngineEvent::SessionStateChanged { state: SessionState::Reconnecting, .. })
                        | Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => {
                            break;
                        }
                        _ => {}
                    }
                }
                ev = events_b.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, .. }) => {
                            let _ = engine_b.confirm_sas(session, true);
                        }
                        Ok(EngineEvent::IncomingOffer { session, .. }) => {
                            initial_offer_seen = true;
                            let _ = engine_b.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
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

    assert!(
        initial_offer_seen,
        "Receiver must have seen initial offer prompt in Phase 1"
    );
    let _ = engine_a.cancel_session(session_a1, false);
    drop(proxy);

    // Verify .part file exists on disk after mid-transfer drop
    let part_file = dst_temp.path().join("autoresume_24mb.bin.part");
    assert!(
        part_file.exists(),
        ".part file must exist after phase 1 partial commit"
    );

    // ========================================================
    // Phase 2: Re-dial with the same offer_id -> Auto-Accepts!
    // ========================================================
    let direct_candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b_port),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let session_a2 = engine_a
        .resume_transfer(
            vec![direct_candidate],
            vec![src_file.clone()],
            shared_offer_id,
        )
        .await
        .unwrap();

    let mut phase2_offer_prompted = false;
    let mut done_a = false;
    let mut done_b = false;
    let mut session_b = None;

    let resume_timeout = Duration::from_secs(20);
    timeout(resume_timeout, async {
        loop {
            tokio::select! {
                ev = events_a.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, .. }) => {
                            let _ = engine_a.confirm_sas(session, true);
                        }
                        Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_a2 => {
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
                        Ok(EngineEvent::SessionStateChanged { session, .. }) => {
                            session_b = Some(session);
                        }
                        Ok(EngineEvent::IncomingOffer { .. }) => {
                            phase2_offer_prompted = true;
                        }
                        Ok(EngineEvent::SessionCompleted { session, .. })
                            if session_b.is_none() || session_b == Some(session) =>
                        {
                            done_b = true;
                            if done_a {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("Resume transfer timed out!");

    // Critical assertion: user was NOT prompted a second time (§6.12)
    assert!(
        !phase2_offer_prompted,
        "Receiver must NOT prompt user with IncomingOffer on resume with matching offer_id!"
    );

    engine_a.shutdown();
    engine_b.shutdown();

    // Verify final file is fully reconstructed and matches source
    let dst_file = dst_temp.path().join("autoresume_24mb.bin");
    assert!(
        dst_file.exists(),
        "Final resumed file must exist on destination"
    );
    verify_files_match(&src_file, &dst_file);
}
