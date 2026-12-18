// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Unit/integration tests for interfaces and link scoring.

use pb_net::interfaces::{is_excluded_interface_name, InterfaceFilterPolicy};
use pb_net::scoring::{classify_link, compute_est_bps, LinkClass};
use std::collections::HashSet;

#[test]
fn test_filter_policy_combinations() {
    let mut policy = InterfaceFilterPolicy::default();
    assert!(!policy.allow_vpn);

    // Default: wg0 is rejected
    assert!(!policy.should_include("wg0", true, false, true));

    // When allow_vpn is enabled: wg0 is accepted
    policy.allow_vpn = true;
    assert!(policy.should_include("wg0", true, false, true));

    // When blacklisted: rejected even if allow_vpn is true
    policy.blacklist.insert("wg0".to_string());
    assert!(!policy.should_include("wg0", true, false, true));

    // When whitelist is present: only whitelist elements pass
    let mut wl = HashSet::new();
    wl.insert("eth0".to_string());
    policy.whitelist = Some(wl);
    assert!(policy.should_include("eth0", true, false, true));
    assert!(!policy.should_include("eth1", true, false, true));
}

#[test]
fn test_hyper_v_and_vm_filtering() {
    assert!(is_excluded_interface_name("docker0", false));
    assert!(is_excluded_interface_name("veth01a2b", false));
    assert!(is_excluded_interface_name("virbr0", false));
    assert!(is_excluded_interface_name("vmnet1", false));
    assert!(is_excluded_interface_name("vboxnet0", false));
    assert!(is_excluded_interface_name(
        "vEthernet (WSL (Hyper-V firewall))",
        false
    ));
    assert!(is_excluded_interface_name(
        "vEthernet (Default Switch)",
        false
    ));

    assert!(is_excluded_interface_name(
        "vEthernet (Multipass vNetwork (zone1))",
        false
    ));
    assert!(is_excluded_interface_name(
        "VMware Network Adapter VMnet8",
        false
    ));
    assert!(is_excluded_interface_name(
        "VirtualBox Host-Only Ethernet Adapter",
        false
    ));

    // Allowed Hyper-V External switch and real physical/tether/Thunderbolt mediums across all OSes
    assert!(!is_excluded_interface_name("vEthernet (External)", false));
    assert!(!is_excluded_interface_name("Thunderbolt Bridge", false));
    assert!(!is_excluded_interface_name("Thunderbolt Networking", false));
    assert!(!is_excluded_interface_name(
        "Apple Thunderbolt Ethernet",
        false
    ));
    assert!(!is_excluded_interface_name(
        "Apple USB Ethernet Adapter",
        false
    ));
    assert!(!is_excluded_interface_name(
        "Microsoft Wi-Fi Direct Virtual Adapter",
        false
    ));
    assert!(!is_excluded_interface_name(
        "Local Area Connection* 10",
        false
    ));
    assert!(!is_excluded_interface_name("Ethernet 2", false));
    assert!(!is_excluded_interface_name("Wi-Fi", false));
    assert!(!is_excluded_interface_name("bridge0", false));
    assert!(!is_excluded_interface_name("en5", false));
    assert!(!is_excluded_interface_name("usb0", false));
    assert!(!is_excluded_interface_name("rndis0", false));
    assert!(!is_excluded_interface_name("ncm0", false));
}

#[test]
fn test_apple_internal_filtering() {
    assert!(is_excluded_interface_name("awdl0", false));
    assert!(is_excluded_interface_name("llw0", false));
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    assert!(is_excluded_interface_name("ap0", false));
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    assert!(!is_excluded_interface_name("ap0", false));
    assert!(is_excluded_interface_name("anpi0", false));
}

#[test]
fn test_link_scoring_matrix() {
    // Rank 1: Thunderbolt / USB4
    assert_eq!(
        classify_link("bridge0", Some("Thunderbolt Bridge"), "Bridge", None, None),
        LinkClass::ThunderboltOrUsb4
    );
    assert_eq!(LinkClass::ThunderboltOrUsb4.rank(), 1);
    assert_eq!(LinkClass::ThunderboltOrUsb4.efficiency(), 0.60);

    // Rank 2: Wired Ethernet >= 2.5 GbE
    assert_eq!(
        classify_link("eno1", None, "GigabitEthernet", Some(2_500_000_000), None),
        LinkClass::WiredEthernet2_5GPlus
    );
    assert_eq!(LinkClass::WiredEthernet2_5GPlus.rank(), 2);
    assert_eq!(LinkClass::WiredEthernet2_5GPlus.efficiency(), 0.94);

    // Rank 3: Wired Ethernet 1 GbE
    assert_eq!(
        classify_link("eno1", None, "GigabitEthernet", Some(1_000_000_000), None),
        LinkClass::WiredEthernet1G
    );
    assert_eq!(LinkClass::WiredEthernet1G.rank(), 3);

    // Rank 4: USB Tether
    assert_eq!(
        classify_link("enx001122334455", None, "Ethernet", None, None),
        LinkClass::UsbTether
    );
    assert_eq!(LinkClass::UsbTether.rank(), 4);
    assert_eq!(LinkClass::UsbTether.efficiency(), 0.50);

    // Rank 5: Wi-Fi Direct / Aware / P2P
    assert_eq!(
        classify_link("p2p-wlan0-1", None, "Wireless", None, None),
        LinkClass::WifiDirectOrP2p
    );
    assert_eq!(LinkClass::WifiDirectOrP2p.rank(), 5);

    // Rank 6: Infrastructure Wi-Fi 5 GHz
    assert_eq!(
        classify_link(
            "wlan0",
            None,
            "Wireless80211",
            Some(866_000_000),
            Some(true)
        ),
        LinkClass::Wifi5or6GHz
    );
    assert_eq!(LinkClass::Wifi5or6GHz.rank(), 6);
    assert_eq!(LinkClass::Wifi5or6GHz.efficiency(), 0.55);

    // Rank 7: 2.4 GHz Wi-Fi or Fast Ethernet
    assert_eq!(
        classify_link(
            "wlan0",
            None,
            "Wireless80211",
            Some(72_000_000),
            Some(false)
        ),
        LinkClass::Wifi2_4GHzOrFastEthernet
    );
    assert_eq!(LinkClass::Wifi2_4GHzOrFastEthernet.rank(), 7);
}

#[test]
fn test_goodput_estimation_prior() {
    let est = compute_est_bps(
        LinkClass::WiredEthernet2_5GPlus,
        Some(2_500_000_000),
        Some(2_500_000_000),
    );
    assert_eq!(est, (2_500_000_000f64 * 0.94) as u64);

    let est_wifi = compute_est_bps(LinkClass::Wifi5or6GHz, Some(300_000_000), Some(300_000_000));
    assert_eq!(est_wifi, (300_000_000f64 * 0.55) as u64);
}
