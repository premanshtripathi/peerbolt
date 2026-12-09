use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use ss_core::{EngineConfig, EngineEvent, IncomingVisibility, SecureShareEngine};
use ss_crypto::TrustLevel;
use ss_net::{CandidateAddr, LinkClass};

async fn make_engine(name: &str, dir: &std::path::Path) -> SecureShareEngine {
    let cfg = EngineConfig {
        display_name: name.to_string(),
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        listen_port: 0,
        default_dest_dir: dir.to_path_buf(),
        ..EngineConfig::default()
    };
    SecureShareEngine::start(cfg).await.unwrap()
}

fn addr_for(engine: &SecureShareEngine) -> SocketAddr {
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
                    state: ss_core::SessionState::Failed,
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

    let eng_a = SecureShareEngine::start(EngineConfig {
        display_name: "LinkTest Dialer".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_a.path().to_path_buf(),
        default_collision_policy: ss_proto::messages::CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: ss_core::DurabilityMode::Safe,
    })
    .await
    .unwrap();

    let eng_b = SecureShareEngine::start(EngineConfig {
        display_name: "LinkTest Responder".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_b.path().to_path_buf(),
        default_collision_policy: ss_proto::messages::CollisionPolicy::AutoRename,
        num_data_connections: 2,
        durability: ss_core::DurabilityMode::Safe,
    })
    .await
    .unwrap();

    let cand = vec![ss_net::race::CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: std::net::SocketAddr::from(([127, 0, 0, 1], eng_b.local_port())),
        link_class: ss_net::LinkClass::Wifi5or6GHz,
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
    eng_b.set_incoming_visibility(ss_core::IncomingVisibility::Hidden);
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
