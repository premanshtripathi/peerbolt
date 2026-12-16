// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Property-based tests for pb-net invariants.

use proptest::prelude::*;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use pb_net::discovery::{decode_base32, encode_base32};
use pb_net::interfaces::calculate_broadcast;
use pb_net::race::{sort_candidates, CandidateAddr};
use pb_net::scoring::LinkClass;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_base32_codec_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        let encoded = encode_base32(&data);
        let decoded = decode_base32(&encoded);
        prop_assert_eq!(decoded, Some(data));
    }

    #[test]
    fn prop_broadcast_calculation_valid(
        octets in any::<[u8; 4]>(),
        prefix_len in 0u8..=32u8,
    ) {
        let ip = Ipv4Addr::from(octets);
        let bcast = calculate_broadcast(ip, prefix_len);

        let ip_u32 = u32::from(ip);
        let bcast_u32 = u32::from(bcast);

        if prefix_len >= 32 {
            prop_assert_eq!(bcast, ip);
        } else if prefix_len == 0 {
            prop_assert_eq!(bcast, Ipv4Addr::new(255, 255, 255, 255));
        } else {
            let mask = !((1u32 << (32 - prefix_len)) - 1);
            let expected_bcast = ip_u32 | !mask;
            prop_assert_eq!(bcast_u32, expected_bcast);
        }
    }

    #[test]
    fn prop_candidate_sorting_monotonic_est_bps(
        speeds in proptest::collection::vec(1u64..10_000_000_000, 1..10)
    ) {
        let candidates: Vec<CandidateAddr> = speeds
            .into_iter()
            .enumerate()
            .map(|(i, est_bps)| {
                let ip = Ipv4Addr::new(192, 168, 1, (i + 1) as u8);
                CandidateAddr {
                    local_if_index: Some(i as u32),
                    local_if_name: None,
                    local_addr: None,
                    remote_addr: SocketAddr::new(IpAddr::V4(ip), 41330),
                    link_class: LinkClass::WiredEthernet1G,
                    est_bps,
                }
            })
            .collect();

        let sorted = sort_candidates(&candidates);
        for i in 1..sorted.len() {
            prop_assert!(sorted[i - 1].est_bps >= sorted[i].est_bps);
        }
    }
}
