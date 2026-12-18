// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use pb_core::{EngineConfig, EngineEvent, IncomingVisibility, PeerboltEngine};
use pb_crypto::TrustLevel;
use pb_net::{CandidateAddr, LinkClass};

async fn make_engine(name: &str, dir: &std::path::Path) -> PeerboltEngine {
    let cfg = EngineConfig {
        display_name: name.to_string(),
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        listen_port: 0,
        default_dest_dir: dir.to_path_buf(),
        ..EngineConfig::default()
    };
    PeerboltEngine::start(cfg).await.unwrap()
}

fn addr_for(engine: &PeerboltEngine) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine.local_port())
}

fn candidate(addr: SocketAddr) -> Vec<CandidateAddr> {
    vec![CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: addr,
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 1_000_000_000,
    }]
}

#[tokio::test]
async fn test_probe_peer_everyone_returns_device_info() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("Linux Laptop", dir_a.path()).await;
    let listener = make_engine("Pixel Phone", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::Everyone);
    let addr = addr_for(&listener);
    let mut listener_rx = listener.subscribe_events();

    let res = dialer
        .probe_peer(candidate(addr), Duration::from_secs(3))
        .await
        .unwrap();
    assert_eq!(res.resolved_addr, addr);
    assert_eq!(res.display_name.as_deref(), Some("Pixel Phone"));
    assert_eq!(res.trust_level, TrustLevel::Unknown);
    assert!(!res.visibility_restricted);
    assert_eq!(res.peer_id, listener.peer_id());

    tokio::time::sleep(Duration::from_millis(80)).await;
    while let Ok(evt) = listener_rx.try_recv() {
        assert!(!matches!(
            evt,
            EngineEvent::SasReady { .. } | EngineEvent::IncomingOffer { .. }
        ));
    }
    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_probe_peer_hidden_rejected() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("Linux Laptop", dir_a.path()).await;
    let listener = make_engine("Hidden Phone", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::Hidden);
    let addr = addr_for(&listener);

    assert!(dialer
        .probe_peer(candidate(addr), Duration::from_secs(2))
        .await
        .is_err());
    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_probe_peer_trusted_only_hides_name_for_untrusted() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("Stranger", dir_a.path()).await;
    let listener = make_engine("Private Phone", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::TrustedOnly);
    let addr = addr_for(&listener);

    let res = dialer
        .probe_peer(candidate(addr), Duration::from_secs(3))
        .await
        .unwrap();
    assert_eq!(res.display_name, None);
    assert!(res.visibility_restricted);
    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_pair_peer_mutual_sas_promotes_both_to_trusted() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("Ubuntu Desktop", dir_a.path()).await;
    let listener = make_engine("Vivo Phone", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::Everyone);
    let addr = addr_for(&listener);
    let mut dialer_rx = dialer.subscribe_events();
    let mut listener_rx = listener.subscribe_events();
    let _session = dialer.pair_peer(candidate(addr), None).await.unwrap();
    let (d_handle, l_handle) = (dialer.clone(), listener.clone());

    let d_task = tokio::spawn(async move {
        while let Ok(evt) = dialer_rx.recv().await {
            match evt {
                EngineEvent::SasReady { session, .. } => {
                    d_handle.confirm_sas(session, true).unwrap()
                }
                EngineEvent::PeerPaired {
                    peer_name,
                    trust_level,
                    ..
                } => {
                    assert_eq!(trust_level, TrustLevel::Trusted);
                    return Some(peer_name);
                }
                _ => {}
            }
        }
        None
    });
    let l_task = tokio::spawn(async move {
        while let Ok(evt) = listener_rx.recv().await {
            match evt {
                EngineEvent::SasReady { session, .. } => {
                    l_handle.confirm_sas(session, true).unwrap()
                }
                EngineEvent::PeerPaired {
                    peer_name,
                    trust_level,
                    ..
                } => {
                    assert_eq!(trust_level, TrustLevel::Trusted);
                    return Some(peer_name);
                }
                _ => {}
            }
        }
        None
    });

    let (d_name, l_name) = tokio::time::timeout(Duration::from_secs(5), async {
        (d_task.await.unwrap(), l_task.await.unwrap())
    })
    .await
    .unwrap();
    assert_eq!(d_name.as_deref(), Some("Vivo Phone"));
    assert_eq!(l_name.as_deref(), Some("Ubuntu Desktop"));

    assert_eq!(
        dialer
            .trust_store()
            .lock()
            .unwrap()
            .get(&listener.peer_id())
            .unwrap()
            .level,
        TrustLevel::Trusted
    );
    assert_eq!(
        listener
            .trust_store()
            .lock()
            .unwrap()
            .get(&dialer.peer_id())
            .unwrap()
            .level,
        TrustLevel::Trusted
    );
    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_pair_peer_rejected_sas_does_not_trust_either_side() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("Ubuntu Desktop", dir_a.path()).await;
    let listener = make_engine("Vivo Phone", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::Everyone);
    let addr = addr_for(&listener);
    let mut dialer_rx = dialer.subscribe_events();
    let mut listener_rx = listener.subscribe_events();
    let _session = dialer.pair_peer(candidate(addr), None).await.unwrap();
    let (d_handle, l_handle) = (dialer.clone(), listener.clone());

    let d_task = tokio::spawn(async move {
        while let Ok(evt) = dialer_rx.recv().await {
            match evt {
                EngineEvent::SasReady { session, .. } => {
                    d_handle.confirm_sas(session, true).unwrap()
                }
                EngineEvent::PeerPaired { .. } => {
                    panic!("dialer must not pair when listener rejects")
                }
                EngineEvent::SessionStateChanged {
                    state: pb_core::SessionState::Failed,
                    ..
                } => return true,
                _ => {}
            }
        }
        false
    });
    let l_task = tokio::spawn(async move {
        while let Ok(evt) = listener_rx.recv().await {
            if let EngineEvent::SasReady { session, .. } = evt {
                l_handle.confirm_sas(session, false).unwrap();
                break;
            }
        }
    });

    let saw_fail = tokio::time::timeout(Duration::from_secs(5), async {
        l_task.await.unwrap();
        d_task.await.unwrap()
    })
    .await
    .unwrap();
    assert!(saw_fail);
    assert_ne!(
        dialer
            .trust_store()
            .lock()
            .unwrap()
            .get(&listener.peer_id())
            .map(|r| r.level),
        Some(TrustLevel::Trusted)
    );
    assert_ne!(
        listener
            .trust_store()
            .lock()
            .unwrap()
            .get(&dialer.peer_id())
            .map(|r| r.level),
        Some(TrustLevel::Trusted)
    );
    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_memory_only_link_speed_test_loopback() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();

    let eng_a = PeerboltEngine::start(EngineConfig {
        display_name: "LinkTest Dialer".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_a.path().to_path_buf(),
        default_collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: pb_core::DurabilityMode::Safe,
    })
    .await
    .unwrap();

    let eng_b = PeerboltEngine::start(EngineConfig {
        display_name: "LinkTest Responder".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_b.path().to_path_buf(),
        default_collision_policy: pb_proto::messages::CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: pb_core::DurabilityMode::Safe,
    })
    .await
    .unwrap();

    let cand = vec![pb_net::race::CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: std::net::SocketAddr::from(([127, 0, 0, 1], eng_b.local_port())),
        link_class: pb_net::LinkClass::Wifi5or6GHz,
        est_bps: 1_000_000_000,
    }];

    let res = eng_a
        .test_link_speed(cand.clone(), std::time::Duration::from_secs(1))
        .await
        .expect("memory-only link speed test should succeed");

    assert!(
        res.bytes_transferred >= 256 * 1024,
        "expected >= 256 KiB transferred"
    );
    assert!(res.throughput_bps > 0, "expected positive throughput");
    assert_eq!(res.peer_name.as_deref(), Some("LinkTest Responder"));
    // Verify zero disk I/O occurred in receiver dest dir
    assert_eq!(std::fs::read_dir(dir_b.path()).unwrap().count(), 0);

    // Verify Hidden mode rejects link speed test
    eng_b.set_incoming_visibility(pb_core::IncomingVisibility::Hidden);
    let hidden_res = eng_a
        .test_link_speed(cand, std::time::Duration::from_secs(1))
        .await;
    assert!(
        hidden_res.is_err(),
        "Hidden responder must reject link speed test"
    );

    eng_a.shutdown_and_wait().await;
    eng_b.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_same_name_devices_coexist_and_paired_rename_syncs() {
    let (dir_rx, dir_a, dir_b) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );

    let receiver = make_engine("Desktop", dir_rx.path()).await;
    receiver.set_incoming_visibility(IncomingVisibility::Everyone);
    let rx_addr = addr_for(&receiver);

    // 1. Pair Phone A ("Pixel 9") using persistent identity state so we can restart it renamed
    let (id_a1, ts_a1, _) =
        PeerboltEngine::load_or_create_persistent_state_with_key(dir_a.path(), None).unwrap();
    let phone_a = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Pixel 9".to_string(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: dir_a.path().to_path_buf(),
            ..EngineConfig::default()
        },
        id_a1,
        ts_a1,
    )
    .await
    .unwrap();
    let phone_a_id = phone_a.peer_id();

    let mut rx_ev = receiver.subscribe_events();
    let mut pa_ev = phone_a.subscribe_events();
    let _ = phone_a.pair_peer(candidate(rx_addr), None).await.unwrap();

    let (mut paired_rx, mut paired_pa) = (false, false);
    tokio::time::timeout(Duration::from_secs(8), async {
        while !(paired_rx && paired_pa) {
            tokio::select! {
                ev = rx_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        receiver.confirm_sas(session, true).unwrap();
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_rx = true,
                    _ => {}
                },
                ev = pa_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        phone_a.confirm_sas(session, true).unwrap();
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_pa = true,
                    _ => {}
                },
            }
        }
    })
    .await
    .unwrap();

    // 2. Pair Phone B (also named "Pixel 9") -> must warn KeyChanged and NOT evict Phone A
    let phone_b = make_engine("Pixel 9", dir_b.path()).await;
    let phone_b_id = phone_b.peer_id();
    let mut pb_ev = phone_b.subscribe_events();
    let _ = phone_b.pair_peer(candidate(rx_addr), None).await.unwrap();

    let (mut saw_key_changed, mut paired_rx_b, mut paired_pb) = (false, false, false);
    tokio::time::timeout(Duration::from_secs(8), async {
        while !(paired_rx_b && paired_pb) {
            tokio::select! {
                ev = rx_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { session, key_changed_warning, .. }) => {
                        if key_changed_warning {
                            saw_key_changed = true;
                        }
                        receiver.confirm_sas(session, true).unwrap();
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_rx_b = true,
                    _ => {}
                },
                ev = pb_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        phone_b.confirm_sas(session, true).unwrap();
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_pb = true,
                    _ => {}
                },
            }
        }
    })
    .await
    .unwrap();

    assert!(
        saw_key_changed,
        "Unknown same-name peer must surface a KeyChanged warning during SAS"
    );
    {
        let ts = receiver.trust_store();
        let guard = ts.lock().unwrap();
        assert!(
            guard.get(&phone_a_id).is_some(),
            "Pairing Phone B with same display name must not evict Phone A"
        );
        assert!(
            guard.get(&phone_b_id).is_some(),
            "Phone B must be stored alongside Phone A"
        );
    }

    // 3. Restart Phone A with the same cryptographic identity renamed to "Work Pixel"
    phone_a.shutdown_and_wait().await;
    let (id_a2, ts_a2, _) =
        PeerboltEngine::load_or_create_persistent_state_with_key(dir_a.path(), None).unwrap();
    let phone_a_renamed = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "Work Pixel".to_string(),
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            listen_port: 0,
            default_dest_dir: dir_a.path().to_path_buf(),
            ..EngineConfig::default()
        },
        id_a2,
        ts_a2,
    )
    .await
    .unwrap();
    assert_eq!(phone_a_renamed.peer_id(), phone_a_id);

    let mut pa2_ev = phone_a_renamed.subscribe_events();
    let _ = phone_a_renamed
        .pair_peer(candidate(rx_addr), None)
        .await
        .unwrap();

    let (mut paired_rx_rename, mut paired_pa2) = (false, false);
    tokio::time::timeout(Duration::from_secs(8), async {
        while !(paired_rx_rename && paired_pa2) {
            tokio::select! {
                ev = rx_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { .. }) => {
                        panic!("Receiver must skip SAS when an already-trusted peer reconnects after rename");
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_rx_rename = true,
                    _ => {}
                },
                ev = pa2_ev.recv() => match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        phone_a_renamed.confirm_sas(session, true).unwrap();
                    }
                    Ok(EngineEvent::PeerPaired { .. }) => paired_pa2 = true,
                    _ => {}
                },
            }
        }
    })
    .await
    .unwrap();

    {
        let ts = receiver.trust_store();
        let guard = ts.lock().unwrap();
        assert_eq!(
            guard.get(&phone_a_id).unwrap().last_display_name,
            "Work Pixel"
        );
        assert_eq!(guard.get(&phone_b_id).unwrap().last_display_name, "Pixel 9");
    }

    phone_a_renamed.shutdown_and_wait().await;
    phone_b.shutdown_and_wait().await;
    receiver.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_pair_peer_never_leaves_stale_handshaking_progress_tick() {
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("MacBook Air", dir_a.path()).await;
    let listener = make_engine("Windows PC", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::Everyone);

    let addr = addr_for(&listener);
    let mut dialer_rx = dialer.subscribe_events();
    let mut listener_rx = listener.subscribe_events();
    let dialer_prog = dialer.subscribe_progress();
    let listener_prog = listener.subscribe_progress();

    let _session = dialer.pair_peer(candidate(addr), None).await.unwrap();
    let (d_handle, l_handle) = (dialer.clone(), listener.clone());

    let d_task = tokio::spawn(async move {
        while let Ok(evt) = dialer_rx.recv().await {
            match evt {
                EngineEvent::SasReady { session, .. } => {
                    d_handle.confirm_sas(session, true).unwrap();
                }
                EngineEvent::PeerPaired { .. } => return true,
                _ => {}
            }
        }
        false
    });
    let l_task = tokio::spawn(async move {
        while let Ok(evt) = listener_rx.recv().await {
            match evt {
                EngineEvent::SasReady { session, .. } => {
                    l_handle.confirm_sas(session, true).unwrap();
                }
                EngineEvent::PeerPaired { .. } => return true,
                _ => {}
            }
        }
        false
    });

    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(5), d_task)
            .await
            .unwrap()
            .unwrap()
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(5), l_task)
            .await
            .unwrap()
            .unwrap()
    );

    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(
        dialer_prog.borrow().is_none(),
        "dialer must not emit transfer progress tick for zero-file pairing"
    );
    assert!(
        listener_prog.borrow().is_none(),
        "listener must not emit transfer progress tick for zero-file pairing"
    );

    // Re-pair while listener is on TrustedOnly (already trusted): still zero stuck ticks.
    listener.set_incoming_visibility(IncomingVisibility::TrustedOnly);
    let mut d_rx2 = dialer.subscribe_events();
    let _session2 = dialer.pair_peer(candidate(addr), None).await.unwrap();
    let paired_again = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(evt) = d_rx2.recv().await {
            if matches!(evt, EngineEvent::PeerPaired { .. }) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(paired_again);
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(dialer_prog.borrow().is_none());
    assert!(listener_prog.borrow().is_none());

    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}

#[tokio::test]
async fn test_trusted_only_rejection_emits_auth_not_protocol_error() {
    use pb_proto::frame::WireErrorCode;

    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dialer = make_engine("MacBook Air", dir_a.path()).await;
    let listener = make_engine("Windows PC", dir_b.path()).await;
    listener.set_incoming_visibility(IncomingVisibility::TrustedOnly);

    let addr = addr_for(&listener);
    let mut dialer_rx = dialer.subscribe_events();
    let mut listener_rx = listener.subscribe_events();

    let _session = dialer.pair_peer(candidate(addr), None).await.unwrap();

    let rx_code = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(evt) = listener_rx.recv().await {
            if let EngineEvent::Error { code, message, .. } = evt {
                assert!(
                    message.to_ascii_lowercase().contains("trusted only"),
                    "expected Trusted Only detail, got: {message}"
                );
                return Some(code);
            }
        }
        None
    })
    .await
    .unwrap();
    assert_eq!(rx_code, Some(WireErrorCode::Auth));

    let tx_err = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(evt) = dialer_rx.recv().await {
            if let EngineEvent::Error { code, message, .. } = evt {
                return Some((code, message));
            }
        }
        None
    })
    .await
    .unwrap();
    let (tx_code, tx_msg) = tx_err.expect("dialer should receive Auth error when rejected");
    assert_eq!(tx_code, WireErrorCode::Auth);
    assert!(
        tx_msg.to_ascii_lowercase().contains("before verification")
            || tx_msg.to_ascii_lowercase().contains("rejected"),
        "unexpected dialer error detail: {tx_msg}"
    );

    dialer.shutdown_and_wait().await;
    listener.shutdown_and_wait().await;
}
