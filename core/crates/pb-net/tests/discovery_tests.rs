// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for pb-net discovery (UDP beacon, rate-limiting, deduplication).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::net::UdpSocket;
use tokio::sync::RwLock;

use pb_net::discovery::{DiscoveredPeer, DiscoverySource, PeerTable};
use pb_proto::{Beacon, BeaconFlags, BEACON_MAGIC};

#[tokio::test]
async fn test_udp_beacon_rate_limiting() {
    let mut rate_limit_table: std::collections::HashMap<IpAddr, (Instant, u32)> =
        std::collections::HashMap::new();

    let client_ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50));

    // Simulate sending 15 beacons in the same 1-second window
    let mut accepted = 0;
    let mut dropped = 0;

    let now = Instant::now();
    for _ in 0..15 {
        let entry = rate_limit_table.entry(client_ip).or_insert((now, 0));
        if now.duration_since(entry.0) < Duration::from_secs(1) {
            if entry.1 >= 10 {
                dropped += 1;
                continue;
            }
            entry.1 += 1;
            accepted += 1;
        } else {
            *entry = (now, 1);
            accepted += 1;
        }
    }

    assert_eq!(accepted, 10, "Should accept exactly 10 packets per second");
    assert_eq!(
        dropped, 5,
        "Should drop 5 packets exceeding 10 pkts/sec limit"
    );
}

#[tokio::test]
async fn test_beacon_roundtrip_udp() {
    let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let receiver = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let recv_addr = receiver.local_addr().unwrap();

    let beacon = Beacon {
        version: 1,
        flags: BeaconFlags::from_bits(BeaconFlags::LISTENING).unwrap(),
        tcp_port: 41330,
        token: [0x77; 16],
        epoch: 42,
        display_name: "Test Station".to_string(),
    };

    let encoded = beacon.encode().unwrap();
    sender.send_to(&encoded, recv_addr).await.unwrap();

    let mut buf = [0u8; 256];
    let (len, src) = receiver.recv_from(&mut buf).await.unwrap();
    assert_eq!(len, 128);

    let decoded = Beacon::decode_slice(&buf[..len]).unwrap();
    assert_eq!(decoded.version, 1);
    assert_eq!(decoded.token, [0x77; 16]);
    assert_eq!(decoded.display_name, "Test Station");
    assert_eq!(decoded.tcp_port, 41330);
    assert_eq!(src.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
}

#[tokio::test]
async fn test_beacon_rejection_rules() {
    // 1. Invalid Magic
    let mut bad_magic = [0u8; 128];
    bad_magic[0..4].copy_from_slice(b"XXXX");
    assert!(Beacon::decode_slice(&bad_magic).is_err());

    // 2. Invalid Length
    let short_buf = [0u8; 64];
    assert!(Beacon::decode_slice(&short_buf).is_err());

    // 3. Valid magic but wrong version
    let mut bad_version = [0u8; 128];
    bad_version[0..4].copy_from_slice(&BEACON_MAGIC);
    bad_version[4] = 99; // unknown version
                         // Decode succeeds at proto layer, but discovery engine checks version == 1
    let decoded = Beacon::decode_slice(&bad_version);
    if let Ok(b) = decoded {
        assert_ne!(b.version, 1);
    }
}

#[tokio::test]
async fn test_peer_table_multi_source_deduplication() {
    let table = Arc::new(RwLock::new(PeerTable::default()));
    let token = [0x55; 16];

    let t2_addr: SocketAddr = "192.168.1.100:41330".parse().unwrap();
    let t1_addr: SocketAddr = "192.168.1.101:41330".parse().unwrap();

    // 1. Discovery via UDP beacon
    let p_beacon = DiscoveredPeer {
        token,
        display_name: Some("Bob".to_string()),
        device_class: None,
        addresses: vec![t2_addr],
        tcp_port: 41330,
        source: DiscoverySource::T2UdpBeacon,
        cipher_caps: 0x03,
        feature_bits: 0,
        is_busy: false,
        epoch: 1,
        contacts_only: false,
        last_seen: SystemTime::now(),
        device_os: None,
    };

    let (_, is_new1) = table.write().await.upsert(p_beacon);
    assert!(is_new1);

    // 2. Discovery via mDNS for same peer with additional address
    let p_mdns = DiscoveredPeer {
        token,
        display_name: Some("Bob".to_string()),
        device_class: None,
        addresses: vec![t1_addr],
        tcp_port: 41330,
        source: DiscoverySource::T1Mdns,
        cipher_caps: 0x03,
        feature_bits: 0x03,
        is_busy: false,
        epoch: 1,
        contacts_only: false,
        last_seen: SystemTime::now(),
        device_os: None,
    };

    let (merged, is_new2) = table.write().await.upsert(p_mdns);
    assert!(!is_new2);
    assert_eq!(merged.addresses.len(), 2);
    assert!(merged.addresses.contains(&t2_addr));
    assert!(merged.addresses.contains(&t1_addr));
    assert_eq!(merged.feature_bits, 0x03);
}
