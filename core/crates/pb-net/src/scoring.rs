// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Link classification, priority scoring, and goodput estimation.
//!
//! Defined in `docs/PLAN_V2.md` (§4.5).
//! Assigns deterministic priority ranks (1 through 7) and estimates theoretical goodput
//! `est_bps` using local/peer link speeds and empirical class efficiency factors.

use serde::{Deserialize, Serialize};

/// Link classification rank per §4.5.
///
/// Lower numerical rank indicates higher priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum LinkClass {
    /// Rank 1: Thunderbolt or USB4 bridge (1.0 – 2.2 GB/s).
    ThunderboltOrUsb4 = 1,
    /// Rank 2: Wired Ethernet >= 2.5 GbE (270 MB/s – 1.15 GB/s).
    WiredEthernet2_5GPlus = 2,
    /// Rank 3: Wired Ethernet 1 GbE (110 – 118 MB/s).
    WiredEthernet1G = 3,
    /// Rank 4: USB tether (RNDIS, CDC-NCM, Android `TRANSPORT_USB`) (25 – 300 MB/s).
    UsbTether = 4,
    /// Rank 5: Wi-Fi Direct, Aware, AWDL, local hotspot (40 – 120 MB/s).
    WifiDirectOrP2p = 5,
    /// Rank 6: Infrastructure Wi-Fi 5 GHz or 6 GHz (60 – 150 MB/s).
    Wifi5or6GHz = 6,
    /// Rank 7: 2.4 GHz Wi-Fi or Fast Ethernet (<= 100 Mbps) (5 – 12 MB/s).
    Wifi2_4GHzOrFastEthernet = 7,
}

impl LinkClass {
    /// Returns the integer priority rank (1 = highest, 7 = lowest).
    pub const fn rank(&self) -> u8 {
        *self as u8
    }

    /// Empirical class efficiency factor per §4.5:
    /// - Ethernet: 0.94
    /// - Thunderbolt: 0.60
    /// - USB: 0.50
    /// - Wi-Fi: 0.55
    /// - P2P: 0.50
    pub const fn efficiency(&self) -> f64 {
        match self {
            Self::ThunderboltOrUsb4 => 0.60,
            Self::WiredEthernet2_5GPlus => 0.94,
            Self::WiredEthernet1G => 0.94,
            Self::UsbTether => 0.50,
            Self::WifiDirectOrP2p => 0.50,
            Self::Wifi5or6GHz => 0.55,
            Self::Wifi2_4GHzOrFastEthernet => 0.55,
        }
    }

    /// Default baseline physical link speed in bits per second if not reported by the OS.
    pub const fn default_speed_bps(&self) -> u64 {
        match self {
            Self::ThunderboltOrUsb4 => 10_000_000_000,    // 10 Gbps
            Self::WiredEthernet2_5GPlus => 2_500_000_000, // 2.5 Gbps
            Self::WiredEthernet1G => 1_000_000_000,       // 1 Gbps
            Self::UsbTether => 300_000_000,               // 300 Mbps
            Self::WifiDirectOrP2p => 100_000_000,         // 100 Mbps
            Self::Wifi5or6GHz => 300_000_000,             // 300 Mbps
            Self::Wifi2_4GHzOrFastEthernet => 54_000_000, // 54 Mbps
        }
    }

    /// Indicative human-readable goodput description.
    pub const fn indicative_goodput(&self) -> &'static str {
        match self {
            Self::ThunderboltOrUsb4 => "1.0 - 2.2 GB/s",
            Self::WiredEthernet2_5GPlus => "270 MB/s - 1.15 GB/s",
            Self::WiredEthernet1G => "110 - 118 MB/s",
            Self::UsbTether => "25 - 300 MB/s",
            Self::WifiDirectOrP2p => "40 - 120 MB/s",
            Self::Wifi5or6GHz => "60 - 150 MB/s",
            Self::Wifi2_4GHzOrFastEthernet => "5 - 12 MB/s",
        }
    }
}

/// Computes prior estimated throughput in bits per second (§4.5):
/// `est_bps = min(local_link_bps, peer_link_bps) * efficiency(class)`
pub fn compute_est_bps(
    class: LinkClass,
    local_speed_bps: Option<u64>,
    peer_speed_bps: Option<u64>,
) -> u64 {
    let local = local_speed_bps.unwrap_or_else(|| class.default_speed_bps());
    let peer = peer_speed_bps.unwrap_or(local);
    let bottleneck = local.min(peer);
    (bottleneck as f64 * class.efficiency()) as u64
}

/// Classifies a network link into a [`LinkClass`] rank per §4.5.
///
/// Inputs are evaluated in order of trust:
/// 1. Thunderbolt hints or speed >= 10 Gbps
/// 2. USB tether patterns (`rndis*`, `usb*`, `ncm*`, `enx*`)
/// 3. P2P / Direct Wi-Fi patterns (`p2p-*`, `awdl*`, `wfd*`)
/// 4. Wired Ethernet (distinguished by reported speed: >= 2.5G, 1G, or <= 100M)
/// 5. Wi-Fi (5/6 GHz vs 2.4 GHz based on band hint or speed)
pub fn classify_link(
    if_name: &str,
    description: Option<&str>,
    if_type: &str,
    speed_bps: Option<u64>,
    is_5ghz_or_above: Option<bool>,
) -> LinkClass {
    let lower_name = if_name.to_ascii_lowercase();
    let lower_desc = description
        .map(|d| d.to_ascii_lowercase())
        .unwrap_or_default();
    let lower_type = if_type.to_ascii_lowercase();

    let looks_like_wired_eth = lower_type.contains("ethernet")
        || lower_type.contains("gigabit")
        || lower_name.starts_with("eth")
        || lower_name.starts_with("eno")
        || lower_name.starts_with("enp")
        || lower_name.starts_with("ens")
        || lower_desc.contains("10gbe")
        || lower_desc.contains("10 gigabit")
        || lower_desc.contains("ethernet");

    // 1. Thunderbolt or USB4 bridge (#41d / C1):
    // Distinguish genuine Thunderbolt/USB4 links from 10 GbE wired Ethernet NICs.
    if lower_name.contains("thunderbolt")
        || lower_desc.contains("thunderbolt")
        || lower_name.contains("usb4")
        || lower_desc.contains("usb4")
        || (lower_name.starts_with("bridge")
            && (lower_desc.contains("thunderbolt") || lower_desc.contains("usb4")))
        || (!looks_like_wired_eth && speed_bps.is_some_and(|s| s >= 20_000_000_000))
    {
        return LinkClass::ThunderboltOrUsb4;
    }

    // 2. USB Tether (RNDIS, CDC-NCM, enx* MAC names):
    if lower_name.starts_with("rndis")
        || lower_name.starts_with("usb")
        || lower_name.starts_with("ncm")
        || lower_name.starts_with("enx")
        || lower_desc.contains("rndis")
        || lower_desc.contains("cdc-ncm")
        || lower_desc.contains("usb ethernet")
        || lower_desc.contains("ncm")
    {
        return LinkClass::UsbTether;
    }

    // 3. Wi-Fi Direct, Aware, AWDL, local hotspot:
    if lower_name.starts_with("p2p-")
        || lower_name.contains("aware")
        || lower_name.contains("wfd")
        || lower_name.starts_with("awdl")
        || lower_name.starts_with("swlan")
        || lower_name.starts_with("softap")
        || lower_name.starts_with("ap_br")
        || lower_name == "ap0"
        || lower_name == "ap1"
    {
        return LinkClass::WifiDirectOrP2p;
    }

    // 4. Wired Ethernet vs Wireless:
    let is_ethernet = lower_type.contains("ethernet")
        || lower_type.contains("gigabit")
        || lower_name.starts_with("eth")
        || lower_name.starts_with("eno")
        || lower_name.starts_with("enp")
        || lower_name.starts_with("ens")
        || lower_desc.contains("gigabit")
        || lower_desc.contains("ethernet")
        || lower_desc.contains("controller");

    let is_wireless = lower_type.contains("wireless")
        || lower_type.contains("802.11")
        || lower_name.starts_with("wlan")
        || lower_name.starts_with("wl")
        || lower_name.contains("wi-fi")
        || lower_desc.contains("wireless")
        || lower_desc.contains("wi-fi")
        || lower_desc.contains("802.11");

    if is_ethernet && !is_wireless {
        if let Some(speed) = speed_bps {
            if speed >= 2_500_000_000 {
                return LinkClass::WiredEthernet2_5GPlus;
            } else if speed >= 1_000_000_000 {
                return LinkClass::WiredEthernet1G;
            } else if speed <= 100_000_000 {
                return LinkClass::Wifi2_4GHzOrFastEthernet;
            }
        }
        return LinkClass::WiredEthernet1G;
    }

    if is_wireless {
        if let Some(is_5g) = is_5ghz_or_above {
            if is_5g {
                return LinkClass::Wifi5or6GHz;
            } else {
                return LinkClass::Wifi2_4GHzOrFastEthernet;
            }
        }
        if let Some(speed) = speed_bps {
            if speed >= 150_000_000 {
                return LinkClass::Wifi5or6GHz;
            } else if speed > 0 {
                return LinkClass::Wifi2_4GHzOrFastEthernet;
            }
        }
        return LinkClass::Wifi5or6GHz;
    }

    // Fallback: evaluate speed if known
    if let Some(speed) = speed_bps {
        if speed >= 1_000_000_000 {
            LinkClass::WiredEthernet1G
        } else {
            LinkClass::Wifi2_4GHzOrFastEthernet
        }
    } else {
        LinkClass::Wifi2_4GHzOrFastEthernet
    }
}

/// Detected local link classification and prior speed estimate for a session path (#20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetectedLinkInfo {
    /// Priority-ranked link class.
    pub class: LinkClass,
    /// Physical link speed in bits per second if reported by the OS or wireless driver.
    pub physical_speed_bps: Option<u64>,
    /// Prior estimated goodput in bits per second (`compute_est_bps`, or high loopback estimate).
    pub estimated_goodput_bps: u64,
    /// Whether the socket or candidate list targets a local loopback address.
    pub is_loopback: bool,
}

impl DetectedLinkInfo {
    /// Returns the prior estimated goodput in **bytes per second** for compression gating (§6.13).
    #[must_use]
    pub const fn estimated_goodput_bytes_per_sec(&self) -> u64 {
        self.estimated_goodput_bps / 8
    }
}

/// Parses frequency (MHz) from Linux `iw dev <if> link` or `iw dev <if> info` output.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_iw_freq_mhz(text: &str) -> Option<u32> {
    // Matches `channel 11 (2462 MHz)` from `iw dev <if> info`
    if let Some(pos) = text.find(" MHz)") {
        let prefix = &text[..pos];
        if let Some(open) = prefix.rfind('(') {
            if let Ok(mhz) = prefix[open + 1..].trim().parse::<u32>() {
                return Some(mhz);
            }
        }
    }
    // Matches `freq: 2462` or `freq: 5180.0` from `iw dev <if> link`
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("freq:") {
            let token = rest.split_whitespace().next().unwrap_or("");
            let int_part = token.split('.').next().unwrap_or("");
            if let Ok(mhz) = int_part.parse::<u32>() {
                return Some(mhz);
            }
        }
    }
    None
}

/// Parses `tx bitrate:` (falling back to `rx bitrate:`) in bits per second from `iw dev <if> link`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_iw_bitrate_bps(text: &str) -> Option<u64> {
    fn parse_rate_line(rest: &str) -> Option<u64> {
        let mut parts = rest.split_whitespace();
        let val: f64 = parts.next()?.parse().ok()?;
        if !val.is_finite() || val <= 0.0 {
            return None;
        }
        let unit = parts.next().unwrap_or("").to_ascii_lowercase();
        let mult = if unit.starts_with("gbit") {
            1_000_000_000.0
        } else if unit.starts_with("mbit") {
            1_000_000.0
        } else if unit.starts_with("kbit") {
            1_000.0
        } else if unit.starts_with("bit") {
            1.0
        } else {
            return None;
        };
        Some((val * mult).round() as u64)
    }

    let mut rx_fallback = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("tx bitrate:") {
            if let Some(bps) = parse_rate_line(rest) {
                return Some(bps);
            }
        } else if rx_fallback.is_none() {
            if let Some(rest) = trimmed.strip_prefix("rx bitrate:") {
                rx_fallback = parse_rate_line(rest);
            }
        }
    }
    rx_fallback
}

/// Probes wireless band (`is_5ghz`) and physical bitrate (`bps`) on Linux via `iw`.
fn probe_wifi_link_metrics(if_name: &str, if_type: &str) -> (Option<bool>, Option<u64>) {
    #[cfg(target_os = "linux")]
    {
        let lower_name = if_name.to_ascii_lowercase();
        let lower_type = if_type.to_ascii_lowercase();
        let looks_wireless = lower_name.starts_with("wl")
            || lower_name.starts_with("wlan")
            || lower_type.contains("wireless")
            || lower_type.contains("802.11");
        if !looks_wireless {
            return (None, None);
        }

        let mut is_5g: Option<bool> = None;
        let mut bitrate_bps: Option<u64> = None;

        for bin in ["iw", "/usr/sbin/iw", "/sbin/iw"] {
            // Try `link` first — returns both `freq:` and `tx bitrate:` in one subprocess call.
            if let Ok(out) = std::process::Command::new(bin)
                .args(["dev", if_name, "link"])
                .output()
            {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    if is_5g.is_none() {
                        if let Some(mhz) = parse_iw_freq_mhz(&stdout) {
                            if mhz >= 4900 {
                                is_5g = Some(true);
                            } else if (2400..2500).contains(&mhz) {
                                is_5g = Some(false);
                            }
                        }
                    }
                    if bitrate_bps.is_none() {
                        bitrate_bps = parse_iw_bitrate_bps(&stdout);
                    }
                }
            }

            // Fallback to `info` for AP/hotspot interfaces where `link` reports "Not connected."
            if is_5g.is_none() {
                if let Ok(out) = std::process::Command::new(bin)
                    .args(["dev", if_name, "info"])
                    .output()
                {
                    if out.status.success() {
                        let stdout = String::from_utf8_lossy(&out.stdout);
                        if let Some(mhz) = parse_iw_freq_mhz(&stdout) {
                            if mhz >= 4900 {
                                is_5g = Some(true);
                            } else if (2400..2500).contains(&mhz) {
                                is_5g = Some(false);
                            }
                        }
                    }
                }
            }

            if is_5g.is_some() || bitrate_bps.is_some() {
                break;
            }
        }
        (is_5g, bitrate_bps)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (if_name, if_type);
        (None, None)
    }
}

/// Reads `/sys/class/net/<if>/speed` (in Mbps) on Linux when `netdev` omits wired NIC speed.
fn probe_wired_sysfs_speed_bps(if_name: &str) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let path = format!("/sys/class/net/{if_name}/speed");
        let raw = std::fs::read_to_string(path).ok()?;
        let mbps: i64 = raw.trim().parse().ok()?;
        if mbps > 0 {
            Some((mbps as u64).saturating_mul(1_000_000))
        } else {
            None
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = if_name;
        None
    }
}

/// Probes whether a local wireless interface is currently operating on 5/6 GHz (`Some(true)`)
/// or 2.4 GHz (`Some(false)`). Returns `None` on non-Linux targets or if frequency is unavailable.
#[must_use]
pub fn probe_wifi_is_5ghz(if_name: &str, if_type: &str) -> Option<bool> {
    probe_wifi_link_metrics(if_name, if_type).0
}

fn build_detected_link_info(iface: &crate::interfaces::NetworkInterface) -> DetectedLinkInfo {
    let (is_5g, wifi_bitrate_bps) = probe_wifi_link_metrics(&iface.name, &iface.if_type);
    let physical_speed_bps = iface
        .transmit_speed_bps
        .filter(|&s| s > 0)
        .or(wifi_bitrate_bps)
        .or_else(|| probe_wired_sysfs_speed_bps(&iface.name));
    let class = classify_link(
        &iface.name,
        iface.description.as_deref(),
        &iface.if_type,
        physical_speed_bps,
        is_5g,
    );
    let estimated_goodput_bps = compute_est_bps(class, physical_speed_bps, None);
    DetectedLinkInfo {
        class,
        physical_speed_bps,
        estimated_goodput_bps,
        is_loopback: false,
    }
}

/// Probes the active local [`DetectedLinkInfo`] (class, physical link speed, and prior goodput)
/// for a socket or peer candidate list by matching the bound local IP or remote IPv4 subnet (#20).
#[must_use]
pub fn probe_link_info_for_addrs(
    local_addr: Option<std::net::SocketAddr>,
    remote_addrs: &[std::net::SocketAddr],
) -> DetectedLinkInfo {
    if local_addr.is_some_and(|a| a.ip().is_loopback())
        || (!remote_addrs.is_empty() && remote_addrs.iter().all(|a| a.ip().is_loopback()))
    {
        // Loopback operates at memory speed (> 300 MB/s Zstd bypass threshold, §6.13) while
        // preserving WiredEthernet1G as the display class.
        return DetectedLinkInfo {
            class: LinkClass::WiredEthernet1G,
            physical_speed_bps: Some(10_000_000_000),
            estimated_goodput_bps: 4_000_000_000, // 500 MB/s
            is_loopback: true,
        };
    }

    let policy = crate::interfaces::InterfaceFilterPolicy::default();
    let ifaces = crate::interfaces::scan_interfaces(&policy);

    if let Some(laddr) = local_addr {
        let lip = laddr.ip();
        for iface in &ifaces {
            let matched = match lip {
                std::net::IpAddr::V4(v4) => iface.ipv4.iter().any(|n| n.addr == v4),
                std::net::IpAddr::V6(v6) => iface.ipv6.iter().any(|n| n.addr == v6),
            };
            if matched {
                return build_detected_link_info(iface);
            }
        }
    }

    let mut best: Option<DetectedLinkInfo> = None;
    for raddr in remote_addrs {
        if let std::net::IpAddr::V4(r4) = raddr.ip() {
            let r_u32 = u32::from(r4);
            for iface in &ifaces {
                for v4 in &iface.ipv4 {
                    let mask = u32::from(v4.netmask);
                    if mask != 0 && (r_u32 & mask) == (u32::from(v4.addr) & mask) {
                        let info = build_detected_link_info(iface);
                        best = Some(match best {
                            Some(prev) if prev.class <= info.class => prev,
                            _ => info,
                        });
                    }
                }
            }
        }
    }

    best.unwrap_or_else(|| {
        let class = LinkClass::Wifi5or6GHz;
        DetectedLinkInfo {
            class,
            physical_speed_bps: None,
            estimated_goodput_bps: compute_est_bps(class, None, None),
            is_loopback: false,
        }
    })
}

/// Infers the active local [`LinkClass`] for a socket or peer candidate list by matching
/// the bound local IP (preferred) or remote IPv4 subnet against local OS interfaces.
#[must_use]
pub fn infer_link_class_for_addrs(
    local_addr: Option<std::net::SocketAddr>,
    remote_addrs: &[std::net::SocketAddr],
) -> LinkClass {
    probe_link_info_for_addrs(local_addr, remote_addrs).class
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_link_class_ordering() {
        assert!(LinkClass::ThunderboltOrUsb4 < LinkClass::WiredEthernet2_5GPlus);
        assert!(LinkClass::WiredEthernet2_5GPlus < LinkClass::WiredEthernet1G);
        assert!(LinkClass::WiredEthernet1G < LinkClass::UsbTether);
        assert!(LinkClass::UsbTether < LinkClass::WifiDirectOrP2p);
        assert!(LinkClass::WifiDirectOrP2p < LinkClass::Wifi5or6GHz);
        assert!(LinkClass::Wifi5or6GHz < LinkClass::Wifi2_4GHzOrFastEthernet);
    }

    #[test]
    fn test_compute_est_bps() {
        // Ethernet 1 Gbps with 0.94 efficiency
        let est_1g = compute_est_bps(
            LinkClass::WiredEthernet1G,
            Some(1_000_000_000),
            Some(1_000_000_000),
        );
        assert_eq!(est_1g, 940_000_000);

        // Thunderbolt 20 Gbps vs 10 Gbps with 0.60 efficiency
        let est_tb = compute_est_bps(
            LinkClass::ThunderboltOrUsb4,
            Some(20_000_000_000),
            Some(10_000_000_000),
        );
        assert_eq!(est_tb, 6_000_000_000);

        // Bottleneck when local is 1 Gbps and peer is 100 Mbps
        let est_bottleneck = compute_est_bps(
            LinkClass::WiredEthernet1G,
            Some(1_000_000_000),
            Some(100_000_000),
        );
        assert_eq!(est_bottleneck, 94_000_000);
    }

    #[test]
    fn test_classify_link() {
        // Thunderbolt
        assert_eq!(
            classify_link("thunderbolt0", None, "Ethernet", None, None),
            LinkClass::ThunderboltOrUsb4
        );
        assert_eq!(
            classify_link(
                "usb4net0",
                Some("USB4 P2P Bridge"),
                "Ethernet",
                Some(20_000_000_000),
                None
            ),
            LinkClass::ThunderboltOrUsb4
        );
        // 10 GbE Ethernet stays WiredEthernet2_5GPlus (not misclassified as Thunderbolt/USB4)
        assert_eq!(
            classify_link("eth1", None, "Ethernet", Some(10_000_000_000), None),
            LinkClass::WiredEthernet2_5GPlus
        );

        // USB tether
        assert_eq!(
            classify_link("rndis0", None, "Ethernet", None, None),
            LinkClass::UsbTether
        );
        assert_eq!(
            classify_link("enx112233445566", None, "Ethernet", None, None),
            LinkClass::UsbTether
        );

        // P2P Wi-Fi
        assert_eq!(
            classify_link("p2p-wlan0-0", None, "Wireless", None, None),
            LinkClass::WifiDirectOrP2p
        );

        // 2.5 GbE Ethernet
        assert_eq!(
            classify_link("eth0", None, "Ethernet", Some(2_500_000_000), None),
            LinkClass::WiredEthernet2_5GPlus
        );

        // 1 GbE Ethernet
        assert_eq!(
            classify_link("eth0", None, "Ethernet", Some(1_000_000_000), None),
            LinkClass::WiredEthernet1G
        );

        // Fast Ethernet (100 Mbps)
        assert_eq!(
            classify_link("eth0", None, "Ethernet", Some(100_000_000), None),
            LinkClass::Wifi2_4GHzOrFastEthernet
        );

        // 5 GHz Wi-Fi
        assert_eq!(
            classify_link("wlan0", None, "Wireless80211", None, Some(true)),
            LinkClass::Wifi5or6GHz
        );

        // 2.4 GHz Wi-Fi
        assert_eq!(
            classify_link("wlan0", None, "Wireless80211", None, Some(false)),
            LinkClass::Wifi2_4GHzOrFastEthernet
        );
    }

    #[test]
    fn test_parse_iw_freq_and_bitrate() {
        let wifi6 = "Connected to aa:bb:cc:dd:ee:ff (on wlp0s20f3)\n\tfreq: 5180.0\n\ttx bitrate: 866.7 MBit/s VHT-MCS 9 80MHz short GI VHT-NSS 2\n\trx bitrate: 433.3 MBit/s";
        assert_eq!(parse_iw_freq_mhz(wifi6), Some(5180));
        assert_eq!(parse_iw_bitrate_bps(wifi6), Some(866_700_000));

        let wifi24 = "Connected to 11:22:33:44:55:66 (on wlan0)\n\tfreq: 2462\n\ttx bitrate: 65.0 MBit/s MCS 7";
        assert_eq!(parse_iw_freq_mhz(wifi24), Some(2462));
        assert_eq!(parse_iw_bitrate_bps(wifi24), Some(65_000_000));

        let rx_only = "\trx bitrate: 1.2 GBit/s EHT-MCS 11";
        assert_eq!(parse_iw_bitrate_bps(rx_only), Some(1_200_000_000));

        let info_ap = "Interface ap0\n\tchannel 11 (2462 MHz), width: 20 MHz";
        assert_eq!(parse_iw_freq_mhz(info_ap), Some(2462));
        assert_eq!(parse_iw_bitrate_bps(info_ap), None);
    }

    #[test]
    fn test_probe_link_info_loopback_bypasses_zstd_threshold() {
        let lo: std::net::SocketAddr = "127.0.0.1:41330".parse().unwrap();
        let info = probe_link_info_for_addrs(Some(lo), &[lo]);
        assert!(info.is_loopback);
        assert_eq!(info.class, LinkClass::WiredEthernet1G);
        assert!(
            info.estimated_goodput_bytes_per_sec() >= 300_000_000,
            "loopback prior goodput should exceed 300 MB/s Zstd bypass threshold"
        );
    }
}
