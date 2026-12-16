// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for Happy Eyeballs v2 LAN racing and Hello exchange (§4.6).

use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use pb_net::race::{
    connect_race, connect_race_with_options, sort_candidates, CandidateAddr, RaceOptions,
};
use pb_net::scoring::LinkClass;
use pb_proto::{
    Hello, HelloIntent, TransportRole, CIPHER_AES_GCM_HW, CIPHER_CHACHA20_POLY1305,
    FEATURE_MULTIPATH, FEATURE_ZSTD,
};

#[tokio::test]
async fn test_happy_eyeballs_racing_with_slow_and_fast_listeners() {
    // 1. Slow Listener: delays Hello response by 500 ms
    let slow_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slow_addr = slow_listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = slow_listener.accept().await {
            let mut buf = [0u8; pb_proto::HELLO_LEN];
            if socket.read_exact(&mut buf).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let hello = Hello {
                    proto_min: 1,
                    proto_max: 1,
                    role: TransportRole::Listener,
                    cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
                    feature_bits: FEATURE_ZSTD,
                    intent: HelloIntent::Normal,
                    sas_commit: [0u8; 32],
                    hint: [0u8; 16],
                };
                let _ = socket.write_all(&hello.encode()).await;
            }
        }
    });

    // 2. Fast Listener: responds to Hello immediately
    let fast_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fast_addr = fast_listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = fast_listener.accept().await {
            let mut buf = [0u8; pb_proto::HELLO_LEN];
            if socket.read_exact(&mut buf).await.is_ok() {
                let hello = Hello {
                    proto_min: 1,
                    proto_max: 1,
                    role: TransportRole::Listener,
                    cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
                    feature_bits: FEATURE_ZSTD | FEATURE_MULTIPATH,
                    intent: HelloIntent::Normal,
                    sas_commit: [0u8; 32],
                    hint: [0u8; 16],
                };
                let _ = socket.write_all(&hello.encode()).await;
            }
        }
    });

    // Dead candidate (non-existent port)
    let dead_candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: "127.0.0.1:59999".parse().unwrap(),
        link_class: LinkClass::Wifi2_4GHzOrFastEthernet,
        est_bps: 10_000_000,
    };

    // Fast candidate: higher est_bps
    let fast_candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: fast_addr,
        link_class: LinkClass::ThunderboltOrUsb4,
        est_bps: 6_000_000_000,
    };

    // Slow candidate: lower est_bps
    let slow_candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: slow_addr,
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 940_000_000,
    };

    let candidates = vec![dead_candidate, slow_candidate, fast_candidate.clone()];
    let winner = connect_race(&candidates, Duration::from_secs(3))
        .await
        .expect("Race should succeed");

    // Fast candidate should win
    assert_eq!(winner.candidate.remote_addr, fast_addr);
    assert_eq!(winner.meta.class, LinkClass::ThunderboltOrUsb4);
    // Dialer no longer advertises unimplemented FEATURE_MULTIPATH (N5),
    // so common_features masks out the listener's unimplemented bit.
    assert_eq!(winner.negotiated.common_features, FEATURE_ZSTD);
}

#[tokio::test]
async fn test_race_timeout_when_listeners_hang() {
    let hanging_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = hanging_listener.local_addr().unwrap();

    tokio::spawn(async move {
        while let Ok((mut socket, _)) = hanging_listener.accept().await {
            // Read hello but never reply
            let mut buf = [0u8; pb_proto::HELLO_LEN];
            let _ = socket.read_exact(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: addr,
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 940_000_000,
    };

    let opts = RaceOptions {
        hello_timeout: Duration::from_millis(200),
        ..Default::default()
    };

    let res = connect_race_with_options(&[candidate], Duration::from_millis(400), opts).await;
    assert!(res.is_err());
}

#[test]
fn test_candidate_sorting_determinism() {
    let c1 = CandidateAddr {
        local_if_index: Some(1),
        local_if_name: None,
        local_addr: None,
        remote_addr: "192.168.1.1:41330".parse().unwrap(),
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 165_000_000,
    };
    let c2 = CandidateAddr {
        local_if_index: Some(2),
        local_if_name: None,
        local_addr: None,
        remote_addr: "192.168.1.2:41330".parse().unwrap(),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 940_000_000,
    };
    let c3 = CandidateAddr {
        local_if_index: Some(3),
        local_if_name: None,
        local_addr: None,
        remote_addr: "[fe80::100]:41330".parse().unwrap(),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 940_000_000,
    };
    let c4 = CandidateAddr {
        local_if_index: Some(4),
        local_if_name: None,
        local_addr: None,
        remote_addr: "10.0.0.1:41330".parse().unwrap(),
        link_class: LinkClass::ThunderboltOrUsb4,
        est_bps: 6_000_000_000,
    };

    let sorted = sort_candidates(&[c1, c2, c3.clone(), c4.clone()]);
    // 1st: Thunderbolt (6 Gbps)
    assert_eq!(sorted[0].remote_addr, c4.remote_addr);
    // 2nd: IPv6 link-local (940 Mbps)
    assert_eq!(sorted[1].remote_addr, c3.remote_addr);
    // 3rd: Ethernet IPv4 (940 Mbps)
    assert_eq!(sorted[2].remote_addr, "192.168.1.2:41330".parse().unwrap());
    // 4th: Wi-Fi 5 GHz (165 Mbps)
    assert_eq!(sorted[3].remote_addr, "192.168.1.1:41330".parse().unwrap());
}
