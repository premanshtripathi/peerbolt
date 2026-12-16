// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Pre-Auth DoS Limiter and rogue connection rejection tests.
//!
//! Defined in `docs/PLAN_V2.md` (§5.4, §5.7).
//! Tests according to TASK 1.6:
//! - Test 3: Pre-Auth DoS Limiter & Rogue Data Connection Rejection.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use pb_core::limiter::{LimiterError, PreAuthLimiter};
use pb_core::{CollisionPolicy, EngineConfig, PeerboltEngine};
use pb_crypto::kdf::data_psk;
use pb_crypto::noise::{data_prologue, DataDialerHandshake, JoinPayload, MAX_HANDSHAKE_MSG_LEN};
use pb_proto::hello::{
    CipherSuite, Hello, HelloIntent, TransportRole, CIPHER_AES_GCM_HW, CIPHER_CHACHA20_POLY1305,
    FEATURE_MULTIPATH,
};

#[test]
fn test_pre_auth_limiter_concurrency_and_rate_limits() {
    let limiter = PreAuthLimiter::new();
    let ip: IpAddr = "192.168.1.50".parse().unwrap();

    // 1. Concurrent unauthenticated connections capped at 2 per source key (§5.7)
    let g1 = limiter.acquire_connection(ip).unwrap();
    let _g2 = limiter.acquire_connection(ip).unwrap();
    assert_eq!(
        limiter.acquire_connection(ip).unwrap_err(),
        LimiterError::SourceConcurrentLimitExceeded
    );

    // Dropping g1 frees a slot
    drop(g1);
    let _g3 = limiter.acquire_connection(ip).unwrap();

    // 2. Handshake rate limit capped at 3 per second per source (§5.7)
    let ip2: IpAddr = "10.0.0.99".parse().unwrap();
    // 3 rapid requests allowed
    let r1 = limiter.acquire_connection(ip2).unwrap();
    drop(r1);
    let r2 = limiter.acquire_connection(ip2).unwrap();
    drop(r2);
    let r3 = limiter.acquire_connection(ip2).unwrap();
    drop(r3);

    // 4th request in same 1-second window hits rate limit
    let err = limiter.acquire_connection(ip2).unwrap_err();
    assert_eq!(err, LimiterError::SourceRateLimitExceeded);

    // 3. Global concurrent unauthenticated connections capped at 16 (§5.7)
    let global_limiter = PreAuthLimiter::new();
    let mut guards = Vec::new();
    for i in 1..=16 {
        let test_ip: IpAddr = format!("10.1.{}.1", i).parse().unwrap();
        guards.push(global_limiter.acquire_connection(test_ip).unwrap());
    }
    let overflow_ip: IpAddr = "10.1.17.1".parse().unwrap();
    assert_eq!(
        global_limiter.acquire_connection(overflow_ip).unwrap_err(),
        LimiterError::GlobalConcurrentLimitExceeded
    );

    // 4. Session admission limits: at most 1 active incoming transfer session and 4 pending offers (§5.7)
    let _active_sess = global_limiter.acquire_active_session().unwrap();
    assert!(global_limiter.acquire_active_session().is_err());

    let mut pending_offers = Vec::new();
    for _ in 0..4 {
        pending_offers.push(global_limiter.acquire_pending_offer().unwrap());
    }
    assert!(global_limiter.acquire_pending_offer().is_err());
}

#[tokio::test]
async fn test_rogue_data_connection_rejected_by_listener() {
    let dst_temp = tempdir().unwrap();

    let config = EngineConfig {
        display_name: "Security Engine".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 1,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine = PeerboltEngine::start(config).await.unwrap();
    let engine_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine.local_port());

    // ==========================================
    // Case A: JoinData with unknown/bogus session_id
    // ==========================================
    let mut rogue_stream = TcpStream::connect(engine_addr).await.unwrap();
    let bogus_session_id = [
        0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
        0x0c,
    ];

    let rogue_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: bogus_session_id,
    };

    rogue_stream.write_all(&rogue_hello.encode()).await.unwrap();

    // Listener must immediately close the connection (§5.4: unknown session_id closes immediately)
    let mut read_buf = [0u8; 64];
    let res = timeout(Duration::from_secs(3), rogue_stream.read(&mut read_buf))
        .await
        .unwrap();
    // 0 bytes read means clean EOF / connection closed by listener
    assert_eq!(
        res.unwrap(),
        0,
        "Listener must close stream for unknown session_id"
    );

    // ==========================================
    // Case B: JoinData with valid session_id but wrong PSK
    // ==========================================
    let real_session_id: [u8; 16] = [0x55; 16];
    let real_handshake_hash: [u8; 32] = [0xaa; 32];
    let wrong_psk: [u8; 32] = [0xee; 32];
    let dialer_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: real_session_id,
    };
    let listener_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Listener,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: real_session_id,
    };
    let dt_prologue = data_prologue(&dialer_hello.encode(), &listener_hello.encode());

    // Dialer uses wrong PSK
    let mut rogue_handshake =
        DataDialerHandshake::new(CipherSuite::ChaCha20Poly1305, &wrong_psk, &dt_prologue).unwrap();
    let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len = rogue_handshake
        .write_msg1(
            &JoinPayload {
                conn_index: 1,
                path_hint: "tcp".into(),
            },
            &mut msg1_buf,
        )
        .unwrap();

    // Correct listener PSK derived from h and session_id
    let correct_psk = data_psk(&real_handshake_hash, &real_session_id, 1);
    let mut listener_handshake = pb_crypto::noise::DataListenerHandshake::new(
        CipherSuite::ChaCha20Poly1305,
        &correct_psk,
        &dt_prologue,
    )
    .unwrap();

    // Listener must fail authentication on message 1 (§5.4)
    let read_res = listener_handshake.read_msg1(&msg1_buf[..len]);
    assert!(
        read_res.is_err(),
        "Listener must reject wrong PSK on Message 1"
    );

    engine.shutdown();
}

#[tokio::test]
async fn test_tofu_key_changed_emits_warning_and_blocks_silent_trust() {
    use pb_core::{EngineEvent, SessionState};
    use pb_crypto::identity::IdentityKeyPair;
    use pb_crypto::trust::{PeerRecord, TrustLevel, TrustStore};
    use pb_net::race::CandidateAddr;
    use pb_net::LinkClass;

    let rx_dir = tempdir().unwrap();
    let tx_dir = tempdir().unwrap();
    let payload_file = tx_dir.path().join("hello.txt");
    std::fs::write(&payload_file, b"tofu check payload").unwrap();

    // Receiver already trusted an older key for "Alice Phone"
    let old_alice = IdentityKeyPair::generate().unwrap();
    let mut rx_trust = TrustStore::new();
    rx_trust.insert(PeerRecord {
        peer_id: old_alice.peer_id(),
        static_pub: *old_alice.public_key(),
        first_seen: 100,
        last_seen: 100,
        last_display_name: "Alice Phone".to_string(),
        level: TrustLevel::Trusted,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let rx_id = IdentityKeyPair::generate().unwrap();
    let receiver = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Receiver".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: rx_dir.path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1,
            durability: pb_core::DurabilityMode::Safe,
        },
        rx_id,
        rx_trust,
    )
    .await
    .unwrap();

    // New sender uses the same display name "Alice Phone" with a DIFFERENT static key
    let sender = PeerboltEngine::start(EngineConfig {
        display_name: "Alice Phone".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tx_dir.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 1,
        durability: pb_core::DurabilityMode::Safe,
    })
    .await
    .unwrap();

    let mut rx_events = receiver.subscribe_events();
    let mut tx_events = sender.subscribe_events();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), receiver.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let _tx_session = sender
        .send_files(vec![candidate], vec![payload_file], None)
        .await
        .unwrap();

    let mut saw_key_changed = false;
    let mut rx_failed = false;

    timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                ev = rx_events.recv() => {
                    match ev {
                        Ok(EngineEvent::SasReady { session, key_changed_warning, .. }) => {
                            saw_key_changed = key_changed_warning;
                            let _ = receiver.confirm_sas(session, false);
                        }
                        Ok(EngineEvent::SessionStateChanged { state: SessionState::Failed, .. }) => {
                            rx_failed = true;
                            if saw_key_changed {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                ev = tx_events.recv() => {
                    if let Ok(EngineEvent::SasReady { session, .. }) = ev {
                        let _ = sender.confirm_sas(session, true);
                    }
                }
            }
        }
    })
    .await
    .expect("TOFU key-change test timed out");

    assert!(
        saw_key_changed,
        "Receiver must flag key_changed_warning = true"
    );
    assert!(rx_failed, "Rejected key-changed SAS must fail the session");

    sender.shutdown();
    receiver.shutdown();
}

#[tokio::test]
async fn test_offer_spam_admission_caps_and_clean_journal_removal() {
    use pb_core::{EngineEvent, SessionState};
    use pb_crypto::identity::IdentityKeyPair;
    use pb_crypto::trust::{PeerRecord, TrustLevel, TrustStore};
    use pb_net::race::CandidateAddr;
    use pb_net::LinkClass;

    let rx_dir = tempdir().unwrap();
    let tx_dir = tempdir().unwrap();
    let file_path = tx_dir.path().join("item.txt");
    std::fs::write(&file_path, b"admission control payload").unwrap();

    let rx_id = IdentityKeyPair::generate().unwrap();
    let tx_id = IdentityKeyPair::generate().unwrap();

    let mut rx_trust = TrustStore::new();
    rx_trust.insert(PeerRecord {
        peer_id: tx_id.peer_id(),
        static_pub: *tx_id.public_key(),
        first_seen: 1,
        last_seen: 1,
        last_display_name: "Trusted Sender".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });
    let mut tx_trust = TrustStore::new();
    tx_trust.insert(PeerRecord {
        peer_id: rx_id.peer_id(),
        static_pub: *rx_id.public_key(),
        first_seen: 1,
        last_seen: 1,
        last_display_name: "Receiver".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let receiver = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Receiver".into(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: rx_dir.path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1,
            durability: pb_core::DurabilityMode::Safe,
        },
        rx_id,
        rx_trust,
    )
    .await
    .unwrap();

    let sender = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Trusted Sender".into(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: tx_dir.path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1,
            durability: pb_core::DurabilityMode::Safe,
        },
        tx_id,
        tx_trust,
    )
    .await
    .unwrap();

    // Hold 3 pending offer slots so 1 real incoming offer fills the 4th slot (§5.7)
    let limiter = receiver.limiter();
    let g1 = limiter.acquire_pending_offer().unwrap();
    let g2 = limiter.acquire_pending_offer().unwrap();
    let g3 = limiter.acquire_pending_offer().unwrap();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), receiver.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };

    let mut rx_events = receiver.subscribe_events();
    let mut tx_events = sender.subscribe_events();

    let first_tx_session = sender
        .send_files(vec![candidate.clone()], vec![file_path.clone()], None)
        .await
        .unwrap();

    // Wait for first incoming offer to reach receiver and claim slot #4
    let first_rx_session = timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(EngineEvent::IncomingOffer { session, .. }) = rx_events.recv().await {
                break session;
            }
        }
    })
    .await
    .expect("First offer should arrive");
    assert_eq!(limiter.pending_offer_count(), 4);

    // 5th concurrent offer must be rejected while all 4 pending offer slots are occupied
    // (either immediately at Hello admission check or via OfferReply(Busy) -> SessionState::Failed)
    match sender
        .send_files(vec![candidate], vec![file_path], None)
        .await
    {
        Err(_) => {}
        Ok(spam_session) => {
            timeout(Duration::from_secs(5), async {
                loop {
                    if let Ok(EngineEvent::SessionStateChanged {
                        session,
                        state: SessionState::Failed,
                        ..
                    }) = tx_events.recv().await
                    {
                        if session == spam_session {
                            break;
                        }
                    }
                }
            })
            .await
            .expect("5th concurrent offer must be rejected when pending offer queue is full");
        }
    }

    // Release external guards and accept the first offer -> promotes pending -> active -> completes
    drop((g1, g2, g3));
    receiver
        .respond_to_offer(first_rx_session, true, None, CollisionPolicy::AutoRename)
        .unwrap();

    let mut tx_done = false;
    let mut rx_done = false;
    timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                ev = rx_events.recv() => {
                    if let Ok(EngineEvent::SessionCompleted { session, .. }) = ev {
                        if session == first_rx_session {
                            rx_done = true;
                            if tx_done { break; }
                        }
                    }
                }
                ev = tx_events.recv() => {
                    if let Ok(EngineEvent::SessionCompleted { session, .. }) = ev {
                        if session == first_tx_session {
                            tx_done = true;
                            if rx_done { break; }
                        }
                    }
                }
            }
        }
    })
    .await
    .expect("Accepted offer must complete cleanly");

    assert_eq!(limiter.pending_offer_count(), 0);
    assert_eq!(limiter.active_session_count(), 0);
    assert!(rx_dir.path().join("item.txt").exists());
    assert!(
        !rx_dir.path().join(".peerbolt.journal").exists(),
        "Orphan .peerbolt.journal must be cleaned after clean transfer completion"
    );

    sender.shutdown();
    receiver.shutdown();
}

#[test]
fn test_tofu_evicts_replaced_key_by_display_name() {
    let old_id = pb_crypto::identity::IdentityKeyPair::generate().unwrap();
    let old_pid = pb_crypto::identity::PeerId::from_public_key(&old_id.static_pub);
    let new_id = pb_crypto::identity::IdentityKeyPair::generate().unwrap();
    let new_pid = pb_crypto::identity::PeerId::from_public_key(&new_id.static_pub);

    let mut store = pb_crypto::trust::TrustStore::new();
    store.insert(pb_crypto::trust::PeerRecord {
        peer_id: old_pid,
        static_pub: old_id.static_pub,
        first_seen: 100,
        last_seen: 100,
        last_display_name: "SharedHostName".into(),
        level: pb_crypto::trust::TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    store.remove_by_display_name_except("SharedHostName", &new_pid);
    store.insert(pb_crypto::trust::PeerRecord {
        peer_id: new_pid,
        static_pub: new_id.static_pub,
        first_seen: 200,
        last_seen: 200,
        last_display_name: "SharedHostName".into(),
        level: pb_crypto::trust::TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    assert!(
        matches!(
            store.check_peer(&old_pid, &old_id.static_pub, Some("SharedHostName")),
            pb_crypto::trust::PeerVerificationResult::KeyChanged { .. }
        ),
        "Evicted old key must trigger KeyChanged if re-presented"
    );
}

#[tokio::test]
async fn test_remote_sender_cancel_dismisses_pending_receiver_offer_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    let dst_dir = dir.path().join("dst");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();

    let src_file = src_dir.join("cancel_me.bin");
    std::fs::write(&src_file, vec![0x42u8; 64 * 1024]).unwrap();

    let sender_id = pb_crypto::identity::IdentityKeyPair::generate().unwrap();
    let recv_id = pb_crypto::identity::IdentityKeyPair::generate().unwrap();
    let sender_pid = pb_crypto::identity::PeerId::from_public_key(&sender_id.static_pub);
    let recv_pid = pb_crypto::identity::PeerId::from_public_key(&recv_id.static_pub);

    let mut sender_trust = pb_crypto::trust::TrustStore::new();
    sender_trust.insert(pb_crypto::trust::PeerRecord {
        peer_id: recv_pid,
        static_pub: recv_id.static_pub,
        first_seen: 100,
        last_seen: 100,
        last_display_name: "CancelReceiver".into(),
        level: pb_crypto::trust::TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });
    let mut recv_trust = pb_crypto::trust::TrustStore::new();
    recv_trust.insert(pb_crypto::trust::PeerRecord {
        peer_id: sender_pid,
        static_pub: sender_id.static_pub,
        first_seen: 100,
        last_seen: 100,
        last_display_name: "CancelSender".into(),
        level: pb_crypto::trust::TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    let recv_engine = pb_core::PeerboltEngine::start_with_state(
        pb_core::EngineConfig {
            display_name: "CancelReceiver".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dst_dir,
            ..Default::default()
        },
        recv_id,
        recv_trust,
    )
    .await
    .unwrap();
    let sender_engine = pb_core::PeerboltEngine::start_with_state(
        pb_core::EngineConfig {
            display_name: "CancelSender".into(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dir.path().join("sender_dst"),
            ..Default::default()
        },
        sender_id,
        sender_trust,
    )
    .await
    .unwrap();

    let mut recv_events = recv_engine.subscribe_events();
    let addr: std::net::SocketAddr = format!("127.0.0.1:{}", recv_engine.local_port())
        .parse()
        .unwrap();
    let candidate = pb_net::race::CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: addr,
        link_class: pb_net::LinkClass::WiredEthernet1G,
        est_bps: 1_000_000_000,
    };
    let sender_session = sender_engine
        .send_files(vec![candidate], vec![src_file], None)
        .await
        .unwrap();

    let offer_session = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            if let Ok(pb_core::EngineEvent::IncomingOffer { session, .. }) =
                recv_events.recv().await
            {
                return session;
            }
        }
    })
    .await
    .expect("Receiver must emit IncomingOffer");

    sender_engine.cancel_session(sender_session, false).unwrap();

    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if let Ok(pb_core::EngineEvent::SessionStateChanged { session, state, .. }) =
                recv_events.recv().await
            {
                if session == offer_session && state == pb_core::SessionState::Cancelled {
                    return;
                }
            }
        }
    })
    .await
    .expect("Receiver pending offer must cancel immediately when sender disconnects");

    sender_engine.shutdown();
    recv_engine.shutdown();
}
