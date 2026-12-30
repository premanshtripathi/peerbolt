// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end integration tests for `PeerboltEngine`.
//!
//! Tests according to TASK 1.6:
//! - Test 1: Full Engine-to-Engine Localhost Transfer with SAS Confirmation.
//! - Test 2: Zero-Prompt QR Pairing & Trusted Auto-Accept Transfer.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

use pb_core::{CollisionPolicy, EngineConfig, EngineEvent, PeerboltEngine};
use pb_crypto::qr::WifiSecurity;
use pb_crypto::trust::{AutoAcceptPolicy, TrustLevel};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;

fn create_test_files(dir: &Path) {
    std::fs::write(dir.join("small1.txt"), b"Hello from small file 1!").unwrap();

    let sub = dir.join("nested");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("small2.txt"), vec![0x42u8; 8192]).unwrap();

    // 16 MiB multi-segment file (4 x 4 MiB segments)
    let large_file = sub.join("large_16mb.bin");
    let mut large_data = vec![0u8; 16 * 1024 * 1024];
    let mut state = 0x12345678_9abcdef0u64;
    for chunk in large_data.chunks_mut(8) {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let bytes = state.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    std::fs::write(large_file, large_data).unwrap();
}

fn verify_received_files(src: &Path, dst: &Path) {
    let root_name = src.file_name().unwrap();
    let recv_root = dst.join(root_name);
    assert!(
        recv_root.exists(),
        "Received root directory missing: {:?}",
        recv_root
    );

    let s1 = recv_root.join("small1.txt");
    assert_eq!(std::fs::read(s1).unwrap(), b"Hello from small file 1!");

    let s2 = recv_root.join("nested").join("small2.txt");
    assert_eq!(std::fs::read(s2).unwrap(), vec![0x42u8; 8192]);

    let large = recv_root.join("nested").join("large_16mb.bin");
    let meta = std::fs::metadata(&large).unwrap();
    assert_eq!(meta.len(), 16 * 1024 * 1024);

    let original = std::fs::read(src.join("nested").join("large_16mb.bin")).unwrap();
    let received = std::fs::read(&large).unwrap();
    assert_eq!(original, received);
}

#[tokio::test]
async fn test_full_engine_to_engine_localhost_transfer_with_sas() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();
    create_test_files(src_temp.path());

    // 1. Initialize Engine B (Listener / Receiver)
    let config_b = EngineConfig {
        display_name: "Engine B (Receiver)".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();

    // 2. Initialize Engine A (Dialer / Sender)
    let config_a = EngineConfig {
        display_name: "Engine A (Sender)".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    // 3. Subscribe to events and progress
    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();
    let progress_rx = engine_a.subscribe_progress();

    // 4. Send files from Engine A to Engine B
    let candidate_b = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let session_a = engine_a
        .send_files(vec![candidate_b], vec![src_temp.path().to_path_buf()], None)
        .await
        .unwrap();

    // 5. Await SasReady events on both sides
    let mut sas_a = None;
    let mut sas_b = None;

    let sas_timeout = Duration::from_secs(10);
    timeout(sas_timeout, async {
        while sas_a.is_none() || sas_b.is_none() {
            tokio::select! {
                ev = events_a.recv() => {
                    if let Ok(EngineEvent::SasReady { session, digits, words, .. }) = ev {
                        sas_a = Some((session, digits, words));
                    }
                }
                ev = events_b.recv() => {
                    if let Ok(EngineEvent::SasReady { session, digits, words, .. }) = ev {
                        sas_b = Some((session, digits, words));
                    }
                }
            }
        }
    })
    .await
    .expect("Timed out waiting for SasReady events");

    let (sess_a, digits_a, words_a) = sas_a.unwrap();
    let (sess_b, digits_b, words_b) = sas_b.unwrap();

    assert_eq!(sess_a, session_a);
    // Assert both engines derived identical 6-digit and 4-word SAS codes (§5.5)
    assert_eq!(digits_a, digits_b, "6-digit SAS codes must match exactly");
    assert_eq!(words_a, words_b, "4-word SAS mnemonics must match exactly");
    assert_eq!(digits_a.len(), 6);
    assert_eq!(words_a.split_whitespace().count(), 4);

    // 6. User approves SAS on both sides
    engine_a.confirm_sas(sess_a, true).unwrap();
    engine_b.confirm_sas(sess_b, true).unwrap();

    // 7. Await IncomingOffer on Engine B and approve it
    let offer_timeout = Duration::from_secs(10);
    timeout(offer_timeout, async {
        loop {
            tokio::select! {
                ev_b = events_b.recv() => {
                    if let Ok(EngineEvent::IncomingOffer { session, .. }) = ev_b {
                        assert_eq!(session, sess_b);
                        engine_b
                            .respond_to_offer(sess_b, true, None, CollisionPolicy::AutoRename)
                            .unwrap();
                        break;
                    }
                }
                _ = events_a.recv() => {}
            }
        }
    })
    .await
    .expect("Timed out waiting for IncomingOffer on Engine B");

    // 8. Await SessionCompleted on both engines
    let completion_timeout = Duration::from_secs(20);
    timeout(completion_timeout, async {
        let mut completed_a = false;
        let mut completed_b = false;
        while !completed_a || !completed_b {
            tokio::select! {
                ev = events_a.recv() => {
                    if let Ok(EngineEvent::SessionCompleted { files, bytes, .. }) = ev {
                        assert!(files >= 3);
                        assert!(bytes >= 16 * 1024 * 1024);
                        completed_a = true;
                    }
                }
                ev = events_b.recv() => {
                    if let Ok(EngineEvent::SessionCompleted { files, bytes, .. }) = ev {
                        assert!(files >= 3);
                        assert!(bytes >= 16 * 1024 * 1024);
                        completed_b = true;
                    }
                }
            }
        }
    })
    .await
    .expect("Timed out waiting for SessionCompleted");

    // 9. Verify files arrive intact on disk
    verify_received_files(src_temp.path(), dst_temp.path());

    // 10. Verify 10 Hz progress updates occurred
    let final_tick = progress_rx.borrow().clone();
    assert!(
        final_tick.is_some(),
        "Progress ticker must have published a tick"
    );

    engine_a.shutdown();
    engine_b.shutdown();
}

#[tokio::test]
async fn test_zero_prompt_qr_pairing_and_trusted_auto_accept() {
    let src1_temp = tempdir().unwrap();
    let src2_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();

    std::fs::write(src1_temp.path().join("qr_file.txt"), b"QR transfer payload").unwrap();
    std::fs::write(
        src2_temp.path().join("trusted_file.txt"),
        b"Auto accept payload",
    )
    .unwrap();

    // 1. Start Engine B (Listener)
    let config_b = EngineConfig {
        display_name: "Receiver B".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();

    // 2. Start Engine A (Dialer)
    let config_a = EngineConfig {
        display_name: "Sender A".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    // ==========================================
    // Phase 1: Connect using QR code pairing (§5.5 Mode 1)
    // ==========================================
    let qr = engine_b.generate_pairing_qr(
        "HotspotTest",
        "pass123456",
        WifiSecurity::Wpa2,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        300,
    );

    let _session_1 = engine_a
        .send_files(Vec::new(), vec![src1_temp.path().to_path_buf()], Some(qr))
        .await
        .unwrap();

    // Must NOT emit SasReady because QR pairing auto-verifies
    let mut sess_b_1 = None;
    timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                ev = events_a.recv() => {
                    if let Ok(EngineEvent::SasReady { .. }) = ev {
                        panic!("Engine A should not require manual SAS when pairing via QR!");
                    }
                }
                ev = events_b.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { .. }) => {
                            panic!("Engine B should not require manual SAS when pairing via QR!");
                        }
                        Ok(EngineEvent::IncomingOffer { session, .. }) => {
                            sess_b_1 = Some(session);
                            engine_b
                                .respond_to_offer(session, true, None, CollisionPolicy::AutoRename)
                                .unwrap();
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("Timed out waiting for QR pairing transfer");

    // Await completion of transfer 1
    timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(EngineEvent::SessionCompleted { .. }) = events_b.recv().await {
                break;
            }
        }
    })
    .await
    .unwrap();

    assert!(dst_temp
        .path()
        .join(src1_temp.path().file_name().unwrap())
        .join("qr_file.txt")
        .exists());

    // One-off SAS transfer must NOT auto-insert Peer A into persistent TrustStore
    let peer_a_id = engine_a.peer_id();
    {
        let store = engine_b.trust_store();
        let mut s = store.lock().unwrap();
        assert!(
            s.get(&peer_a_id).is_none(),
            "One-off transfer peer must not be auto-added to TrustStore"
        );

        // Explicitly pair/trust Peer A with an AutoAcceptPolicy (§5.6)
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        s.insert(pb_crypto::trust::PeerRecord {
            peer_id: peer_a_id,
            static_pub: engine_a.static_public_key(),
            first_seen: now,
            last_seen: now,
            last_display_name: "SenderA".into(),
            level: TrustLevel::Trusted,
            auto_accept_policy: Some(AutoAcceptPolicy {
                max_session_bytes: 100 * 1024 * 1024,
                denied_extensions: vec!["exe".into()],
                ..AutoAcceptPolicy::default()
            }),
            pair_secret: None,
        });
    }
    let peer_b_id = engine_b.peer_id();
    {
        let store = engine_a.trust_store();
        let mut s = store.lock().unwrap();
        assert!(
            s.get(&peer_b_id).is_none(),
            "One-off QR transfer peer must not be auto-added to sender TrustStore"
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        s.insert(pb_crypto::trust::PeerRecord {
            peer_id: peer_b_id,
            static_pub: engine_b.static_public_key(),
            first_seen: now,
            last_seen: now,
            last_display_name: "ReceiverB".into(),
            level: TrustLevel::Trusted,
            auto_accept_policy: None,
            pair_secret: None,
        });
    }

    // ==========================================
    // Phase 2: Subsequent transfer with zero manual prompts (§5.6)
    // ==========================================
    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 200_000_000,
    };

    let _session_2 = engine_a
        .send_files(vec![candidate], vec![src2_temp.path().to_path_buf()], None)
        .await
        .unwrap();

    // Verify completion occurs with ZERO manual SAS prompts and ZERO offer prompts
    timeout(Duration::from_secs(15), async {
        let mut completed = false;
        while !completed {
            tokio::select! {
                ev = events_a.recv() => {
                    if let Ok(EngineEvent::SasReady { .. }) = ev {
                        panic!("Subsequent transfer to trusted peer should skip SAS!");
                    }
                }
                ev = events_b.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { .. }) => {
                            panic!("Subsequent transfer from trusted peer should skip SAS!");
                        }
                        Ok(EngineEvent::IncomingOffer { .. }) => {
                            panic!("Subsequent transfer with AutoAcceptPolicy should auto-accept!");
                        }
                        Ok(EngineEvent::SessionCompleted { .. }) => {
                            completed = true;
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("Timed out waiting for trusted zero-prompt transfer to complete");

    assert!(dst_temp
        .path()
        .join(src2_temp.path().file_name().unwrap())
        .join("trusted_file.txt")
        .exists());

    engine_a.shutdown();
    engine_b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_e2e_adaptive_default_mode_zero_data_conns() {
    let src_temp = tempdir().unwrap();
    let dst_temp = tempdir().unwrap();

    let file_path = src_temp.path().join("adaptive_e2e.bin");
    let payload: Vec<u8> = (0..(12 * 1024 * 1024)).map(|i| (i % 251) as u8).collect();
    std::fs::write(&file_path, &payload).unwrap();

    let config_b = EngineConfig {
        display_name: "Adaptive Receiver".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 0,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await.unwrap();
    let b_port = engine_b.local_port();

    let config_a = EngineConfig {
        display_name: "Adaptive Sender".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 0,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(config_a).await.unwrap();

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    let target = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b_port),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };
    let _session_a = engine_a
        .send_files(vec![target], vec![file_path.clone()], None)
        .await
        .unwrap();

    let engine_a_c = engine_a.clone();
    let sas_a = tokio::spawn(async move {
        while let Ok(ev) = events_a.recv().await {
            match ev {
                EngineEvent::SasReady { session, .. } => {
                    let _ = engine_a_c.confirm_sas(session, true);
                }
                EngineEvent::SessionCompleted { bytes, .. } => return bytes,
                EngineEvent::Error { message, .. } => panic!("Adaptive sender error: {message}"),
                _ => {}
            }
        }
        panic!("Sender stream ended prematurely");
    });

    let engine_b_c = engine_b.clone();
    let dst_dir_c = dst_temp.path().to_path_buf();
    let sas_b = tokio::spawn(async move {
        while let Ok(ev) = events_b.recv().await {
            match ev {
                EngineEvent::SasReady { session, .. } => {
                    let _ = engine_b_c.confirm_sas(session, true);
                }
                EngineEvent::IncomingOffer { session, .. } => {
                    let _ = engine_b_c.respond_to_offer(
                        session,
                        true,
                        Some(dst_dir_c.clone()),
                        CollisionPolicy::AutoRename,
                    );
                }
                EngineEvent::SessionCompleted { bytes, .. } => return bytes,
                EngineEvent::Error { message, .. } => panic!("Adaptive receiver error: {message}"),
                _ => {}
            }
        }
        panic!("Receiver stream ended prematurely");
    });

    let (bytes_a, bytes_b) = tokio::time::timeout(Duration::from_secs(30), async {
        tokio::join!(sas_a, sas_b)
    })
    .await
    .expect("adaptive E2E timed out");
    assert_eq!(bytes_a.unwrap(), payload.len() as u64);
    assert_eq!(bytes_b.unwrap(), payload.len() as u64);

    let received = std::fs::read(dst_temp.path().join("adaptive_e2e.bin")).unwrap();
    assert_eq!(received, payload);

    engine_a.shutdown();
    engine_b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_trusted_default_auto_accept_blocks_executables() {
    use pb_crypto::{IdentityKeyPair, PeerRecord, TrustStore};

    let temp_dir = tempdir().unwrap();
    let src_dir = temp_dir.path().join("src");
    let dst_dir = temp_dir.path().join("dst");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();

    let safe_file = src_dir.join("notes.txt");
    let exe_file = src_dir.join("setup.exe");
    std::fs::write(&safe_file, b"hello trusted peer").unwrap();
    std::fs::write(&exe_file, b"MZ-fake-executable-bytes").unwrap();

    let id_a = IdentityKeyPair::generate().unwrap();
    let id_b = IdentityKeyPair::generate().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let mut store_a = TrustStore::new();
    store_a.insert(PeerRecord {
        peer_id: id_b.peer_id(),
        static_pub: *id_b.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "TrustedReceiver".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    // Trust Peer A with auto_accept_policy = None (must default to safe AutoAcceptPolicy)
    let mut store_b = TrustStore::new();
    store_b.insert(PeerRecord {
        peer_id: id_a.peer_id(),
        static_pub: *id_a.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "TrustedSender".into(),
        level: TrustLevel::Trusted,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let engine_a = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "TrustedSender".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("dst_a"),
            ..Default::default()
        },
        id_a,
        store_a,
    )
    .await
    .unwrap();

    let engine_b = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "TrustedReceiver".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: dst_dir.clone(),
            ..Default::default()
        },
        id_b,
        store_b,
    )
    .await
    .unwrap();

    let mut events_b = engine_b.subscribe_events();
    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 200_000_000,
    };

    // 1. Safe file must auto-accept without emitting IncomingOffer
    engine_a
        .send_files(vec![candidate.clone()], vec![safe_file], None)
        .await
        .unwrap();

    timeout(Duration::from_secs(10), async {
        loop {
            match events_b.recv().await {
                Ok(EngineEvent::IncomingOffer { .. }) => {
                    panic!("Safe file from Trusted peer with default policy must auto-accept!");
                }
                Ok(EngineEvent::SessionCompleted { files: 1, .. }) => break,
                _ => {}
            }
        }
    })
    .await
    .expect("Timed out waiting for auto-accepted safe file");
    assert_eq!(
        std::fs::read(dst_dir.join("notes.txt")).unwrap(),
        b"hello trusted peer"
    );

    // 2. Executable (.exe) from the SAME Trusted peer MUST still emit IncomingOffer
    engine_a
        .send_files(vec![candidate], vec![exe_file], None)
        .await
        .unwrap();

    let prompted_session = timeout(Duration::from_secs(10), async {
        loop {
            match events_b.recv().await {
                Ok(EngineEvent::IncomingOffer { session, .. }) => return session,
                Ok(EngineEvent::SessionCompleted { .. }) => {
                    panic!("Executable .exe MUST NOT auto-accept even from Trusted peer!");
                }
                _ => {}
            }
        }
    })
    .await
    .expect("Timed out waiting for IncomingOffer on executable file");

    engine_b
        .respond_to_offer(prompted_session, false, None, CollisionPolicy::AutoRename)
        .unwrap();

    engine_a.shutdown();
    engine_b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_incoming_visibility_trusted_only_and_hidden() {
    use pb_core::IncomingVisibility;
    use pb_crypto::{IdentityKeyPair, PeerRecord, TrustStore};

    let temp_dir = tempdir().unwrap();
    let src_file = temp_dir.path().join("hello.txt");
    std::fs::write(&src_file, b"visibility test").unwrap();

    let id_stranger = IdentityKeyPair::generate().unwrap();
    let id_trusted = IdentityKeyPair::generate().unwrap();
    let id_receiver = IdentityKeyPair::generate().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let mut rx_store = TrustStore::new();
    rx_store.insert(PeerRecord {
        peer_id: id_trusted.peer_id(),
        static_pub: *id_trusted.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "TrustedSender".into(),
        level: TrustLevel::Trusted,
        auto_accept_policy: Some(AutoAcceptPolicy::default()),
        pair_secret: None,
    });

    let mut trusted_store = TrustStore::new();
    trusted_store.insert(PeerRecord {
        peer_id: id_receiver.peer_id(),
        static_pub: *id_receiver.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "Receiver".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let rx_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Receiver".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("rx_dst"),
            ..Default::default()
        },
        id_receiver,
        rx_store,
    )
    .await
    .unwrap();
    rx_engine.set_incoming_visibility(IncomingVisibility::TrustedOnly);

    let stranger_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Stranger".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("s_dst"),
            ..Default::default()
        },
        id_stranger,
        TrustStore::new(),
    )
    .await
    .unwrap();

    let trusted_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "TrustedSender".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("t_dst"),
            ..Default::default()
        },
        id_trusted,
        trusted_store,
    )
    .await
    .unwrap();

    let mut rx_events = rx_engine.subscribe_events();
    let cand = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), rx_engine.local_port()),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 100_000_000,
    };

    // 1. Stranger must be rejected in TrustedOnly mode without firing SasReady or IncomingOffer
    let _s1 = stranger_engine
        .send_files(vec![cand.clone()], vec![src_file.clone()], None)
        .await
        .unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            match rx_events.recv().await {
                Ok(EngineEvent::SasReady { .. }) | Ok(EngineEvent::IncomingOffer { .. }) => {
                    panic!("Untrusted peer must not trigger SAS or Offer in TrustedOnly mode");
                }
                Ok(EngineEvent::Error { .. }) => break,
                _ => {}
            }
        }
    })
    .await
    .expect("Stranger should fail with Auth error on receiver");

    // 2. Trusted peer must succeed in TrustedOnly mode
    let _s2 = trusted_engine
        .send_files(vec![cand.clone()], vec![src_file.clone()], None)
        .await
        .unwrap();
    timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(EngineEvent::SessionCompleted { files: 1, .. }) = rx_events.recv().await {
                break;
            }
        }
    })
    .await
    .expect("Trusted peer should complete in TrustedOnly mode");

    // 3. Hidden mode must reject even Trusted peers
    rx_engine.set_incoming_visibility(IncomingVisibility::Hidden);
    let _s3 = trusted_engine
        .send_files(vec![cand], vec![src_file], None)
        .await
        .unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            match rx_events.recv().await {
                Ok(EngineEvent::IncomingOffer { .. })
                | Ok(EngineEvent::SessionCompleted { .. }) => {
                    panic!("Hidden mode must reject all incoming connections");
                }
                Ok(EngineEvent::Error { .. }) => break,
                _ => {}
            }
        }
    })
    .await
    .expect("Hidden receiver should reject trusted peer");

    stranger_engine.shutdown();
    trusted_engine.shutdown();
    rx_engine.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_clipboard_policy_staging_and_ttl_sweeper() {
    use pb_crypto::{IdentityKeyPair, PeerRecord, TrustStore};
    use pb_storage::SourceInput;
    use std::sync::Arc;

    let temp_dir = tempdir().unwrap();
    let rx_downloads = temp_dir.path().join("downloads");
    let rx_clip_pending = temp_dir.path().join("clipboard_pending");

    let id_tx = IdentityKeyPair::generate().unwrap();
    let id_rx = IdentityKeyPair::generate().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let mut tx_store = TrustStore::new();
    tx_store.insert(PeerRecord {
        peer_id: id_rx.peer_id(),
        static_pub: *id_rx.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "Rx".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    // Trusted peer: auto_accept_files = true, auto_accept_clipboard = false initially
    let mut rx_store = TrustStore::new();
    rx_store.insert(PeerRecord {
        peer_id: id_tx.peer_id(),
        static_pub: *id_tx.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "Tx".into(),
        level: TrustLevel::Trusted,
        auto_accept_policy: Some(AutoAcceptPolicy {
            auto_accept_files: true,
            auto_accept_clipboard: false,
            auto_copy_clipboard: false,
            ..AutoAcceptPolicy::default()
        }),
        pair_secret: None,
    });

    let tx_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Tx".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("tx_dst"),
            ..Default::default()
        },
        id_tx,
        tx_store,
    )
    .await
    .unwrap();

    let rx_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Rx".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: rx_downloads.clone(),
            ..Default::default()
        },
        id_rx,
        rx_store,
    )
    .await
    .unwrap();
    rx_engine.set_clipboard_pending_dir(rx_clip_pending.clone());

    let mut rx_events = rx_engine.subscribe_events();
    let cand = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), rx_engine.local_port()),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 100_000_000,
    };

    // 1. With auto_accept_clipboard = false, clipboard payload must prompt IncomingOffer { is_clipboard: true }
    let clip_input = vec![SourceInput::Memory {
        name: "clip.pbnote.txt".into(),
        data: Arc::from(&b"https://peerbolt.example"[..]),
        mtime_ns: 0,
    }];
    let _s1 = tx_engine
        .send_inputs_with_options(vec![cand.clone()], clip_input, None, None, true)
        .await
        .unwrap();

    let prompted_session = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(EngineEvent::IncomingOffer {
                session,
                is_clipboard,
                ..
            }) = rx_events.recv().await
            {
                assert!(is_clipboard, "Clipboard offer must carry is_clipboard=true");
                return session;
            }
        }
    })
    .await
    .expect("Expected manual IncomingOffer when auto_accept_clipboard=false");
    rx_engine
        .respond_to_offer(
            prompted_session,
            false,
            None,
            pb_core::CollisionPolicy::AutoRename,
        )
        .unwrap();

    // Wait for declined session teardown before dialing the second session back-to-back (N1)
    timeout(Duration::from_secs(5), async {
        loop {
            match rx_events.recv().await {
                Ok(EngineEvent::Error { session, .. }) if session == Some(prompted_session) => {
                    break
                }
                Ok(EngineEvent::SessionStateChanged {
                    session,
                    state: pb_core::SessionState::Failed,
                    ..
                }) if session == prompted_session => break,
                _ => {}
            }
        }
    })
    .await
    .expect("Declined clipboard offer should finish teardown cleanly");

    // 2. Enable auto_accept_clipboard + auto_copy_clipboard -> auto-accepts into clipboard_pending/
    {
        let ts = rx_engine.trust_store();
        let mut s = ts.lock().unwrap();
        let rec = s.get_mut(&tx_engine.peer_id()).unwrap();
        let pol = rec.auto_accept_policy.as_mut().unwrap();
        pol.auto_accept_clipboard = true;
        pol.auto_copy_clipboard = true;
    }

    let clip_input2 = vec![SourceInput::Memory {
        name: "clip2.pbnote.txt".into(),
        data: Arc::from(&b"copied payload"[..]),
        mtime_ns: 0,
    }];
    let _s2 = tx_engine
        .send_inputs_with_options(vec![cand], clip_input2, None, None, true)
        .await
        .unwrap();

    let mut saw_auto_copy = false;
    timeout(Duration::from_secs(10), async {
        loop {
            match rx_events.recv().await {
                Ok(EngineEvent::IncomingOffer { .. }) => {
                    panic!("auto_accept_clipboard=true should not prompt");
                }
                Ok(EngineEvent::SessionStateChanged {
                    detail: Some(d), ..
                }) => {
                    if d.contains(r#""is_clipboard":true"#) && d.contains(r#""auto_copy":true"#) {
                        saw_auto_copy = true;
                    }
                }
                Ok(EngineEvent::SessionCompleted { files: 1, .. }) => break,
                _ => {}
            }
        }
    })
    .await
    .expect("Clipboard auto-accept transfer should complete");

    assert!(
        saw_auto_copy,
        "Expected auto_copy metadata on Manifest state"
    );
    assert!(
        rx_clip_pending.join("clip2.pbnote.txt").exists(),
        "Clipboard file must land in private clipboard_pending/ dir"
    );
    assert!(
        !rx_downloads.join("clip2.pbnote.txt").exists(),
        "Clipboard file must not clutter user Downloads dir"
    );

    // 3. TTL sweeper removes items older than max_age (0s removes immediately)
    let removed =
        PeerboltEngine::sweep_expired_clipboard_pending(&rx_clip_pending, Duration::from_secs(0));
    assert!(removed >= 1);
    assert!(!rx_clip_pending.join("clip2.pbnote.txt").exists());

    tx_engine.shutdown();
    rx_engine.shutdown();
}

#[tokio::test]
async fn test_nested_small_file_pack_cancel_and_delete_zero_leak() {
    let sender_dest = tempdir().unwrap();
    let src_dir = tempdir().unwrap();
    let dst_dir = tempdir().unwrap();

    // Multi-nested folder tree of small files (packed) + uncompressible 32 MiB file
    // so .part allocation is active when Cancel & Delete fires.
    let nested_root = src_dir.path().join("project_tree");
    for d in ["a/b/c", "x/y/z", "docs/specs"] {
        let p = nested_root.join(d);
        std::fs::create_dir_all(&p).unwrap();
        for i in 0..8 {
            std::fs::write(
                p.join(format!("note_{i}.txt")),
                format!("nested small payload {d}/{i}"),
            )
            .unwrap();
        }
    }
    let big_dir = nested_root.join("media/raw");
    std::fs::create_dir_all(&big_dir).unwrap();
    let mut big_data = vec![0u8; 32 * 1024 * 1024];
    let mut state: u64 = 0xD1B5_4A32_D192_ED03;
    for chunk in big_data.chunks_mut(8) {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let bytes = state.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    std::fs::write(big_dir.join("clip_32mb.bin"), big_data).unwrap();

    let cfg_b = EngineConfig {
        display_name: "CancelReceiver".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(cfg_b).await.unwrap();

    let cfg_a = EngineConfig {
        display_name: "CancelSender".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: sender_dest.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_a = PeerboltEngine::start(cfg_a).await.unwrap();

    let mut rx_a = engine_a.subscribe_events();
    let mut rx_b = engine_b.subscribe_events();

    let candidate_b = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let _sess_a = engine_a
        .send_files(vec![candidate_b], vec![nested_root], None)
        .await
        .unwrap();

    // Confirm SAS on both sides, accept offer on receiver, then Cancel & Delete during streaming.
    // Note: engine.rs emits SessionState::Cancelled (not SessionCompleted) on user cancel.
    let mut rx_session: Option<u32> = None;
    let mut cancelled = false;
    let mut rx_done = false;

    timeout(Duration::from_secs(15), async {
        while !rx_done {
            tokio::select! {
                Ok(ev) = rx_a.recv() => {
                    if let EngineEvent::SasReady { session, .. } = ev {
                        let _ = engine_a.confirm_sas(session, true);
                    }
                }
                Ok(ev) = rx_b.recv() => {
                    match ev {
                        EngineEvent::SasReady { session, .. } => {
                            let _ = engine_b.confirm_sas(session, true);
                        }
                        EngineEvent::IncomingOffer { session, .. } => {
                            rx_session = Some(session);
                            let _ = engine_b.respond_to_offer(
                                session,
                                true,
                                None,
                                CollisionPolicy::AutoRename,
                            );
                        }
                        EngineEvent::SessionStateChanged { session, state, .. }
                            if rx_session == Some(session) =>
                        {
                            if !cancelled && state == pb_core::SessionState::Streaming {
                                cancelled = true;
                                let _ = engine_b.cancel_session(session, true);
                            } else if state == pb_core::SessionState::Cancelled {
                                rx_done = true;
                            }
                        }
                        EngineEvent::SessionCompleted { session, .. }
                            if rx_session == Some(session) =>
                        {
                            rx_done = true;
                        }
                        _ => {}
                    }
                }
            }
        }
    })
    .await
    .expect("cancel & delete E2E timed out");

    assert!(
        cancelled,
        "Expected receiver session to be cancelled mid-transfer"
    );

    fn collect_parts(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect_parts(&p, out);
                } else if p.extension().and_then(|e| e.to_str()) == Some("part") {
                    out.push(p);
                }
            }
        }
    }

    fn collect_empty_dirs(dir: &Path, is_root: bool, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let entries: Vec<_> = rd.flatten().collect();
        if entries.is_empty() && !is_root {
            out.push(dir.to_path_buf());
            return;
        }
        for entry in entries {
            let p = entry.path();
            if p.is_dir() {
                collect_empty_dirs(&p, false, out);
            }
        }
    }

    // Wait briefly for finalize_session()'s async cleanup_session_partials() to complete.
    let journal_path = dst_dir.path().join(".peerbolt.journal");
    let cleanup_deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        let mut leftover_parts = Vec::new();
        collect_parts(dst_dir.path(), &mut leftover_parts);
        let mut empty_dirs = Vec::new();
        collect_empty_dirs(dst_dir.path(), true, &mut empty_dirs);

        if leftover_parts.is_empty() && empty_dirs.is_empty() && !journal_path.exists() {
            break;
        }
        if std::time::Instant::now() >= cleanup_deadline {
            panic!(
                "Cancel & Delete leaked artifacts: parts={leftover_parts:?}, empty_dirs={empty_dirs:?}, journal_exists={}",
                journal_path.exists()
            );
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    engine_a.shutdown_and_wait().await;
    engine_b.shutdown_and_wait().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_blocked_peer_rejected_immediately_under_everyone_visibility() {
    use pb_crypto::{IdentityKeyPair, PeerRecord, TrustStore};

    let temp_dir = tempdir().unwrap();
    let src_dir = temp_dir.path().join("src");
    let dst_dir = temp_dir.path().join("dst");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let file_path = src_dir.join("spam.txt");
    std::fs::write(&file_path, b"unwanted payload").unwrap();

    let id_a = IdentityKeyPair::generate().unwrap();
    let id_b = IdentityKeyPair::generate().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let mut store_b = TrustStore::new();
    store_b.insert(PeerRecord {
        peer_id: id_a.peer_id(),
        static_pub: *id_a.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "OriginalBlockedName".into(),
        level: TrustLevel::Blocked,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let engine_a = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "RenamedSpammer".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: temp_dir.path().join("dst_a"),
            ..Default::default()
        },
        id_a,
        TrustStore::new(),
    )
    .await
    .unwrap();

    let engine_b = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "ReceiverB".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: dst_dir.clone(),
            ..Default::default()
        },
        id_b,
        store_b,
    )
    .await
    .unwrap();

    engine_b.set_incoming_visibility(pb_core::IncomingVisibility::Everyone);
    let mut events_b = engine_b.subscribe_events();
    let mut events_a = engine_a.subscribe_events();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine_b.local_port()),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 200_000_000,
    };

    let _ = engine_a
        .send_files(vec![candidate], vec![file_path], None)
        .await;

    let _ = timeout(Duration::from_millis(500), async {
        loop {
            tokio::select! {
                ev = events_b.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { .. }) => {
                            panic!("Blocked peer must NEVER reach SasReady!");
                        }
                        Ok(EngineEvent::IncomingOffer { .. }) => {
                            panic!("Blocked peer must NEVER reach IncomingOffer!");
                        }
                        Ok(EngineEvent::SessionCompleted { .. }) => {
                            panic!("Blocked peer must NEVER complete a session!");
                        }
                        _ => {}
                    }
                }
                ev = events_a.recv() => {
                    if let Ok(EngineEvent::SessionCompleted { .. }) = ev {
                        panic!("Blocked sender must NEVER complete a session!");
                    }
                }
            }
        }
    })
    .await;

    let rec = engine_b
        .trust_store()
        .lock()
        .unwrap()
        .get(&engine_a.peer_id())
        .cloned()
        .unwrap();
    assert_eq!(rec.last_display_name, "OriginalBlockedName");
    assert!(!dst_dir.join("spam.txt").exists());

    engine_a.shutdown();
    engine_b.shutdown();
}

#[tokio::test]
async fn test_happy_eyeballs_loser_before_msg1_does_not_emit_failed_or_disrupt_transfer() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let payload_path = src_dir.path().join("hello_race.bin");
    let payload = vec![0x42u8; 256 * 1024];
    std::fs::write(&payload_path, &payload).unwrap();

    let recv_cfg = EngineConfig {
        display_name: "Race Receiver".into(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir.path().to_path_buf(),
        ..Default::default()
    };
    let receiver = PeerboltEngine::start(recv_cfg).await.unwrap();
    let recv_port = receiver.local_port();
    let qr = receiver.generate_pairing_qr(
        "Peerbolt",
        "psk",
        pb_crypto::qr::WifiSecurity::Wpa2,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        300,
    );

    let send_cfg = EngineConfig {
        display_name: "Race Sender".into(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        ..Default::default()
    };
    let sender = PeerboltEngine::start(send_cfg).await.unwrap();

    let mut recv_events = receiver.subscribe_events();
    let mut send_events = sender.subscribe_events();

    // Simulate a losing Happy Eyeballs candidate: complete 64-byte Hello, then drop before Msg1.
    let mut loser =
        tokio::net::TcpStream::connect(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), recv_port))
            .await
            .unwrap();
    let dialer_hello = pb_proto::hello::Hello {
        proto_min: 1,
        proto_max: 1,
        role: pb_proto::hello::TransportRole::Dialer,
        cipher_caps: pb_crypto::local_cipher_caps(),
        feature_bits: pb_proto::hello::FEATURE_ZSTD,
        intent: pb_proto::hello::HelloIntent::QrPair,
        sas_commit: [0u8; 32],
        hint: [0u8; 16],
    };
    loser.write_all(&dialer_hello.encode()).await.unwrap();
    let mut listener_hello_buf = [0u8; pb_proto::limits::HELLO_LEN];
    loser.read_exact(&mut listener_hello_buf).await.unwrap();
    drop(loser);

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), recv_port),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };
    let _session = sender
        .send_files(vec![candidate], vec![payload_path], Some(qr))
        .await
        .unwrap();

    let recv_handle = tokio::spawn(async move {
        let mut completed = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_secs(10), recv_events.recv()).await {
                Ok(Ok(EngineEvent::IncomingOffer { session, .. })) => {
                    receiver
                        .respond_to_offer(session, true, None, CollisionPolicy::Overwrite)
                        .unwrap();
                }
                Ok(Ok(EngineEvent::SessionStateChanged {
                    state: pb_core::SessionState::Failed,
                    detail,
                    ..
                })) => {
                    panic!("Unexpected receiver SessionState::Failed from connect-race loser: {detail:?}");
                }
                Ok(Ok(EngineEvent::Error { message, .. })) => {
                    panic!(
                        "Unexpected receiver EngineEvent::Error from connect-race loser: {message}"
                    );
                }
                Ok(Ok(EngineEvent::SessionCompleted { .. })) => {
                    completed = true;
                    break;
                }
                Ok(Ok(_)) => {}
                _ => break,
            }
        }
        receiver.shutdown_and_wait().await;
        assert!(completed, "Receiver must complete transfer cleanly");
    });

    let send_handle = tokio::spawn(async move {
        let mut completed = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_secs(10), send_events.recv()).await {
                Ok(Ok(EngineEvent::SessionStateChanged {
                    state: pb_core::SessionState::Failed,
                    detail,
                    ..
                })) => {
                    panic!("Unexpected sender SessionState::Failed: {detail:?}");
                }
                Ok(Ok(EngineEvent::SessionCompleted { .. })) => {
                    completed = true;
                    break;
                }
                Ok(Ok(_)) => {}
                _ => break,
            }
        }
        sender.shutdown_and_wait().await;
        assert!(completed, "Sender must complete transfer cleanly");
    });

    let (r_res, s_res) = tokio::join!(recv_handle, send_handle);
    r_res.unwrap();
    s_res.unwrap();

    let received = std::fs::read(dst_dir.path().join("hello_race.bin")).unwrap();
    assert_eq!(received, payload);
}
