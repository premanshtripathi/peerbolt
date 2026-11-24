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

    // 1. Thunderbolt or USB4 bridge:
    // macOS bridge* over Thunderbolt, Linux thunderbolt*, Windows Thunderbolt Networking, or speed >= 10 Gbps.
    if lower_name.contains("thunderbolt")
        || lower_desc.contains("thunderbolt")
        || (lower_name.starts_with("bridge") && lower_desc.contains("thunderbolt"))
        || speed_bps.is_some_and(|s| s >= 10_000_000_000)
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
            classify_link("eth1", None, "Ethernet", Some(10_000_000_000), None),
            LinkClass::ThunderboltOrUsb4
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
}
