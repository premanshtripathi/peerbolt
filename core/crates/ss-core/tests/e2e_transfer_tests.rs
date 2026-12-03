//! End-to-end integration tests for `SecureShareEngine`.
//!
//! Tests according to TASK 1.6:
//! - Test 1: Full Engine-to-Engine Localhost Transfer with SAS Confirmation.
//! - Test 2: Zero-Prompt QR Pairing & Trusted Auto-Accept Transfer.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

use ss_core::{CollisionPolicy, EngineConfig, EngineEvent, SecureShareEngine};
use ss_crypto::qr::WifiSecurity;
use ss_crypto::trust::{AutoAcceptPolicy, TrustLevel};
use ss_net::race::CandidateAddr;
use ss_net::LinkClass;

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
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_b = SecureShareEngine::start(config_b).await.unwrap();

    // 2. Initialize Engine A (Dialer / Sender)
    let config_a = EngineConfig {
        display_name: "Engine A (Sender)".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 3,
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_a = SecureShareEngine::start(config_a).await.unwrap();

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
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_b = SecureShareEngine::start(config_b).await.unwrap();

    // 2. Start Engine A (Dialer)
    let config_a = EngineConfig {
        display_name: "Sender A".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_a = SecureShareEngine::start(config_a).await.unwrap();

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

    // Peer is now recorded as Verified in TrustStore
    let peer_a_id = engine_a.peer_id();
    {
        let store = engine_b.trust_store();
        let mut s = store.lock().unwrap();
        let record = s
            .get_mut(&peer_a_id)
            .expect("Peer A should be in TrustStore");
        assert_eq!(record.level, TrustLevel::Verified);

        // Promote Peer A to Trusted with an AutoAcceptPolicy (§5.6)
        record.level = TrustLevel::Trusted;
        record.auto_accept_policy = Some(AutoAcceptPolicy {
            max_session_bytes: 100 * 1024 * 1024,
            denied_extensions: vec!["exe".into()],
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
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_b = SecureShareEngine::start(config_b).await.unwrap();
    let b_port = engine_b.local_port();

    let config_a = EngineConfig {
        display_name: "Adaptive Sender".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tempdir().unwrap().path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 0,
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine_a = SecureShareEngine::start(config_a).await.unwrap();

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
    use ss_crypto::{IdentityKeyPair, PeerRecord, TrustStore};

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

    let engine_a = SecureShareEngine::start_with_state(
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

    let engine_b = SecureShareEngine::start_with_state(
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
    assert_eq!(std::fs::read(dst_dir.join("notes.txt")).unwrap(), b"hello trusted peer");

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
