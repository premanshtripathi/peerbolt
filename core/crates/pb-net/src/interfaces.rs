// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Network interface inventory, filtering, and watcher.
//!
//! Defined in `docs/ARCHITECTURE.md`.
//! Polls local interfaces every 2 seconds by default, excludes loopback, cellular,
//! VPN/tunnels (unless enabled), container/VM bridges, and Apple-internal interfaces.
//! Extracts IPv6 link-local addresses and interface scope IDs.

use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tracing::{debug, trace};

/// Information about an IPv4 network address assigned to an interface.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Ipv4NetInfo {
    /// Assigned IPv4 address.
    pub addr: Ipv4Addr,
    /// CIDR prefix length (0..=32).
    pub prefix_len: u8,
    /// Subnet mask.
    pub netmask: Ipv4Addr,
    /// Directed broadcast address for this subnet.
    pub broadcast: Ipv4Addr,
}

/// Information about an IPv6 network address assigned to an interface.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Ipv6NetInfo {
    /// Assigned IPv6 address.
    pub addr: Ipv6Addr,
    /// CIDR prefix length (0..=128).
    pub prefix_len: u8,
    /// Interface scope ID / zone index (required for link-local addresses).
    pub scope_id: u32,
    /// Whether this address is in the IPv6 link-local range (`fe80::/10`).
    pub is_link_local: bool,
}

/// Normalized snapshot of a network interface.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NetworkInterface {
    /// Interface index uniquely identifying the interface on this machine.
    pub index: u32,
    /// OS-assigned machine-readable name (e.g. `eth0`, `en0`, Windows GUID).
    pub name: String,
    /// User-friendly adapter name if available (e.g. "Wi-Fi", "Ethernet").
    pub friendly_name: Option<String>,
    /// Adapter model/hardware description if available.
    pub description: Option<String>,
    /// Underlying interface type name reported by OS.
    pub if_type: String,
    /// Administrative / link status (true if link is UP).
    pub is_up: bool,
    /// Loopback interface flag.
    pub is_loopback: bool,
    /// List of assigned IPv4 addresses and subnets.
    pub ipv4: Vec<Ipv4NetInfo>,
    /// List of assigned IPv6 addresses, subnets, and scope IDs.
    pub ipv6: Vec<Ipv6NetInfo>,
    /// Transmit link speed in bits per second if reported by OS.
    pub transmit_speed_bps: Option<u64>,
    /// Receive link speed in bits per second if reported by OS.
    pub receive_speed_bps: Option<u64>,
}

impl NetworkInterface {
    /// Returns true if the interface has at least one assigned IPv4 or IPv6 address.
    pub fn has_addresses(&self) -> bool {
        !self.ipv4.is_empty() || !self.ipv6.is_empty()
    }

    /// Returns all IPv6 link-local addresses with their scope IDs.
    pub fn link_local_ipv6(&self) -> Vec<&Ipv6NetInfo> {
        self.ipv6.iter().filter(|v6| v6.is_link_local).collect()
    }

    /// Returns all directed broadcast addresses for assigned IPv4 subnets.
    pub fn broadcast_addresses(&self) -> Vec<Ipv4Addr> {
        self.ipv4.iter().map(|v4| v4.broadcast).collect()
    }
}

/// Interface exclusion policy per §4.4.
#[derive(Clone, Debug, Default)]
pub struct InterfaceFilterPolicy {
    /// When true, allows VPN and tunnel interfaces (e.g. `tun*`, `tailscale*`, `wg*`).
    pub allow_vpn: bool,
    /// Explicit whitelist of interface names. If non-empty, only matching interfaces are included.
    pub whitelist: Option<HashSet<String>>,
    /// Explicit blacklist of interface names to exclude.
    pub blacklist: HashSet<String>,
}

/// Checks whether an interface name matches default exclusion patterns (§4.4).
pub fn is_excluded_interface_name(name: &str, allow_vpn: bool) -> bool {
    let lower = name.to_ascii_lowercase();

    // 1. Loopback
    if lower == "lo" || lower == "lo0" || lower.starts_with("loopback") {
        return true;
    }

    // 2. Cellular (Android rmnet*, ccmni*, v4-rmnet*; iOS pdp_ip*)
    if lower.starts_with("rmnet")
        || lower.starts_with("ccmni")
        || lower.starts_with("v4-rmnet")
        || lower.starts_with("pdp_ip")
    {
        return true;
    }

    // 3. VPN and tunnels (tun*, utun*, ppp*, wg*, tailscale*, ipsec*, gif*, stf*)
    if !allow_vpn
        && (lower.starts_with("tun")
            || lower.starts_with("utun")
            || lower.starts_with("ppp")
            || lower.starts_with("wg")
            || lower.starts_with("tailscale")
            || lower.starts_with("ipsec")
            || lower.starts_with("gif")
            || lower.starts_with("stf"))
    {
        return true;
    }

    // 4. Containers and VM bridges (docker*, br-*, veth*, virbr*, vmnet*, vboxnet*, Hyper-V/VM switches)
    if lower.starts_with("vethernet") {
        return lower.contains("wsl")
            || lower.contains("default switch")
            || lower.contains("multipass")
            || lower.contains("vnetwork")
            || lower.contains("docker")
            || lower.contains("(nat)")
            || lower.contains("internal switch")
            || lower.contains("(internal)")
            || lower.contains("minikube")
            || lower.contains("podman")
            || lower.contains("vbox")
            || lower.contains("vmware");
    }

    if lower.starts_with("docker")
        || lower.starts_with("br-")
        || (lower.starts_with("veth") && !lower.starts_with("vethernet"))
        || lower.starts_with("virbr")
        || lower.starts_with("vmnet")
        || lower.starts_with("vboxnet")
        || lower.contains("multipass")
        || lower.contains("virtualbox")
        || lower.contains("vmware")
    {
        return true;
    }

    // 5. Apple internal (awdl*, llw*, anpi*; gate `ap<digit>*` to Apple so Android hotspot `ap0`
    // works and macOS friendly names like "Apple USB/Thunderbolt Ethernet" are never excluded)
    let is_apple_ap = cfg!(any(target_os = "macos", target_os = "ios"))
        && lower
            .strip_prefix("ap")
            .and_then(|rest| rest.as_bytes().first())
            .is_some_and(|b| b.is_ascii_digit());
    lower.starts_with("awdl")
        || lower.starts_with("llw")
        || lower.starts_with("anpi")
        || is_apple_ap
}

/// Calculates the directed broadcast address for an IPv4 address and prefix length.
pub fn calculate_broadcast(addr: Ipv4Addr, prefix_len: u8) -> Ipv4Addr {
    if prefix_len >= 32 {
        return addr;
    }
    if prefix_len == 0 {
        return Ipv4Addr::new(255, 255, 255, 255);
    }
    let ip_u32 = u32::from(addr);
    let mask = !((1u32 << (32 - prefix_len)) - 1);
    let broadcast_u32 = ip_u32 | !mask;
    Ipv4Addr::from(broadcast_u32)
}

/// Checks whether an IPv6 address is link-local (`fe80::/10`).
pub fn is_ipv6_link_local(addr: &Ipv6Addr) -> bool {
    let octets = addr.octets();
    octets[0] == 0xfe && (octets[1] & 0xc0) == 0x80
}

impl InterfaceFilterPolicy {
    /// Determines whether an interface should be included in active discovery inventory.
    pub fn should_include(
        &self,
        name: &str,
        is_up: bool,
        is_loopback: bool,
        has_ips: bool,
    ) -> bool {
        if !is_up || is_loopback || !has_ips {
            return false;
        }
        if let Some(ref wl) = self.whitelist {
            return wl.contains(name);
        }
        if self.blacklist.contains(name) {
            return false;
        }
        !is_excluded_interface_name(name, self.allow_vpn)
    }
}

/// Scans local network interfaces and filters according to the specified policy.
pub fn scan_interfaces(policy: &InterfaceFilterPolicy) -> Vec<NetworkInterface> {
    let raw_ifaces = netdev::get_interfaces();
    let mut result = Vec::new();
    // Track adapters that `netdev` already inspected with active IPs (included or filtered),
    // while leaving IP-less/missed interfaces eligible for `if_addrs` fallback (e.g. Android `ap0`).
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut seen_ipv4: HashSet<Ipv4Addr> = HashSet::new();

    for iface in raw_ifaces {
        let is_up = iface.is_up();
        let is_loopback = iface.is_loopback();
        let has_ips = !iface.ipv4.is_empty() || !iface.ipv6.is_empty();

        if is_up && has_ips {
            seen_names.insert(iface.name.clone());
            if let Some(ref friendly) = iface.friendly_name {
                seen_names.insert(friendly.clone());
            }
            for v4 in &iface.ipv4 {
                seen_ipv4.insert(v4.addr());
            }
        }

        if !policy.should_include(&iface.name, is_up, is_loopback, has_ips) {
            trace!("Filtering out interface: {}", iface.name);
            continue;
        }
        if let Some(ref friendly) = iface.friendly_name {
            if policy.whitelist.is_none()
                && (policy.blacklist.contains(friendly)
                    || is_excluded_interface_name(friendly, policy.allow_vpn))
            {
                trace!("Filtering out interface by friendly name: {}", friendly);
                continue;
            }
        }

        let mut ipv4_list = Vec::new();
        for v4 in iface.ipv4 {
            let addr = v4.addr();
            let prefix_len = v4.prefix_len();
            let netmask = v4.netmask();
            let broadcast = v4.broadcast();
            ipv4_list.push(Ipv4NetInfo {
                addr,
                prefix_len,
                netmask,
                broadcast,
            });
        }

        let mut ipv6_list = Vec::new();
        for (i, v6) in iface.ipv6.iter().enumerate() {
            let addr = v6.addr();
            let prefix_len = v6.prefix_len();
            let is_link_local = is_ipv6_link_local(&addr);
            // Scope ID: from netdev's ipv6_scope_ids if available, otherwise fallback to iface.index.
            let scope_id = iface
                .ipv6_scope_ids
                .get(i)
                .copied()
                .filter(|&id| id > 0)
                .unwrap_or(iface.index);

            ipv6_list.push(Ipv6NetInfo {
                addr,
                prefix_len,
                scope_id,
                is_link_local,
            });
        }

        let item = NetworkInterface {
            index: iface.index,
            name: iface.name,
            friendly_name: iface.friendly_name,
            description: iface.description,
            if_type: format!("{:?}", iface.if_type),
            is_up,
            is_loopback,
            ipv4: ipv4_list,
            ipv6: ipv6_list,
            transmit_speed_bps: iface.transmit_speed,
            receive_speed_bps: iface.receive_speed,
        };

        result.push(item);
    }

    // Supplement `netdev` with `if_addrs` for any active interfaces missed by netlink
    // (e.g. Android hotspot `ap0`/`swlan0` or restricted netlink environments).
    {
        if let Ok(addrs) = if_addrs::get_if_addrs() {
            let mut by_name: std::collections::BTreeMap<String, NetworkInterface> =
                std::collections::BTreeMap::new();
            for (idx_fallback, ifa) in addrs.into_iter().enumerate() {
                if seen_names.contains(&ifa.name) {
                    continue;
                }
                if let if_addrs::IfAddr::V4(ref v4) = ifa.addr {
                    if seen_ipv4.contains(&v4.ip) {
                        continue;
                    }
                }
                let is_loopback = ifa.is_loopback();
                if !policy.should_include(&ifa.name, true, is_loopback, true) {
                    continue;
                }
                let entry = by_name
                    .entry(ifa.name.clone())
                    .or_insert_with(|| NetworkInterface {
                        index: ifa.index.unwrap_or((idx_fallback + 1) as u32),
                        name: ifa.name.clone(),
                        friendly_name: None,
                        description: None,
                        if_type: "Unknown".to_string(),
                        is_up: true,
                        is_loopback,
                        ipv4: Vec::new(),
                        ipv6: Vec::new(),
                        transmit_speed_bps: None,
                        receive_speed_bps: None,
                    });
                match ifa.addr {
                    if_addrs::IfAddr::V4(v4) => {
                        let prefix_len = u32::from(v4.netmask).count_ones() as u8;
                        let broadcast = v4
                            .broadcast
                            .unwrap_or_else(|| calculate_broadcast(v4.ip, prefix_len));
                        entry.ipv4.push(Ipv4NetInfo {
                            addr: v4.ip,
                            prefix_len,
                            netmask: v4.netmask,
                            broadcast,
                        });
                    }
                    if_addrs::IfAddr::V6(v6) => {
                        let prefix_len = u128::from(v6.netmask).count_ones() as u8;
                        let is_link_local = is_ipv6_link_local(&v6.ip);
                        entry.ipv6.push(Ipv6NetInfo {
                            addr: v6.ip,
                            prefix_len,
                            scope_id: entry.index,
                            is_link_local,
                        });
                    }
                }
            }
            result.extend(by_name.into_values());
        }
    }

    result
}

/// Asynchronous background interface inventory watcher.
///
/// Periodically polls `netdev::get_interfaces()` (default 2s) and emits change updates
/// over a `tokio::sync::watch` channel.
pub struct InterfaceWatcher {
    policy: Arc<InterfaceFilterPolicy>,
    poll_interval: Duration,
    receiver: watch::Receiver<Vec<NetworkInterface>>,
    cancel_tx: Option<oneshot::Sender<()>>,
}

impl InterfaceWatcher {
    /// Creates and spawns a new interface watcher with the given poll interval and filter policy.
    pub fn new(poll_interval: Duration, policy: InterfaceFilterPolicy) -> Self {
        let policy = Arc::new(policy);
        let initial = scan_interfaces(&policy);
        let (tx, rx) = watch::channel(initial);
        let (cancel_tx, mut cancel_rx) = oneshot::channel();

        let task_policy = Arc::clone(&policy);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(poll_interval);
            let mut previous = scan_interfaces(&task_policy);

            loop {
                tokio::select! {
                    _ = &mut cancel_rx => {
                        debug!("InterfaceWatcher cancelled");
                        break;
                    }
                    _ = interval.tick() => {
                        let current = scan_interfaces(&task_policy);
                        if current != previous {
                            debug!("Interface inventory changed: {} active interfaces", current.len());
                            let _ = tx.send(current.clone());
                            previous = current;
                        }
                    }
                }
            }
        });

        Self {
            policy,
            poll_interval,
            receiver: rx,
            cancel_tx: Some(cancel_tx),
        }
    }

    /// Returns a snapshot of the current active network interfaces.
    pub fn current_interfaces(&self) -> Vec<NetworkInterface> {
        self.receiver.borrow().clone()
    }

    /// Returns the polling interval configured for this watcher.
    pub fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    /// Subscribes to changes in the active network interface inventory.
    pub fn subscribe(&self) -> watch::Receiver<Vec<NetworkInterface>> {
        self.receiver.clone()
    }

    /// Triggers an immediate synchronous interface scan with the watcher's policy.
    pub fn poll_now(&self) -> Vec<NetworkInterface> {
        scan_interfaces(&self.policy)
    }

    /// Stops the interface watcher background task.
    pub fn stop(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for InterfaceWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_excluded_interface_names() {
        assert!(is_excluded_interface_name("lo", false));
        assert!(is_excluded_interface_name("lo0", false));
        assert!(is_excluded_interface_name("rmnet_data0", false));
        assert!(is_excluded_interface_name("pdp_ip0", false));
        assert!(is_excluded_interface_name("tun0", false));
        assert!(is_excluded_interface_name("wg0", false));
        assert!(is_excluded_interface_name("tailscale0", false));
        assert!(is_excluded_interface_name("docker0", false));
        assert!(is_excluded_interface_name("veth1234", false));
        assert!(is_excluded_interface_name("br-abc", false));
        assert!(is_excluded_interface_name("vEthernet (WSL)", false));
        assert!(is_excluded_interface_name(
            "vEthernet (Default Switch)",
            false
        ));
        assert!(is_excluded_interface_name("awdl0", false));

        // Allowed interfaces
        assert!(!is_excluded_interface_name("eth0", false));
        assert!(!is_excluded_interface_name("wlan0", false));
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        assert!(!is_excluded_interface_name("ap0", false));
        assert!(!is_excluded_interface_name("en0", false));
        assert!(!is_excluded_interface_name("vEthernet (External)", false));

        // VPN allowed when allow_vpn = true
        assert!(!is_excluded_interface_name("tailscale0", true));
        assert!(!is_excluded_interface_name("wg0", true));
        assert!(!is_excluded_interface_name("tun0", true));
    }

    #[test]
    fn test_broadcast_calculation() {
        let ip = Ipv4Addr::new(192, 168, 1, 100);
        let bcast = calculate_broadcast(ip, 24);
        assert_eq!(bcast, Ipv4Addr::new(192, 168, 1, 255));

        let ip2 = Ipv4Addr::new(10, 0, 0, 5);
        let bcast2 = calculate_broadcast(ip2, 8);
        assert_eq!(bcast2, Ipv4Addr::new(10, 255, 255, 255));
    }

    #[test]
    fn test_ipv6_link_local() {
        let ll = "fe80::1ff:fe00:3a60".parse::<Ipv6Addr>().unwrap();
        assert!(is_ipv6_link_local(&ll));

        let global = "2001:db8::1".parse::<Ipv6Addr>().unwrap();
        assert!(!is_ipv6_link_local(&global));

        let loopback = Ipv6Addr::LOCALHOST;
        assert!(!is_ipv6_link_local(&loopback));
    }

    #[tokio::test]
    async fn test_interface_watcher_lifecycle() {
        let watcher =
            InterfaceWatcher::new(Duration::from_millis(100), InterfaceFilterPolicy::default());
        let ifaces = watcher.current_interfaces();
        // Loopback should be excluded
        assert!(ifaces.iter().all(|i| !i.is_loopback && i.name != "lo"));
    }
}
